//! Expose maps and effect statements hidden behind a synchronous, exactly-once callback wrapper.
//! Run before reachability so unused wrappers disappear and state analysis
//! sees the list access and any captured assignment in the caller.
use std::collections::HashMap;
use temper_tmpl::{
    Builder, DeclId, Facts, Node::*, NodeId, Program, QNames, TypeId, analysis::walk,
};

fn returned(p: &Program, body: NodeId) -> Option<NodeId> {
    let [stmt] = p.nodes.kids(body) else {
        return None;
    };
    let Return { value } = p.nodes.get(*stmt) else {
        return None;
    };
    value
}

#[derive(Clone, Copy, PartialEq)]
enum Invocation {
    Returned,
    Discarded,
}

fn wrapper(p: &Program, id: NodeId) -> Option<(DeclId, Invocation)> {
    let n = &p.nodes;
    let Function { decl, params, body } = n.get(id) else {
        return None;
    };
    let [param] = n.list(params) else { return None };
    let Param { decl: arg } = n.get(*param) else {
        return None;
    };
    let [stmt] = n.kids(body) else { return None };
    let (call, invocation) = match n.get(*stmt) {
        Return { value: Some(expr) } => (expr, Invocation::Returned),
        ExprStatement { expr } if n.ty(expr) == TypeId::VOID => (expr, Invocation::Discarded),
        _ => return None,
    };
    let CallValue { callee, args, .. } = n.get(call) else {
        return None;
    };
    let d = p.decls.get(decl);
    (n.list(args).is_empty()
        && matches!(n.get(callee), Local { local } if local == arg)
        && !d.facts.contains(Facts::CONNECTED)
        && !d.facts.contains(Facts::GENERATOR)
        && !p.types.signature(d.ty)?.bubbles
        && !p.decls.get(arg).facts.contains(Facts::OPTIONAL))
    .then_some((decl, invocation))
}

// Splice a single statement only when removing the callback cannot move
// a declaration, redirect a jump or turn a local return into a caller exit.
fn effect_statement(p: &Program, body: NodeId) -> Option<NodeId> {
    let [stmt] = p.nodes.kids(body) else {
        return None;
    };
    if !matches!(p.nodes.get(*stmt), If { .. } | ExprStatement { .. }) {
        return None;
    }
    let mut safe = true;
    walk(p, *stmt, &mut |id| {
        safe &= !matches!(
            p.nodes.get(id),
            Let { .. }
                | Assign { .. }
                | Return { .. }
                | While { .. }
                | DoWhile { .. }
                | Break { .. }
                | Continue { .. }
                | Yield { .. }
                | FunctionLiteral { .. }
                | BlockValue { .. }
        );
    });
    safe.then_some(*stmt)
}

pub fn lower(p: &Program) -> Option<Program> {
    let [module] = p.modules.as_slice() else {
        return None;
    };
    let wrappers: HashMap<_, _> = module.all_items().filter_map(|id| wrapper(p, id)).collect();
    if wrappers.is_empty() {
        return None;
    }
    let names = QNames::derive(p);
    let n = &p.nodes;
    let mut replacements = vec![];
    for root in module.roots() {
        walk(p, root, &mut |id| {
            let (call, invocation) = match n.get(id) {
                ExprStatement { expr } if n.ty(expr) == TypeId::VOID => {
                    (expr, Invocation::Discarded)
                }
                CallFunction { .. } => (id, Invocation::Returned),
                _ => return,
            };
            if let CallFunction { callee, args, .. } = n.get(call)
                && wrappers.get(&callee) == Some(&invocation)
                && let [literal] = n.list(args)
                && let FunctionLiteral { decl, params, body } = n.get(*literal)
                && n.list(params).is_empty()
                && !p.decls.get(decl).facts.contains(Facts::GENERATOR)
            {
                if invocation == Invocation::Discarded {
                    if let Some(stmt) = effect_statement(p, body) {
                        replacements.push((id, stmt));
                    }
                } else if let Some(result) = returned(p, body)
                    && n.ty(result) == n.ty(id)
                    && let CallMethod {
                        method,
                        receiver,
                        args,
                        ..
                    } = n.get(result)
                    && matches!(n.get(receiver), Local { .. })
                    && matches!(n.list(args), [mapper] if matches!(n.get(*mapper), FunctionLiteral { .. }))
                    && names
                        .get(method)
                        .is_some_and(|q| q.to_string() == "core.type Listed.map()")
                {
                    replacements.push((id, result));
                }
            }
        });
    }
    if replacements.is_empty() {
        return None;
    }
    let mut b = Builder::from_program(p.clone());
    for (call, result) in replacements.into_iter().rev() {
        b.replace_with(call, result);
    }
    Some(b.finish())
}
