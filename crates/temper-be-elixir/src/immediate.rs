//! Expose maps hidden behind a synchronous, exactly-once callback wrapper.
//! Run before reachability so unused wrappers disappear and state analysis
//! sees the list access and any captured assignment in the caller.
use std::collections::HashSet;
use temper_tmpl::{Builder, DeclId, Facts, Node::*, NodeId, Program, QNames, analysis::walk};

fn returned(p: &Program, body: NodeId) -> Option<NodeId> {
    let [stmt] = p.nodes.kids(body) else {
        return None;
    };
    let Return { value } = p.nodes.get(*stmt) else {
        return None;
    };
    value
}

fn wrapper(p: &Program, id: NodeId) -> Option<DeclId> {
    let n = &p.nodes;
    let Function { decl, params, body } = n.get(id) else {
        return None;
    };
    let [param] = n.list(params) else { return None };
    let Param { decl: arg } = n.get(*param) else {
        return None;
    };
    let CallValue { callee, args, .. } = n.get(returned(p, body)?) else {
        return None;
    };
    let d = p.decls.get(decl);
    (n.list(args).is_empty()
        && matches!(n.get(callee), Local { local } if local == arg)
        && !d.facts.contains(Facts::CONNECTED)
        && !d.facts.contains(Facts::GENERATOR)
        && !p.types.signature(d.ty)?.bubbles
        && !p.decls.get(arg).facts.contains(Facts::OPTIONAL))
    .then_some(decl)
}

pub fn lower(p: &Program) -> Option<Program> {
    let [module] = p.modules.as_slice() else {
        return None;
    };
    let wrappers: HashSet<_> = module.all_items().filter_map(|id| wrapper(p, id)).collect();
    if wrappers.is_empty() {
        return None;
    }
    let names = QNames::derive(p);
    let n = &p.nodes;
    let mut replacements = vec![];
    for root in module.roots() {
        walk(p, root, &mut |id| {
            if let CallFunction { callee, args, .. } = n.get(id)
                && wrappers.contains(&callee)
                && let [literal] = n.list(args)
                && let FunctionLiteral { decl, params, body } = n.get(*literal)
                && n.list(params).is_empty()
                && !p.decls.get(decl).facts.contains(Facts::GENERATOR)
                && let Some(result) = returned(p, body)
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
        });
    }
    if replacements.is_empty() {
        return None;
    }
    let mut b = Builder::from_program(p.clone());
    for (call, result) in replacements {
        b.replace_with(call, result);
    }
    Some(b.finish())
}
