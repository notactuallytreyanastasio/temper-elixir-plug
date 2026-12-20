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

pub fn lower(p: Program) -> (Program, HashSet<DeclId>) {
    let mut joins = HashSet::new();
    let mut blocks = Vec::new();
    let mut needed = false;
    for root in p.modules.iter().flat_map(|m| m.roots()) {
        walk(&p, root, &mut |id| match p.nodes.get(id) {
            Node::Block { .. } => blocks.push(id),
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
    if !needed {
        return (p, joins);
    }
    let mut b = Builder::from_program(p);
    let mut steps = Vec::new();
    let mut changed = false;
    for block in blocks.into_iter().rev() {
        let stmts = b.program().nodes.kids(block).to_vec();
        let mut out = vec![];
        for &stmt in &stmts {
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

// A forward declaration needs no nil binding if both arms immediately
// define it. Do not cross a loop, an implicit jump or a read of the name.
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
        n.kids(arm).first().is_some_and(|&id| {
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
