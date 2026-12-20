//! Lower local updates inside expressions to statements.
//! Elixir rebindings in one argument are not visible to sibling arguments.
use std::collections::HashSet;
use temper_tmpl::{Builder, DeclId, DeclKind, Node, NodeId, Program, analysis::walk};

enum Step {
    Snapshot(NodeId, DeclId),
    ShortCircuit {
        expr: NodeId,
        owner: DeclId,
        left: NodeId,
        right: NodeId,
        is_or: bool,
        taken: Vec<Step>,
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

// Plan right to left so each operand knows whether another update follows.
// Reverse the plan at emission. Never cross a lazy arm, closure or loop test.
fn plan(p: &Program, id: NodeId, steps: &mut Vec<Step>) -> Option<DeclId> {
    use Node::*;
    let n = &p.nodes;
    match n.get(id) {
        BlockValue { stmts, value } => {
            // Only lift straight-line prefixes. Declaration IDs keep shadowed
            // names distinct. Leave discarded Void wrappers to copies::lower.
            if matches!(n.get(value), VoidLit {}) {
                return None;
            }
            let mut owner = None;
            let mut prefix = Vec::new();
            for &stmt in n.list(stmts) {
                let rhs = match n.get(stmt) {
                    Assign { local, value } => {
                        owner = Some(p.decls.get(local).owner);
                        value
                    }
                    SetField { object, value, .. } => {
                        // Hoisting a nested write to the receiver local ahead
                        // of the store would change which object gets updated.
                        let Local { local } = n.get(object) else {
                            return None;
                        };
                        let mut rebound = false;
                        walk(p, value, &mut |child| {
                            rebound |= matches!(n.get(child), Assign { local: target, .. } if target == local);
                        });
                        if rebound {
                            return None;
                        }
                        owner = Some(p.decls.get(local).owner);
                        value
                    }
                    Let {
                        init: Some(init), ..
                    } => init,
                    ExprStatement { expr } => expr,
                    _ => return None,
                };
                prefix.push((stmt, rhs));
            }
            // Plan privately so a pure block stays an expression. Reverse
            // emission runs each initializer before its write, then the tail.
            let mut inner = Vec::new();
            owner = plan(p, value, &mut inner).or(owner);
            for (stmt, rhs) in prefix.into_iter().rev() {
                inner.push(Step::Statement(stmt));
                owner = plan(p, rhs, &mut inner).or(owner);
            }
            let scope = owner?;
            steps.push(Step::Replace(id, value));
            steps.extend(inner);
            Some(scope)
        }
        IfValue { cond, then, els } => {
            let mut yes = Vec::new();
            let mut no = Vec::new();
            let yes_scope = plan(p, then, &mut yes);
            let no_scope = plan(p, els, &mut no);
            let scope = yes_scope.or(no_scope);
            if let Some(owner) = scope {
                steps.push(Step::Select {
                    expr: id,
                    owner,
                    cond,
                    arms: [(then, yes), (els, no)],
                });
            }
            plan(p, cond, steps).or(scope)
        }
        And { left, right } | Or { left, right } => {
            // Only the left operand runs unconditionally. Keep the right
            // operand's plan isolated until the branch has been selected.
            let mut taken = Vec::new();
            let scope = plan(p, right, &mut taken);
            if let Some(owner) = scope {
                steps.push(Step::ShortCircuit {
                    expr: id,
                    owner,
                    left,
                    right,
                    is_or: matches!(n.get(id), Or { .. }),
                    taken,
                });
            }
            plan(p, left, steps).or(scope)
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
            let mut owner = None;
            for &child in n.kids(id).iter().rev() {
                if let Some(scope) = owner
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
                    steps.push(Step::Snapshot(child, scope));
                }
                owner = plan(p, child, steps).or(owner);
            }
            owner
        }
        _ => None,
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
            Step::Snapshot(expr, owner) => {
                let ty = b.program().nodes.ty(expr);
                let name = b.declare_made(DeclKind::Local, &["before"], owner, ty);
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
fn recovery_prefix(b: &mut Builder, stmt: NodeId, out: &mut Vec<NodeId>) {
    use Node::*;
    let n = &b.program().nodes;
    let ExprStatement { expr } = n.get(stmt) else {
        return;
    };
    let OrElse { body, .. } = n.get(expr) else {
        return;
    };
    let BlockValue { stmts, value } = n.get(body) else {
        return;
    };
    let mut end = 0;
    for (i, &s) in n.list(stmts).iter().enumerate() {
        let rhs = match n.get(s) {
            Let { init: None, .. } => continue,
            Let { init: Some(v), .. } | Assign { value: v, .. } => v,
            _ => break,
        };
        if !matches!(
            n.get(rhs),
            Local { .. }
                | BoolLit { .. }
                | StringLit { .. }
                | Int32Lit { .. }
                | Int64Lit { .. }
                | Float64Lit { .. }
                | Null {}
        ) {
            break;
        }
        if matches!(n.get(s), Assign { .. }) {
            end = i + 1;
        }
    }
    if end != 0 {
        let (prefix, rest) = n.list(stmts).split_at(end);
        out.extend_from_slice(prefix);
        let rest = rest.to_vec();
        let ty = n.ty(body);
        let remaining = b.block_value(ty, &rest, value);
        b.replace_with(body, remaining);
    }
}

pub fn lower(p: Program) -> (Program, HashSet<DeclId>) {
    let mut joins = HashSet::new();
    let mut blocks = Vec::new();
    let mut needed = false;
    let mut errors = vec![];
    for root in p.modules.iter().flat_map(|m| m.roots()) {
        walk(&p, root, &mut |id| match p.nodes.get(id) {
            Node::Block { .. } => blocks.push(id),
            Node::Error { value: None, .. } => errors.push(id),
            Node::BlockValue { stmts, .. }
                if p.nodes.list(stmts).iter().any(|&s| {
                    matches!(p.nodes.get(s), Node::Assign { .. } | Node::SetField { .. })
                }) =>
            {
                needed = true
            }
            _ => {}
        });
    }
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
    for block in blocks.into_iter().rev() {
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
            recovery_prefix(&mut b, stmt, &mut out);
            if let Some(write) = fallback_assignment(&mut b, stmt, &out) {
                b.replace_with(stmt, write);
                changed = true;
            }
            match b.program().nodes.get(stmt) {
                Node::While { cond, .. } | Node::DoWhile { cond, .. } => {
                    // A condition runs on every test, including the final miss.
                    // Keep snapshots and short-circuit arms in that same scope.
                    plan(b.program(), cond, &mut steps);
                    if !steps.is_empty() {
                        let mut test = Vec::new();
                        emit(&mut b, steps.drain(..).rev(), &mut test, &mut joins);
                        let value = b.moved(cond);
                        let ty = b.program().nodes.ty(value);
                        let wrapped = b.block_value(ty, &test, value);
                        b.replace_with(cond, wrapped);
                        changed = true;
                    }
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
                    plan(b.program(), value, &mut steps);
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
