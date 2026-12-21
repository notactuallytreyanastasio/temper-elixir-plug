//! Sibling Temper projects share a build directory. Use the producer's
//! naming interface for declarations and its directory path for modules.
use crate::imports::Imports;
use std::collections::HashSet;
use temper_tmpl::{DeclKind, Facts, Program, naming};

pub struct Library {
    pub name: String,
    pub root: String,
}

pub fn link(
    p: &Program,
    names: &naming::NameMap,
    imports: &mut Imports,
    root: &str,
) -> Result<Vec<Library>, String> {
    let mut libraries = Vec::new();
    let mut roots = HashSet::from([root.to_owned()]);
    for used in &p.uses {
        let name = p.name(used.decl);
        if matches!(temper_tmpl::qname::qname_library(name), "core" | "std") {
            continue;
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return Err(format!("invalid Elixir dependency name: {name}"));
        }
        let alias = format!("Temper.{}", Imports::segment(name)?);
        if !roots.insert(alias.clone()) {
            return Err(format!("duplicate Elixir library module {alias}"));
        }
        for id in p.decls.ids() {
            let decl = p.decls.get(id);
            if decl.owner.is_none() {
                continue;
            }
            let owner = p.decls.get(decl.owner);
            if owner.kind != DeclKind::Module || owner.owner != used.decl {
                continue;
            }
            let mut module = alias.clone();
            for part in p.name(decl.owner).split('/').filter(|s| !s.is_empty()) {
                module.push('.');
                module.push_str(&Imports::segment(part)?);
            }
            match decl.kind {
                DeclKind::Class => {
                    imports
                        .types
                        .insert(id, format!("{module}.{}", names.get(id)));
                }
                DeclKind::Function | DeclKind::ModuleLet if !decl.facts.contains(Facts::VAR) => {
                    imports.symbols.insert(id, module);
                }
                _ => {}
            }
        }
        libraries.push(Library {
            name: name.into(),
            root: alias,
        });
    }
    libraries.sort_by_key(|lib| {
        p.library_order
            .iter()
            .position(|name| *name == lib.name)
            .unwrap_or(usize::MAX)
    });
    Ok(libraries)
}
