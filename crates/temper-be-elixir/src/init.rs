//! A private module variable used only by its initializer has the same
//! lifetime as an ordinary local in temper_main. Lower it before mutation
//! analysis so loops, branch joins and cached reads see its assignments.
use std::collections::{HashMap, HashSet};
use temper_tmpl::{
    Builder, DeclKind, Facts, Node, Program,
    analysis::{module_refs, walk},
};

pub fn lower(mut p: Program) -> Program {
    let [m] = p.modules.as_slice() else { return p };
    let mut shared: HashSet<_> = m
        .roots()
        .filter(|&id| id != m.init)
        .flat_map(|id| module_refs(&p, id))
        .collect();
    let mut uses = vec![];
    walk(&p, m.init, &mut |id| match p.nodes.get(id) {
        Node::FunctionLiteral { .. } => shared.extend(module_refs(&p, id)),
        Node::InitLet { target, .. }
        | Node::SetModuleLet { target, .. }
        | Node::GetModuleLet { target } => uses.push((id, target)),
        _ => {}
    });
    let vars: Vec<_> = m
        .items
        .iter()
        .filter_map(|&id| {
            let Node::ModuleLet { decl } = p.nodes.get(id) else {
                return None;
            };
            let facts = p.decls.get(decl).facts;
            (facts.contains(Facts::VAR)
                && !facts.contains(Facts::EXPORTED)
                && !shared.contains(&decl)
                && p.nodes.kids(m.init).iter().any(
                    |&n| matches!(p.nodes.get(n), Node::InitLet {target,..} if target == decl),
                ))
            .then_some((id, decl))
        })
        .collect();
    if vars.is_empty() {
        return p;
    }
    let owner = m.decl;
    p.modules[0]
        .items
        .retain(|id| !vars.iter().any(|(item, _)| id == item));
    let mut b = Builder::from_program(p);
    let mut locals = HashMap::new();
    for (_, decl) in vars {
        let name = b.program().name(decl).to_owned();
        let local = b.declare(
            DeclKind::Local,
            &name,
            owner,
            b.program().decls.get(decl).ty,
        );
        b.add_facts(local, Facts::VAR);
        locals.insert(decl, local);
    }
    for (id, target) in uses {
        let Some(&local) = locals.get(&target) else {
            continue;
        };
        let replacement = match b.program().nodes.get(id) {
            Node::InitLet { value, .. } => b.let_stmt(local, Some(value)),
            Node::SetModuleLet { value, .. } => b.assign(local, value),
            Node::GetModuleLet { .. } => b.local(local),
            _ => unreachable!(),
        };
        b.replace_with(id, replacement);
    }
    for decl in locals.into_keys() {
        b.remove_decl(decl);
    }
    b.renumber();
    b.finish()
}
