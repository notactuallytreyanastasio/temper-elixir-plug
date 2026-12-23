//! Check exported signatures and type layouts before publishing names.
//! Directory modules can pass the same explicit scalar snapshot.
use crate::translate::Generator;
use std::collections::{HashMap, HashSet};
use temper_tmpl::{DeclId, DeclKind, Facts, Kids, Module, Node, Program, TypeData, TypeId, naming};

#[derive(Default)]
pub(super) struct Imports {
    pub libraries: Vec<crate::libraries::Library>,
    pub state_modules: HashSet<String>,
    pub state_initializers: HashSet<String>,
    pub state_functions: HashMap<DeclId, crate::state::Access>,
    // A sibling call can access several slots invisible to the consumer's IR.
    pub state_keys: std::collections::BTreeMap<DeclId, Vec<String>>,
    pub sibling_keys: std::collections::BTreeSet<String>,
    pub state_variables: HashSet<DeclId>,
    pub symbols: HashMap<DeclId, String>,
    modules: HashSet<String>,
    pub types: HashMap<DeclId, String>,
    pub interfaces: HashMap<DeclId, temper_tmpl::Kids>,
}

impl Imports {
    pub fn contains_module(&self, name: &str) -> bool {
        self.modules.contains(name)
    }

    pub fn segment(part: &str) -> Result<String, String> {
        let segment = naming::pascal_case(&part.replace('-', "_"));
        if !segment.starts_with(|c: char| c.is_ascii_uppercase())
            || !segment
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return Err(format!("invalid Elixir dependency path: {part}"));
        }
        Ok(segment)
    }

    pub fn module_name(module: &Module, root: &str) -> Result<String, String> {
        let mut name = root.to_owned();
        for part in module.path.split('/') {
            name.push('.');
            name.push_str(&Self::segment(part)?);
        }
        Ok(name)
    }

    pub fn dependency(&mut self, module: &Module, root: &str) -> Result<String, String> {
        let name = Self::module_name(module, root)?;
        if !self.modules.insert(name.clone()) {
            return Err(format!("duplicate Elixir dependency module {name}"));
        }
        Ok(name)
    }

    pub fn register_types(
        &mut self,
        p: &Program,
        module: &Module,
        root: &str,
        names: &naming::NameMap,
    ) -> Result<(), String> {
        for &item in &module.items {
            if let Node::Class { decl, .. } | Node::Interface { decl, .. } = p.nodes.get(item) {
                // Reserve even private names. A directory module may be
                // emitted either before or after the class with that path.
                let name = format!("{root}.{}", names.get(decl));
                if !self.modules.insert(name.clone()) {
                    return Err(format!("duplicate Elixir dependency module {name}"));
                }
                if p.decls.get(decl).facts.contains(Facts::EXPORTED) {
                    self.types.insert(decl, name);
                    if let Node::Interface { members, .. } = p.nodes.get(item) {
                        self.interfaces.insert(decl, members);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn has_startup(p: &Program, module: &Module) -> bool {
        p.nodes
            .kids(module.init)
            .iter()
            .any(|&id| matches!(p.nodes.get(id), Node::ExprStatement { .. }))
    }

    pub fn exports(generator: &Generator<'_>) -> Result<Vec<DeclId>, String> {
        let p = generator.p;
        let module = generator.current;
        let mut initialized = HashSet::new();
        let supported = p.nodes.kids(module.init).iter().all(|&id| {
            if matches!(p.nodes.get(id), Node::ExprStatement { .. }) {
                return true;
            }
            let Node::InitLet { target, value } = p.nodes.get(id) else {
                return false;
            };
            // The private default console has no runtime binding. Its log
            // calls stay in the function or default expression that uses it.
            initialized.insert(target)
                && (generator.scalar_literal(value)
                    || generator.effects.slots.contains(&target)
                        && matches!(p.nodes.get(value), Node::GetModuleLet { target: owner }
                            if generator.imports.state_variables.contains(&owner))
                    || generator.console(target)
                    || module.path.is_empty() && generator.main_local(target))
        });
        if !supported
            || module.test_init.is_some()
            || !module.tests.is_empty()
            || !module.test_items.is_empty()
            || module.items.iter().any(|&id| match p.nodes.get(id) {
                Node::Function { .. }
                | Node::BodilessFunction { .. }
                | Node::Class { .. }
                | Node::Interface { .. } => false,
                Node::ModuleLet { decl } => {
                    if module.path.is_empty() && generator.main_local(decl) {
                        return false;
                    }
                    !initialized.contains(&decl)
                        || p.decls.get(decl).facts.contains(Facts::VAR)
                            && !generator.effects.slots.contains(&decl)
                        || !(scalar(p.decls.get(decl).ty)
                            || (!p.decls.get(decl).facts.contains(Facts::EXPORTED)
                                && generator.console(decl)))
                }
                _ => true,
            })
        {
            return Err(
                "Elixir imports require functions, scalar constants, interfaces or immutable classes without runtime initialization of stored values or dependency tests"
                    .into(),
            );
        }
        let mut exports = Vec::new();
        for &item in &generator.current.items {
            if let Node::Interface { decl, members } = p.nodes.get(item) {
                if !p.decls.type_params(decl).is_empty()
                    || !p.decls.supers(decl).is_empty()
                    || p.decls.get(decl).facts.contains(Facts::FUN)
                    || !p
                        .nodes
                        .list(members)
                        .iter()
                        .all(|&id| match p.nodes.get(id) {
                            Node::AbstractMethod { decl, .. } | Node::Method { decl, .. } => {
                                signature(generator, decl)
                            }
                            _ => false,
                        })
                {
                    return Err(format!(
                        "unsupported Elixir import interface {}",
                        p.name(decl)
                    ));
                }
                continue;
            }
            if let Node::Class { decl, members } = p.nodes.get(item) {
                if temper_tmpl::host::uses_host(p, decl, &[crate::BACKEND.name]) {
                    if !immutable_host(generator, decl, members) {
                        return Err(format!("unsupported Elixir import class {}", p.name(decl)));
                    }
                    continue;
                }
                if !p.decls.type_params(decl).is_empty()
                    || !p
                        .nodes
                        .list(members)
                        .iter()
                        .all(|&id| match p.nodes.get(id) {
                            Node::Field { decl } => {
                                !p.decls.get(decl).facts.contains(Facts::VAR)
                                    && scalar(p.decls.get(decl).ty)
                            }
                            Node::Method { decl, .. } => signature(generator, decl),
                            _ => false,
                        })
                {
                    return Err(format!("unsupported Elixir import class {}", p.name(decl)));
                }
                continue;
            }
            if let Node::ModuleLet { decl } = p.nodes.get(item) {
                if p.decls.get(decl).facts.contains(Facts::EXPORTED) {
                    exports.push(decl);
                }
                continue;
            }
            let (Node::Function { decl, .. } | Node::BodilessFunction { decl, .. }) =
                p.nodes.get(item)
            else {
                unreachable!()
            };
            if !p.decls.get(decl).facts.contains(Facts::EXPORTED) {
                continue;
            }
            if !signature(generator, decl) {
                return Err(format!(
                    "unsupported Elixir import signature for {}",
                    p.name(decl)
                ));
            }
            exports.push(decl);
        }
        Ok(exports)
    }

    pub fn check_nested(&self, generator: &Generator<'_>) -> Result<(), String> {
        for item in generator.current.all_items() {
            if let Node::Class { decl, .. } | Node::Interface { decl, .. } =
                generator.p.nodes.get(item)
            {
                let name = format!("{}.{}", generator.root, generator.names.get(decl));
                if self.modules.contains(&name) {
                    return Err(format!("duplicate Elixir dependency module {name}"));
                }
            }
        }
        Ok(())
    }
}

pub(super) fn scalar(ty: TypeId) -> bool {
    matches!(
        ty,
        TypeId::BOOLEAN | TypeId::INT32 | TypeId::INT64 | TypeId::FLOAT64 | TypeId::STRING
    )
}

// A connected class wraps a private host value. Callers only use its
// methods, so no layout or heap is shared between directory modules.
fn immutable_host(generator: &Generator<'_>, class: DeclId, members: Kids) -> bool {
    let p = generator.p;
    let params = p.decls.type_params(class);
    if !p.decls.supers(class).is_empty()
        || params
            .iter()
            .any(|&param| !p.decls.supers(param).is_empty())
    {
        return false;
    }
    let simple = |ty| {
        let ty = p.types.non_null(ty);
        scalar(ty)
            || matches!(p.types.get(ty), TypeData::TypeParam { decl } if params.contains(&decl))
    };
    let value = |ty| {
        let ty = p.types.non_null(ty);
        simple(ty)
            || generator.core_type(ty, "core.type List")
                && matches!(p.types.args(ty), [element] if simple(*element))
    };
    let argument = |ty| {
        value(ty)
            || p.types.signature(ty).is_some_and(|callback| {
                !callback.bubbles
                    && !callback.optional.contains(&true)
                    && callback.params.iter().copied().all(value)
                    && (value(callback.result) || callback.result == TypeId::VOID)
            })
    };
    p.nodes
        .list(members)
        .iter()
        .all(|&id| match p.nodes.get(id) {
            Node::Field { decl } => {
                let field = p.decls.get(decl);
                field.facts.contains(Facts::PRIVATE)
                    && !field.facts.contains(Facts::VAR)
                    && value(field.ty)
            }
            Node::Method { decl, .. } | Node::AbstractMethod { decl, .. } => {
                !generator.effects.needs(decl)
                    && p.decls.type_params(decl).is_empty()
                    && p.signature(decl).is_some_and(|s| {
                        !s.bubbles
                            && !s.optional.contains(&true)
                            && s.params.iter().copied().all(argument)
                            && (p.decls.get(decl).kind == DeclKind::Constructor
                                || s.result == TypeId::VOID
                                || value(s.result))
                    })
            }
            _ => false,
        })
}

fn signature(generator: &Generator<'_>, decl: DeclId) -> bool {
    let p = generator.p;
    // All types in this dependency pass the same layout checks before
    // publication. Preserve declaration identity for re-used imported types.
    let params = p.decls.type_params(decl);
    if !params.is_empty()
        && (p.decls.get(decl).kind != DeclKind::Function
            || params
                .iter()
                .any(|&param| !p.decls.supers(param).is_empty()))
    {
        return false;
    }
    let supported = |ty| {
        let ty = p.types.non_null(ty);
        scalar(ty)
            || matches!(p.types.get(ty), TypeData::TypeParam { decl } if params.contains(&decl))
            || temper_tmpl::analysis::nominal_decl(p, ty).is_some_and(|owner| {
                generator.imports.types.contains_key(&owner)
                    || p.decls.get(owner).facts.contains(Facts::EXPORTED)
                        && generator.current.items.iter().any(|&item| {
                            matches!(p.nodes.get(item),
                                Node::Class { decl, .. } | Node::Interface { decl, .. } if decl == owner)
                        })
            })
    };
    let scalar_state = p.decls.get(decl).kind == DeclKind::Function
        && generator.effects.access(decl).is_some_and(|access| {
            !access.reads.is_disjoint(&generator.effects.slots)
                || !access.writes.is_disjoint(&generator.effects.slots)
                || access.uses_imports(generator.imports)
        });
    (!generator.effects.needs(decl) || scalar_state)
        && p.signature(decl).is_some_and(|s| {
            !s.bubbles
                // Direct calls pass omitted arguments as nil. The callee
                // evaluates defaults in its body, just as for local calls.
                && s.params.iter().copied().all(supported)
                && (supported(s.result)
                    || s.result == TypeId::VOID
                    || p.decls.get(decl).kind == DeclKind::Constructor)
        })
}
