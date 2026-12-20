//! A private module variable used only by its initializer has the same
//! lifetime as an ordinary local in temper_main. Lower it before mutation
//! analysis so loops, branch joins and cached reads see its assignments.
use std::collections::{HashMap, HashSet};
use temper_tmpl::{
    Builder, DeclKind, Facts, Node, Program,
    analysis::{module_refs, walk},
};

pub fn lower(mut p: Program) -> Program {
    // Dependency order can put an imported module before the entry point.
    // Only localize storage in the entry point and check every other root.
    let index = match p.modules.as_slice() {
        [_] => 0,
        modules => {
            let Some(index) = modules.iter().position(|m| m.path.is_empty()) else {
                return p;
            };
            index
        }
    };
    let m = &p.modules[index];
    let mut shared: HashSet<_> = p
        .modules
        .iter()
        .flat_map(|module| module.roots())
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
    p.modules[index]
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
        let original = b.program().decls.get(decl);
        b.set_decl_spans(local, original.span, original.name_span);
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

#[test]
fn root_initializer_locals_preserve_imports() {
    use temper_be_testkit as kit;
    use temper_tmpl::{Profile, validate};
    kit::with_stack(|| {
        let cases = kit::functional_cases("elixir", &["imports/functions"]);
        let case = cases.iter().find(|c| c.key == "imports-functions").unwrap();
        let p = kit::program(case);
        assert_eq!(p.modules.len(), 2);
        let root = p.modules.iter().position(|m| m.path.is_empty()).unwrap();
        let variables = |p: &Program| {
            p.modules[root]
                .items
                .iter()
                .filter(|&&id| {
                    let Node::ModuleLet { decl } = p.nodes.get(id) else {
                        return false;
                    };
                    p.decls.get(decl).facts.contains(Facts::VAR)
                })
                .count()
        };
        assert!(variables(&p) > 0);
        let p = lower(p);
        let problems = validate(&p, &Profile::full());
        assert!(problems.is_empty(), "{problems:#?}");
        assert_eq!(variables(&p), 0);
        let m = &p.modules[root];
        let roots = m.roots().collect::<Vec<_>>();
        let imports = temper_tmpl::analysis::imports(&p, m.decl, &roots);
        assert_eq!(imports.len(), 1);
        assert_eq!(p.name(imports[0].decls[0]), "normSquared");
    });
}
