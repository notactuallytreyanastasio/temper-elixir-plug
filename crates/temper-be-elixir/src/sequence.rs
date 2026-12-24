//! Lower local updates inside expressions to statements.
//! Elixir rebindings in one argument are not visible to sibling arguments.
use std::collections::HashSet;
use temper_tmpl::{Builder, DeclId, DeclKind, Node, NodeId, Program, TypeId, analysis::walk};

enum Step {
    Snapshot(NodeId, DeclId, &'static str),
    ShortCircuit {
        expr: NodeId,
        owner: DeclId,
        left: NodeId,
        right: NodeId,
        is_or: bool,
        taken: Vec<Step>,
    },
    RecoveryPrefix(NodeId, usize),
    Recover {
        expr: NodeId,
        owner: DeclId,
        body: NodeId,
        fallback: NodeId,
        missed: Vec<Step>,
        end: Option<usize>,
    },
    Statement(NodeId),
    Replace(NodeId, NodeId),
    Select {
        expr: NodeId,
        owner: DeclId,
        cond: NodeId,
        arms: [(NodeId, Vec<Step>); 2],
    },
}

fn plain_success(ty: TypeId) -> bool {
    matches!(
        ty,
        TypeId::INT32 | TypeId::INT64 | TypeId::BOOLEAN | TypeId::STRING | TypeId::FLOAT64
    )
}

// The backend represents this private, single-field value as {:ok, value}.
// Use a typed constructor and projection so existing passes still see the
// protected expression exactly once, including its effects and failures.
const SUCCESS: &str = "RecoverySuccess";

fn success_value(
    b: &mut Builder,
    owner: DeclId,
    body: NodeId,
    ty: TypeId,
) -> (NodeId, Option<DeclId>) {
    if plain_success(ty) {
        return (body, None);
    }
    let class = b.declare_made(DeclKind::Class, &[SUCCESS], owner, TypeId::NONE);
    let wrapper = b.nominal(class);
    b.set_decl_type(class, wrapper);
    let signature = b.function_type(&[ty], wrapper, false);
    let ctor = b.declare_made(DeclKind::Constructor, &["constructor"], class, signature);
    let field = b.declare_made(DeclKind::Field, &["value"], class, ty);
    (b.new_object(ctor, &[body]), Some(field))
}

pub fn success_member(p: &Program, member: DeclId) -> bool {
    let d = p.decls.get(member);
    d.facts.contains(temper_tmpl::Facts::COMPILER_MADE)
        && p.decls.contains(d.owner)
        && p.decls.get(d.owner).kind == DeclKind::Class
        && p.decls
            .get(d.owner)
            .facts
            .contains(temper_tmpl::Facts::COMPILER_MADE)
        && p.name(d.owner) == SUCCESS
}

fn recoverable(p: &Program, ty: TypeId) -> bool {
    p.types.contains(ty)
        && (plain_success(ty)
            || matches!(
                p.types.get(ty),
                temper_tmpl::TypeData::Nullable(_)
                    | temper_tmpl::TypeData::Nominal { .. }
                    | temper_tmpl::TypeData::TypeParam { .. }
            ))
}

// A label wraps a loop in a block. Lowered post-tests can also have
// a first-iteration flag in a second block. Keep those initializers
// immediately before the loop and retain every declaration and label.
fn loop_block(p: &Program, mut id: NodeId) -> Option<&[NodeId]> {
    use Node::*;
    let n = &p.nodes;
    while let Block { stmts } = n.get(id) {
        let stmts = n.list(stmts);
        match stmts {
            [child] if matches!(n.get(*child), Block { .. }) => id = *child,
            [prefix @ .., last]
                if matches!(n.get(*last), While { .. } | DoWhile { .. })
                    && prefix
                        .iter()
                        .all(|&s| matches!(n.get(s), Let { init: Some(_), .. })) =>
            {
                return Some(stmts);
            }
            _ => break,
        }
    }
    None
}

// A stage ends at a binding or a branch. Leave trailing effects in the
// catch for the final value, and never split across an early exit.
fn stage_end(p: &Program, stmts: &[NodeId]) -> Option<usize> {
    use Node::*;
    let n = &p.nodes;
    let end = stmts
        .iter()
        .rposition(|&s| {
            matches!(
                n.get(s),
                Assign { .. }
                    | If { .. }
                    | While { .. }
                    | DoWhile { .. }
                    | Break { .. }
                    | Continue { .. }
                    | Return { .. }
            ) || loop_block(p, s).is_some()
        })
        .map_or(0, |i| i + 1);
    for &s in &stmts[..end] {
        match n.get(s) {
            Block { .. } => {
                stage_end(p, loop_block(p, s)?)?;
            }
            Let { init: Some(v), .. } | Assign { value: v, .. } if recoverable(p, n.ty(v)) => {}
            ExprStatement { .. } | SetField { .. } => {}
            Break { .. } | Continue { .. } | Return { value: None } => {}
            Return { value: Some(v) } if recoverable(p, n.ty(v)) => {}
            While { body, .. } | DoWhile { body, .. } => {
                let Block { stmts } = n.get(body) else {
                    return None;
                };
                stage_end(p, n.list(stmts))?;
            }
            If { then, els, .. } => {
                for arm in [Some(then), els].into_iter().flatten() {
                    let Block { stmts } = n.get(arm) else {
                        return None;
                    };
                    stage_end(p, n.list(stmts))?;
                }
            }
            _ => return None,
        }
    }
    Some(end)
}

fn stages(p: &Program, body: NodeId, start: usize) -> Option<usize> {
    let Node::BlockValue { stmts, .. } = p.nodes.get(body) else {
        return None;
    };
    stage_end(p, &p.nodes.list(stmts)[start..]).filter(|&end| end != 0)
}

struct Attempt {
    expr: NodeId,
    local: DeclId,
    field: Option<DeclId>,
}

impl Attempt {
    fn new(b: &mut Builder, owner: DeclId, body: NodeId, name: &'static str) -> Self {
        let (value, field) = success_value(b, owner, body, b.program().nodes.ty(body));
        let ty = b.nullable(b.program().nodes.ty(value));
        let local = b.declare_made(DeclKind::Local, &[name], owner, ty);
        let success = b.as_nullable(value);
        let expr = if crate::cse::total(b.program(), body) {
            success
        } else {
            let failure = b.null(ty);
            b.or_else(ty, success, failure)
        };
        Self { expr, local, field }
    }

    fn split(&self, b: &mut Builder) -> (NodeId, NodeId) {
        let test = b.local(self.local);
        let cond = b.is_null(test);
        let read = b.local(self.local);
        let accepted = b.non_null(read);
        let value = match self.field {
            Some(field) => b.get_field(field, accepted),
            None => accepted,
        };
        (cond, value)
    }
}

// A branch that cannot fail can join its ordinary locals directly.
// No completion flag is needed, even if the predicate can fail.
fn total_arm(p: &Program, arm: NodeId) -> bool {
    use Node::*;
    p.nodes
        .kids(arm)
        .iter()
        .all(|&stmt| match p.nodes.get(stmt) {
            Assign { value, .. }
            | Let {
                init: Some(value), ..
            }
            | Return { value: Some(value) }
            | ExprStatement { expr: value } => crate::cse::total(p, value),
            Break { .. } | Continue { .. } | Return { value: None } => true,
            If { cond, then, els } => {
                crate::cse::total(p, cond)
                    && total_arm(p, then)
                    && els.is_none_or(|arm| total_arm(p, arm))
            }
            _ => false,
        })
}

// Both arms report completion to the same local. This keeps the remaining
// statements and the fallback outside the branch, even for nested tests.
fn protected_arm(
    b: &mut Builder,
    owner: DeclId,
    arm: Option<NodeId>,
    done: DeclId,
    mut value: NodeId,
    joins: &mut HashSet<DeclId>,
) -> NodeId {
    let stmts = arm
        .map(|id| b.program().nodes.kids(id).to_vec())
        .unwrap_or_default();
    let end = stage_end(b.program(), &stmts).expect("validated recovery arm");

    if end < stmts.len() {
        let ty = b.nullable(TypeId::BOOLEAN);
        let tail = b.block_value(ty, &stmts[end..], value);
        let failure = b.null(ty);
        value = b.or_else(ty, tail, failure);
    }
    let lines = emit_stages(b, owner, &stmts[..end], done, value, joins);
    b.block(&lines)
}

fn stage_tail(b: &mut Builder, body: NodeId, end: usize) -> (Vec<NodeId>, NodeId) {
    let n = &b.program().nodes;
    let Node::BlockValue { stmts, value } = n.get(body) else {
        unreachable!()
    };
    let stmts = n.list(stmts).to_vec();
    let tail = if end == stmts.len() && n.ty(body) == n.ty(value) {
        value
    } else {
        b.block_value(n.ty(body), &stmts[end..], value)
    };
    (stmts, tail)
}

// Each successful stage commits its binding before entering the next.
// All misses write the same sentinel and converge on one lazy fallback.
fn protected(
    b: &mut Builder,
    owner: DeclId,
    body: NodeId,
    end: Option<usize>,
    out: &mut Vec<NodeId>,
    joins: &mut HashSet<DeclId>,
) -> Attempt {
    let Some(end) = end else {
        let result = Attempt::new(b, owner, body, "attempt");
        out.push(b.let_stmt(result.local, Some(result.expr)));
        return result;
    };
    let (stmts, tail) = stage_tail(b, body, end);
    let result = Attempt::new(b, owner, tail, "attempt");
    joins.insert(result.local);
    out.push(b.let_stmt(result.local, None));
    out.extend(emit_stages(
        b,
        owner,
        &stmts[..end],
        result.local,
        result.expr,
        joins,
    ));
    result
}

// A loop condition has its own statement position on every test, including
// the last one. Plan snapshots and lazy arms here for both kinds of loop.
fn sequence_test(
    b: &mut Builder,
    owner: DeclId,
    cond: NodeId,
    joins: &mut HashSet<DeclId>,
) -> bool {
    let mut steps = Vec::new();
    plan(b.program(), cond, owner, &mut steps);
    if steps.is_empty() {
        return false;
    }
    let mut test = Vec::new();
    emit(b, steps.into_iter().rev(), &mut test, joins);
    let value = b.moved(cond);
    let ty = b.program().nodes.ty(value);
    let wrapped = b.block_value(ty, &test, value);
    b.replace_with(cond, wrapped);
    true
}

// Carry the last successful test through the existing loop tuple. A
// false test exits normally. A nil from the test or body exits without
// evaluating another predicate, and skips the remaining protected work.
fn protected_loop(
    b: &mut Builder,
    owner: DeclId,
    stmt: NodeId,
    done: DeclId,
    joins: &mut HashSet<DeclId>,
) -> NodeId {
    let (label, cond, body, post) = match b.program().nodes.get(stmt) {
        Node::While { label, cond, body } => (label, cond, body, false),
        Node::DoWhile { label, cond, body } => (label, cond, body, true),
        _ => unreachable!(),
    };
    sequence_test(b, owner, cond, joins);
    let run = b.local(done);
    let test = if crate::cse::total(b.program(), cond) {
        let fallback = b.bool_lit(false);
        let ready = b.coalesce(run, fallback);
        b.and(ready, cond)
    } else {
        let ty = b.program().decls.get(done).ty;
        let update = if let Some(end) = stages(b.program(), cond, 0) {
            // The predicate's result is already the next loop binding.
            // Commit earlier writes in order, including on a false test.
            let (stmts, tail) = stage_tail(b, cond, end);
            let success = b.as_nullable(tail);
            let value = if crate::cse::total(b.program(), tail) {
                success
            } else {
                let failed = b.null(ty);
                b.or_else(ty, success, failed)
            };
            let lines = emit_stages(b, owner, &stmts[..end], done, value, joins);
            let evaluate = b.block(&lines);
            let stopped = b.is_null(run);
            let skip = b.block(&[]);
            b.if_stmt(stopped, skip, Some(evaluate))
        } else {
            let attempt = b.as_nullable(cond);
            let failed = b.null(ty);
            let checked = b.or_else(ty, attempt, failed);
            let skipped = b.null(ty);
            let stopped = b.is_null(run);
            let next = b.if_value(ty, stopped, skipped, checked);
            b.assign(done, next)
        };
        let read = b.local(done);
        let stop = b.bool_lit(false);
        let value = b.coalesce(read, stop);
        b.block_value(TypeId::BOOLEAN, &[update], value)
    };
    // A post-test loop enters its body with the preceding successful
    // test (initially true). Keep that binding until an operation fails.
    let body = if total_arm(b.program(), body) {
        body
    } else {
        let success = b.local(done);
        protected_arm(b, owner, Some(body), done, success, joins)
    };
    if post {
        b.do_while(label, body, test)
    } else {
        b.while_loop(label, test, body)
    }
}

fn emit_stages(
    b: &mut Builder,
    owner: DeclId,
    stmts: &[NodeId],
    target: DeclId,
    value: NodeId,
    joins: &mut HashSet<DeclId>,
) -> Vec<NodeId> {
    use Node::*;
    let mut frames = Vec::new();
    let mut lines = Vec::new();
    let mut start = 0;
    let mut exits = false;
    let expanded;
    let stmts = if stmts
        .iter()
        .any(|&s| matches!(b.program().nodes.get(s), Block { .. }))
    {
        expanded = stmts
            .iter()
            .flat_map(|s| loop_block(b.program(), *s).unwrap_or(std::slice::from_ref(s)))
            .copied()
            .collect::<Vec<_>>();
        &expanded[..]
    } else {
        stmts
    };
    for (i, &stmt) in stmts.iter().enumerate() {
        let n = &b.program().nodes;
        let (rhs, binding) = match n.get(stmt) {
            Let {
                local,
                init: Some(v),
            } => (v, Some((local, true))),
            Assign { local, value } => (value, Some((local, false))),
            If { cond, .. } => (cond, None),
            Return { value: Some(v) } => (v, None),
            While { .. }
            | DoWhile { .. }
            | Break { .. }
            | Continue { .. }
            | Return { value: None } => (b.bool_lit(true), None),
            _ => continue,
        };
        let prefix = &stmts[start..i];
        start = i + 1;
        let accepted = if prefix.is_empty() && crate::cse::total(b.program(), rhs) {
            rhs
        } else {
            let input = if prefix.is_empty() {
                rhs
            } else {
                b.block_value(b.program().nodes.ty(rhs), prefix, rhs)
            };
            let step = Attempt::new(b, owner, input, "step");
            lines.push(b.let_stmt(step.local, Some(step.expr)));
            let (cond, accepted) = step.split(b);
            frames.push((std::mem::take(&mut lines), cond));
            accepted
        };
        if let Some((local, declare)) = binding {
            lines.push(if declare {
                b.let_stmt(local, Some(accepted))
            } else {
                b.assign(local, accepted)
            });
        } else if matches!(
            b.program().nodes.get(stmt),
            Break { .. } | Continue { .. } | Return { .. }
        ) {
            lines.push(
                if let Return { value: Some(_) } = b.program().nodes.get(stmt) {
                    b.return_stmt(Some(accepted))
                } else {
                    stmt
                },
            );
            exits = true;
            break;
        } else if let While { cond, body, .. } | DoWhile { cond, body, .. } =
            b.program().nodes.get(stmt)
        {
            if crate::cse::total(b.program(), cond) && total_arm(b.program(), body) {
                lines.push(stmt);
                continue;
            }
            let ty = b.nullable(TypeId::BOOLEAN);
            let done = b.declare_made(DeclKind::Local, &["running"], owner, ty);
            let initial = b.as_nullable(accepted);
            lines.push(b.let_stmt(done, Some(initial)));
            lines.push(protected_loop(b, owner, stmt, done, joins));
            let read = b.local(done);
            frames.push((std::mem::take(&mut lines), b.is_null(read)));
        } else if let If { then, els, .. } = b.program().nodes.get(stmt) {
            if total_arm(b.program(), then) && els.is_none_or(|arm| total_arm(b.program(), arm)) {
                lines.push(b.if_stmt(accepted, then, els));
                continue;
            }
            let ty = b.nullable(TypeId::BOOLEAN);
            let done = b.declare_made(DeclKind::Local, &["completed"], owner, ty);
            joins.insert(done);
            lines.push(b.let_stmt(done, None));
            let [yes, no] = [Some(then), els].map(|arm| {
                let success = b.bool_lit(true);
                let value = b.as_nullable(success);
                protected_arm(b, owner, arm, done, value, joins)
            });
            lines.push(b.if_stmt(accepted, yes, Some(no)));
            let read = b.local(done);
            frames.push((std::mem::take(&mut lines), b.is_null(read)));
        }
    }
    if !exits && !matches!(b.program().nodes.get(value), Local { local } if local == target) {
        lines.push(b.assign(target, value));
    }
    for (mut before, cond) in frames.into_iter().rev() {
        let nil = b.null(b.program().decls.get(target).ty);
        let miss = b.assign(target, nil);
        let failed = b.block(&[miss]);
        let success = b.block(&lines);
        before.push(b.if_stmt(cond, failed, Some(success)));
        lines = before;
    }
    lines
}

// Plan right to left so each operand knows whether another update follows.
// Reverse the plan at emission. Never cross a lazy arm, closure or loop test.
fn plan(p: &Program, id: NodeId, owner: DeclId, steps: &mut Vec<Step>) {
    use Node::*;
    let n = &p.nodes;
    match n.get(id) {
        BlockValue { stmts, value } => {
            // Only lift straight-line prefixes. Declaration IDs keep shadowed
            // names distinct. Leave discarded Void wrappers to copies::lower.
            if matches!(n.get(value), VoidLit {}) {
                return;
            }
            // Build privately so unsupported statements cannot leave a partial
            // plan. The tail executes last, after each initializer and store.
            let mut inner = Vec::new();
            plan(p, value, owner, &mut inner);
            let mut changed = !inner.is_empty();
            for &stmt in n.list(stmts).iter().rev() {
                inner.push(Step::Statement(stmt));
                let before = inner.len();
                match n.get(stmt) {
                    Assign { value, .. } => {
                        changed = true;
                        plan(p, value, owner, &mut inner);
                    }
                    SetField { object, value, .. } => {
                        changed = true;
                        plan_store(p, object, value, owner, &mut inner);
                    }
                    Let {
                        init: Some(init), ..
                    } => plan(p, init, owner, &mut inner),
                    ExprStatement { expr } => plan(p, expr, owner, &mut inner),
                    _ => return,
                }
                changed |= inner.len() != before;
            }
            if !changed {
                return;
            }
            steps.push(Step::Replace(id, value));
            steps.extend(inner);
        }
        OrElse { body, fallback } => {
            // Keep fallback writes outside the catch, on the miss path only.
            let ty = n.ty(id);
            let prefix = recovery_prefix(p, body);
            if n.ty(body) == ty && recoverable(p, ty) {
                let end = stages(p, body, prefix.unwrap_or(0));
                let mut missed = Vec::new();
                plan(p, fallback, owner, &mut missed);
                if end.is_some() || !missed.is_empty() {
                    steps.push(Step::Recover {
                        expr: id,
                        owner,
                        body,
                        fallback,
                        missed,
                        end,
                    });
                }
            }
            if let Some(end) = prefix {
                steps.push(Step::RecoveryPrefix(body, end));
            }
        }
        IfValue { cond, then, els } => {
            let mut yes = Vec::new();
            let mut no = Vec::new();
            plan(p, then, owner, &mut yes);
            plan(p, els, owner, &mut no);
            if !yes.is_empty() || !no.is_empty() {
                steps.push(Step::Select {
                    expr: id,
                    owner,
                    cond,
                    arms: [(then, yes), (els, no)],
                });
            }
            plan(p, cond, owner, steps);
        }
        And { left, right } | Or { left, right } => {
            // Only the left operand runs unconditionally. Keep the right
            // operand's plan isolated until the branch has been selected.
            let mut taken = Vec::new();
            plan(p, right, owner, &mut taken);
            if !taken.is_empty() {
                steps.push(Step::ShortCircuit {
                    expr: id,
                    owner,
                    left,
                    right,
                    is_or: matches!(n.get(id), Or { .. }),
                    taken,
                });
            }
            plan(p, left, owner, steps);
        }
        Op { .. }
        | CallMethod { .. }
        | CallFunction { .. }
        | CallValue { .. }
        | ListLit { .. }
        | Upcast { .. }
        | AsNullable { .. }
        | NonNull { .. }
        | GetField { .. } => {
            let before = steps.len();
            for &child in n.kids(id).iter().rev() {
                if steps.len() != before
                    && !matches!(n.get(child), GetModuleLet {target} if !p.decls.get(target).facts.contains(temper_tmpl::Facts::VAR))
                    && !matches!(
                        n.get(child),
                        Omitted {}
                            | This {}
                            | BoolLit { .. }
                            | StringLit { .. }
                            | Int32Lit { .. }
                            | Int64Lit { .. }
                            | Float64Lit { .. }
                            | Null {}
                            | FunctionRef { .. }
                    )
                {
                    steps.push(Step::Snapshot(child, owner, "before"));
                }
                plan(p, child, owner, steps);
            }
        }
        _ => {}
    }
}

// The receiver is evaluated before the RHS, even when that RHS rebinds
// the receiver local. Emission reverses this plan within the selected arm.
fn plan_store(p: &Program, object: NodeId, value: NodeId, owner: DeclId, steps: &mut Vec<Step>) {
    plan(p, value, owner, steps);
    let snapshot = match p.nodes.get(object) {
        Node::This {} => false,
        Node::Local { local } => {
            let mut rebound = false;
            walk(p, value, &mut |child| {
                rebound |= matches!(p.nodes.get(child), Node::Assign { local: target, .. } if target == local);
            });
            rebound
        }
        _ => true,
    };
    if snapshot {
        steps.push(Step::Snapshot(object, owner, "receiver"));
        plan(p, object, owner, steps);
    }
}

fn select(
    b: &mut Builder,
    target: DeclId,
    cond: NodeId,
    arms: [(NodeId, Vec<Step>); 2],
    joins: &mut HashSet<DeclId>,
) -> NodeId {
    let [yes, no] = arms.map(|(value, plan)| {
        let mut body = Vec::new();
        emit(b, plan.into_iter().rev(), &mut body, joins);
        body.push(b.assign(target, value));
        b.block(&body)
    });
    b.if_stmt(cond, yes, Some(no))
}

fn emit(
    b: &mut Builder,
    steps: impl Iterator<Item = Step>,
    out: &mut Vec<NodeId>,
    joins: &mut HashSet<DeclId>,
) {
    for step in steps {
        match step {
            Step::RecoveryPrefix(body, end) => lift_prefix(b, body, end, out),
            Step::Recover {
                expr,
                owner,
                body,
                fallback,
                missed,
                end,
            } => {
                let ty = b.program().nodes.ty(expr);
                let attempt = protected(b, owner, body, end, out, joins);
                let result = b.declare_made(DeclKind::Local, &["recovered"], owner, ty);
                joins.insert(result);
                out.push(b.let_stmt(result, None));
                let (cond, accepted) = attempt.split(b);
                let arms = [(fallback, missed), (accepted, Vec::new())];
                out.push(select(b, result, cond, arms, joins));
                let read = b.local(result);
                b.replace_with(expr, read);
            }
            Step::Statement(stmt) => out.push(stmt),
            Step::Replace(expr, result) => b.replace_with(expr, result),
            Step::Select {
                expr,
                owner,
                cond,
                arms,
            } => {
                let ty = b.program().nodes.ty(expr);
                let name = b.declare_made(DeclKind::Local, &["selected"], owner, ty);
                // The declaration confines this result to its enclosing scope.
                // Both arms define it, so it never needs an initial nil.
                joins.insert(name);
                out.push(b.let_stmt(name, None));
                out.push(select(b, name, cond, arms, joins));
                let read = b.local(name);
                b.replace_with(expr, read);
            }
            Step::ShortCircuit {
                expr,
                owner,
                left,
                right,
                is_or,
                taken,
            } => {
                let ty = b.program().nodes.ty(expr);
                let name = b.declare_made(DeclKind::Local, &["condition"], owner, ty);
                let fallback = b.bool_lit(is_or);
                out.push(b.let_stmt(name, Some(fallback)));
                let mut arm = vec![];
                emit(b, taken.into_iter().rev(), &mut arm, joins);
                arm.push(b.assign(name, right));
                let branch = b.block(&arm);
                let test = if is_or {
                    let skip = b.block(&[]);
                    b.if_stmt(left, skip, Some(branch))
                } else {
                    b.if_stmt(left, branch, None)
                };
                out.push(test);
                let read = b.local(name);
                b.replace_with(expr, read);
            }
            Step::Snapshot(expr, owner, hint) => {
                let ty = b.program().nodes.ty(expr);
                let name = b.declare_made(DeclKind::Local, &[hint], owner, ty);
                let original = b.moved(expr);
                out.push(b.let_stmt(name, Some(original)));
                let read = b.local(name);
                b.replace_with(expr, read);
            }
        }
    }
}

// The frontend saves the successful value of `expr orelse continue`
// in an initialized local, then tests it to choose the jump. Move just
// the assignment outside the handler. The RHS stays inside so a bubble
// preserves the old binding and any state returned with the failure.
fn recovered_assignment(b: &mut Builder, stmt: NodeId, previous: NodeId) -> Option<NodeId> {
    use Node::*;
    let n = &b.program().nodes;
    let Let {
        local,
        init: Some(seed),
    } = n.get(previous)
    else {
        return None;
    };
    let ExprStatement { expr } = n.get(stmt) else {
        return None;
    };
    let OrElse { body, fallback } = n.get(expr) else {
        return None;
    };
    let BlockValue { stmts, value } = n.get(body) else {
        return None;
    };
    let [write] = n.list(stmts) else { return None };
    let Assign {
        local: target,
        value: rhs,
    } = n.get(*write)
    else {
        return None;
    };
    if target != local
        || !matches!(n.get(seed), Null {})
        || !matches!(n.get(value), VoidLit {})
        || !matches!(n.get(fallback), VoidLit {})
    {
        return None;
    }
    let ty = b.program().decls.get(local).ty;
    // Only the null sentinel can be moved past evaluation of the RHS.
    // Exclude self-references since the binding now follows evaluation.
    let mut references = false;
    walk(b.program(), rhs, &mut |id| {
        references |= matches!(n.get(id), Local {local: d} | Assign {local: d, ..} if d == local);
    });
    if references {
        return None;
    }
    let recovered = b.or_else(ty, rhs, seed);
    Some(b.let_stmt(local, Some(recovered)))
}

// A discarded recovery may set a flag in its fallback. Return the
// current binding on success and the RHS on failure, then rebind once.
// Restrict this to initialized locals with no intervening write inside
// the protected expression. The RHS must stay lazy.
fn fallback_assignment(b: &mut Builder, stmt: NodeId, earlier: &[NodeId]) -> Option<NodeId> {
    use Node::*;
    let n = &b.program().nodes;
    let ExprStatement { expr } = n.get(stmt) else {
        return None;
    };
    let OrElse { body, fallback } = n.get(expr) else {
        return None;
    };
    let BlockValue { stmts, value } = n.get(fallback) else {
        return None;
    };
    let [write] = n.list(stmts) else { return None };
    let Assign { local, value: rhs } = n.get(*write) else {
        return None;
    };
    if !matches!(n.get(value), VoidLit {})
        || !earlier
            .iter()
            .any(|&s| matches!(n.get(s), Let {local:d,init:Some(_)} if d==local))
    {
        return None;
    }
    let mut writes = false;
    walk(b.program(), body, &mut |id| {
        writes |= matches!(n.get(id), Assign { local: d, .. } if d == local);
    });
    if writes {
        return None;
    }
    let ty = b.program().decls.get(local).ty;
    let discard = b.expr_statement(body);
    let keep = b.local(local);
    let success = b.block_value(ty, &[discard], keep);
    let recovered = b.or_else(ty, success, rhs);
    Some(b.assign(local, recovered))
}

// An orelse expression always enters its body. Move only leading local
// assignments that cannot bubble out of the try, so the fallback and
// subsequent statements see the new bindings even if a later call fails.
fn recovery_prefix(p: &Program, body: NodeId) -> Option<usize> {
    use Node::*;
    let n = &p.nodes;
    let BlockValue { stmts, .. } = n.get(body) else {
        return None;
    };
    let mut end = None;
    for (i, &s) in n.list(stmts).iter().enumerate() {
        match n.get(s) {
            Let { init: None, .. } => {}
            Let { init: Some(v), .. } if crate::cse::total(p, v) => {}
            Assign { value, .. } if crate::cse::total(p, value) => end = Some(i + 1),
            _ => break,
        }
    }
    end
}

fn lift_prefix(b: &mut Builder, body: NodeId, end: usize, out: &mut Vec<NodeId>) {
    let n = &b.program().nodes;
    let Node::BlockValue { stmts, value } = n.get(body) else {
        unreachable!()
    };
    let (prefix, rest) = n.list(stmts).split_at(end);
    out.extend_from_slice(prefix);
    if rest.is_empty() && n.ty(value) == n.ty(body) {
        b.replace_with(body, value);
    } else {
        let rest = rest.to_vec();
        let remaining = b.block_value(n.ty(body), &rest, value);
        b.replace_with(body, remaining);
    }
}

// Temporaries belong to the innermost function, even when the receiver
// is a call or a local captured from another scope.
#[derive(Default)]
struct Scan {
    blocks: Vec<(NodeId, DeclId)>,
    errors: Vec<NodeId>,
    needed: bool,
}
fn scan(p: &Program, id: NodeId, mut owner: DeclId, found: &mut Scan) {
    use Node::*;
    match p.nodes.get(id) {
        Function { decl, .. }
        | Method { decl, .. }
        | Test { decl, .. }
        | FunctionLiteral { decl, .. } => owner = decl,
        Block { .. } => found.blocks.push((id, owner)),
        Error { value: None, .. } => found.errors.push(id),
        BlockValue { stmts, .. } => {
            found.needed |= p.nodes.list(stmts).iter().any(|&s| {
                matches!(
                    p.nodes.get(s),
                    Assign { .. } | SetField { .. } | If { .. } | While { .. } | DoWhile { .. }
                ) || loop_block(p, s).is_some()
            });
        }
        SetField { object, .. } if !matches!(p.nodes.get(object), Local { .. } | This {}) => {
            found.needed = true
        }
        _ => {}
    }
    for &child in p.nodes.kids(id) {
        scan(p, child, owner, found);
    }
}

pub fn lower(p: Program) -> (Program, HashSet<DeclId>) {
    let mut joins = HashSet::new();
    let mut found = Scan::default();
    for root in p.modules.iter().flat_map(|m| m.roots()) {
        scan(&p, root, DeclId::NONE, &mut found);
    }
    let Scan {
        blocks,
        errors,
        needed,
    } = found;
    if !needed && errors.is_empty() {
        return (p, joins);
    }
    let mut b = Builder::from_program(p);
    let mut steps = Vec::new();
    // Remaining errors fail exactly where evaluated. Use the same node
    // as bubble() so recovery also carries the current explicit heap.
    let mut changed = !errors.is_empty();
    for error in errors {
        let failure = b.bubble(b.program().nodes.ty(error));
        b.replace_with(error, failure);
    }
    for (block, owner) in blocks.into_iter().rev() {
        let stmts = b.program().nodes.kids(block).to_vec();
        let mut out = vec![];
        for &stmt in &stmts {
            if let Some(&previous) = out.last()
                && let Some(write) = recovered_assignment(&mut b, stmt, previous)
            {
                b.replace_with(previous, write);
                changed = true;
                continue;
            }
            if let Node::ExprStatement { expr } = b.program().nodes.get(stmt)
                && let Node::OrElse { body, .. } = b.program().nodes.get(expr)
                && let Some(end) = recovery_prefix(b.program(), body)
            {
                lift_prefix(&mut b, body, end, &mut out);
            }
            if let Some(write) = fallback_assignment(&mut b, stmt, &out) {
                b.replace_with(stmt, write);
                changed = true;
            }
            match b.program().nodes.get(stmt) {
                Node::While { cond, .. } | Node::DoWhile { cond, .. } => {
                    changed |= sequence_test(&mut b, owner, cond, &mut joins);
                }
                Node::Let {
                    init: Some(value), ..
                }
                | Node::Assign { value, .. }
                | Node::Return { value: Some(value) }
                | Node::ExprStatement { expr: value }
                | Node::If { cond: value, .. }
                | Node::SetModuleLet { value, .. }
                | Node::InitLet { value, .. } => {
                    plan(b.program(), value, owner, &mut steps);
                }
                Node::SetField { object, value, .. }
                    if !matches!(b.program().nodes.get(object), Node::This {})
                        || (owner != DeclId::NONE
                            && b.program().decls.get(owner).kind != DeclKind::Constructor) =>
                {
                    plan_store(b.program(), object, value, owner, &mut steps);
                }
                _ => {}
            }
            // If the entire RHS is a selection, both arms can write the
            // existing target directly. Keep condition effects before it.
            if let Node::Assign { local, value } = b.program().nodes.get(stmt)
                && matches!(steps.first(), Some(Step::Select { expr, .. }) if *expr == value)
            {
                let Step::Select { cond, arms, .. } = steps.remove(0) else {
                    unreachable!()
                };
                emit(&mut b, steps.drain(..).rev(), &mut out, &mut joins);
                let branch = select(&mut b, local, cond, arms, &mut joins);
                b.replace_with(stmt, branch);
                changed = true;
            } else {
                emit(&mut b, steps.drain(..).rev(), &mut out, &mut joins);
            }
            out.push(stmt);
        }
        if out.len() != stmts.len() {
            let replacement = b.block(&out);
            b.replace_with(block, replacement);
            changed = true;
        }
    }
    if changed {
        b.renumber();
    }
    (b.finish(), joins)
}

// A jump can be wrapped in a block with a for-loop increment before it.
// Such an arm produces no values at the join.
pub fn exits(p: &Program, id: NodeId) -> bool {
    match p.nodes.get(id) {
        Node::Block { .. } => p.nodes.kids(id).last().is_some_and(|&last| exits(p, last)),
        Node::Continue { .. } | Node::Break { .. } | Node::Return { .. } => true,
        _ => false,
    }
}

// A forward declaration needs no nil binding if every reaching arm
// immediately defines it. Never skip a read of the name.
pub fn initialized_in_arms(p: &Program, rest: &[NodeId], local: DeclId) -> bool {
    let n = &p.nodes;
    let mentions = |expr| {
        let mut found = false;
        walk(p, expr, &mut |id| {
            found |= matches!(n.get(id), Node::Local {local: d} | Node::Assign {local: d, ..} if d == local);
        });
        found
    };
    let defines = |arm| {
        (exits(p, arm) && !mentions(arm)) || n.kids(arm).first().is_some_and(|&id| {
            matches!(n.get(id), Node::Assign {local: d, value} if d == local && !mentions(value))
        })
    };
    for &stmt in rest {
        match n.get(stmt) {
            Node::Let { .. } if !mentions(stmt) => continue,
            Node::If {
                cond,
                then,
                els: Some(els),
            } => {
                return !mentions(cond) && defines(then) && defines(els);
            }
            _ => return false,
        }
    }
    false
}
