//! Decide which calls need an explicit object-state argument. Propagate
//! backwards along call edges so mutually recursive functions agree on
//! their signatures. The module initializer is the root with no declaration.
use std::collections::{HashMap, HashSet};
use temper_tmpl::{
    DeclId, DeclKind, Facts, Module, Node, Program,
    analysis::{nominal_decl, walk},
};

#[derive(Default)]
pub struct Effects {
    threaded: HashSet<DeclId>,
    identity: HashSet<DeclId>,
}

pub fn called(node: Node) -> Option<DeclId> {
    match node {
        Node::CallFunction { callee, .. } => Some(callee),
        Node::CallMethod { method, .. } => Some(method),
        Node::New { ctor, .. } => Some(ctor),
        Node::GetField { field, .. } | Node::SetField { field, .. } => Some(field),
        _ => None,
    }
}

impl Effects {
    pub fn analyze(p: &Program, module: &Module) -> Self {
        let mut callers: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
        let mut work = vec![];
        let mut compared = HashSet::new();
        let mut unknown_identity = false;
        let mut scan = |decl, body| {
            walk(p, body, &mut |id| {
                // User-defined and synthesized == are ordinary calls. Only
                // Identical observes the reference of a class instance.
                if let Node::Identical { left, right } = p.nodes.get(id) {
                    for operand in [left, right] {
                        match nominal_decl(p, p.nodes.ty(operand)) {
                            Some(ty) => {
                                compared.insert(ty);
                            }
                            None => unknown_identity = true,
                        }
                    }
                }
                if let Some(target) = called(p.nodes.get(id)) {
                    callers.entry(target).or_default().push(decl);
                }
            });
        };
        scan(DeclId::NONE, module.init);
        for &item in &module.items {
            walk(p, item, &mut |id| match p.nodes.get(id) {
                Node::Function { decl, body, .. } | Node::Method { decl, body, .. } => {
                    scan(decl, body)
                }
                Node::Field { decl } if p.decls.get(decl).facts.contains(Facts::VAR) => {
                    work.push(decl)
                }
                _ => {}
            });
        }
        // Constructors allocate an entry even if no field has an initializer.
        let owners: HashSet<_> = work.iter().map(|&field| p.decls.get(field).owner).collect();
        work.extend(p.decls.ids().filter(|&id| {
            let d = p.decls.get(id);
            d.kind == DeclKind::Constructor && owners.contains(&d.owner)
        }));
        // Mutable handles always need a key. This backend admits only
        // direct marker interfaces, so check those as well as concrete types.
        let mut effects = Self {
            identity: owners,
            ..Self::default()
        };
        for &item in &module.items {
            if let Node::Class { decl, .. } = p.nodes.get(item)
                && (unknown_identity
                    || compared.contains(&decl)
                    || p.decls
                        .supers(decl)
                        .iter()
                        .any(|&ty| nominal_decl(p, ty).is_none_or(|d| compared.contains(&d))))
            {
                effects.identity.insert(decl);
            }
        }
        while let Some(target) = work.pop() {
            if effects.threaded.insert(target) {
                work.extend(callers.remove(&target).unwrap_or_default());
            }
        }
        effects
    }

    pub fn needs_identity(&self, class: DeclId) -> bool {
        self.identity.contains(&class)
    }

    pub fn needs(&self, decl: DeclId) -> bool {
        self.threaded.contains(&decl)
    }
}
