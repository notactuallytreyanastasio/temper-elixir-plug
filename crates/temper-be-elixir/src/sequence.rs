//! Lower postfix local updates inside expressions to statements.
//! Elixir rebindings in one argument are not visible to sibling arguments.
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
    Update {
        expr: NodeId,
        save: NodeId,
        update: NodeId,
        result: NodeId,
    },
}

// Plan right to left so each operand knows whether another update follows.
// Reverse the plan at emission. Never cross a lazy arm, closure or loop test.
fn plan(p: &Program, id: NodeId, steps: &mut Vec<Step>) -> Option<DeclId> {
    use Node::*;
    let n = &p.nodes;
    match n.get(id) {
        BlockValue { stmts, value } => {
            let [save, update] = n.list(stmts) else {
                return None;
            };
            let Let {
                local: old,
                init: Some(read),
            } = n.get(*save)
            else {
                return None;
            };
            let Local { local: counter } = n.get(read) else {
                return None;
            };
            let Assign { local, value: next } = n.get(*update) else {
                return None;
            };
            let Op { op, args, .. } = n.get(next) else {
                return None;
            };
            let [left, right] = n.list(args) else {
                return None;
            };
            if local != counter
                || !matches!(n.get(value), Local {local} if local == old)
                || !matches!(n.get(*left), Local {local} if local == old)
                || !matches!(
                    op.info()?.name,
                    "Int32.add" | "Int32.sub" | "Int64.add" | "Int64.sub"
                )
                || !matches!(n.get(*right), Int32Lit { .. } | Int64Lit { .. })
            {
                return None;
            }
            steps.push(Step::Update {
                expr: id,
                save: *save,
                update: *update,
                result: value,
            });
            Some(p.decls.get(old).owner)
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
                    && !matches!(
                        n.get(child),
                        Omitted {}
                            | GetModuleLet { .. }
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

fn emit(b: &mut Builder, steps: impl Iterator<Item = Step>, out: &mut Vec<NodeId>) {
    for step in steps {
        match step {
            Step::Update {
                expr,
                save,
                update,
                result,
            } => {
                out.extend([save, update]);
                b.replace_with(expr, result);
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
                emit(b, taken.into_iter().rev(), &mut arm);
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

pub fn lower(p: Program) -> Program {
    let mut blocks = Vec::new();
    let mut needed = false;
    for root in p.modules.iter().flat_map(|m| m.roots()) {
        walk(&p, root, &mut |id| match p.nodes.get(id) {
            Node::Block { .. } => blocks.push(id),
            Node::BlockValue { stmts, .. } if p.nodes.list(stmts).len() == 2 => needed = true,
            _ => {}
        });
    }
    if !needed {
        return p;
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
                        emit(&mut b, steps.drain(..).rev(), &mut test);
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
                | Node::InitLet { value, .. } => {
                    plan(b.program(), value, &mut steps);
                }
                _ => {}
            }
            emit(&mut b, steps.drain(..).rev(), &mut out);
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
    b.finish()
}
