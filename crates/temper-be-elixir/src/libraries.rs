//! Sibling Temper projects share a build directory. Use the producer's
//! naming interface for declarations and its directory path for modules.
use crate::imports::Imports;
use std::collections::HashSet;
use temper_tmpl::{DeclKind, Facts, Program, naming};

pub struct Library {
    pub name: String,
    pub version: String,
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
            version: used.version.clone(),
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

// External naming interfaces carry source signatures, but not the producer's
// state analysis. Check the actual compiled exports before any initializer
// can run. Optional parameters can otherwise mask a leading state argument.
pub fn check_exports(p: &Program, names: &naming::NameMap, imports: &Imports) -> String {
    if imports.libraries.is_empty() {
        return String::new();
    }
    let mut exports = Vec::new();
    for id in p.decls.ids() {
        let decl = p.decls.get(id);
        let Some(module) = imports
            .symbols
            .get(&id)
            .or_else(|| imports.types.get(&decl.owner))
        else {
            continue;
        };
        let name = if decl.kind == DeclKind::Constructor {
            "new"
        } else {
            names.get(id)
        };
        let arity = match decl.kind {
            DeclKind::ModuleLet => 0,
            DeclKind::Constructor | DeclKind::Function | DeclKind::Getter | DeclKind::Method => {
                let Some(sig) = p.signature(id) else { continue };
                sig.params.len()
                    + usize::from(matches!(decl.kind, DeclKind::Getter | DeclKind::Method))
            }
            _ => continue,
        };
        exports.push(format!("{{{module}, :{name}, {arity}}}"));
    }
    if exports.is_empty() {
        return String::new();
    }
    format!(
        r#"
for {{owner, name, arity}} <- [
  {}
] do
  unless Code.ensure_loaded?(owner) and function_exported?(owner, name, arity) and
           not function_exported?(owner, name, arity + 1) do
    raise ArgumentError, "expected stateless Temper export #{{inspect(owner)}}.#{{name}}/#{{arity}}"
  end
end

"#,
        exports.join(",\n  ")
    )
}
