//! Lower postfix local updates inside eager expressions to statements.
//! Elixir rebindings in one argument are not visible to sibling arguments.
use temper_tmpl::{Builder, DeclId, DeclKind, Node, NodeId, Program, analysis::walk};

enum Step {
    Snapshot(NodeId, DeclId),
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
            for step in steps.drain(..).rev() {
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
