//! A dependency can share the generated source file without sharing the
//! entry module's state. Publish only functions with a checked scalar ABI.
use crate::translate::Generator;
use std::collections::{HashMap, HashSet};
use temper_tmpl::{DeclId, Facts, Module, Node, Program, TypeId, naming};

#[derive(Default)]
pub(super) struct Imports {
    pub functions: HashMap<DeclId, String>,
    modules: HashSet<String>,
}

impl Imports {
    pub fn contains_module(&self, name: &str) -> bool {
        self.modules.contains(name)
    }

    pub fn dependency(
        &mut self,
        p: &Program,
        module: &Module,
        root: &str,
    ) -> Result<String, String> {
        if !p.nodes.kids(module.init).is_empty()
            || module.test_init.is_some()
            || !module.tests.is_empty()
            || !module.test_items.is_empty()
            || module
                .items
                .iter()
                .any(|&id| !matches!(p.nodes.get(id), Node::Function { .. }))
        {
            return Err(
                "Elixir imports require function-only dependencies without initialization or tests"
                    .into(),
            );
        }
        let mut name = root.to_owned();
        for part in module.path.split('/') {
            let segment = naming::pascal_case(&part.replace('-', "_"));
            if !segment.starts_with(|c: char| c.is_ascii_uppercase())
                || !segment
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(format!("invalid Elixir dependency path: {}", module.path));
            }
            name.push('.');
            name.push_str(&segment);
        }
        if !self.modules.insert(name.clone()) {
            return Err(format!("duplicate Elixir dependency module {name}"));
        }
        Ok(name)
    }

    pub fn exports(generator: &Generator<'_>) -> Result<Vec<DeclId>, String> {
        let p = generator.p;
        let mut exports = Vec::new();
        for &item in &generator.current.items {
            let Node::Function { decl, .. } = p.nodes.get(item) else {
                unreachable!()
            };
            if !p.decls.get(decl).facts.contains(Facts::EXPORTED) {
                continue;
            }
            let scalar = |ty| {
                matches!(
                    ty,
                    TypeId::BOOLEAN
                        | TypeId::INT32
                        | TypeId::INT64
                        | TypeId::FLOAT64
                        | TypeId::STRING
                )
            };
            if generator.effects.needs(decl)
                || !p.decls.type_params(decl).is_empty()
                || !p.signature(decl).is_some_and(|s| {
                    !s.bubbles
                        && !s.optional.contains(&true)
                        && s.params.iter().copied().all(scalar)
                        && (scalar(s.result) || s.result == TypeId::VOID)
                })
            {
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
