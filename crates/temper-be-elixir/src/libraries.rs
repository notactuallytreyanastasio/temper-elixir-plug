//! Sibling Temper projects share a build directory. Use the producer's
//! naming interface for declarations and its directory path for modules.
use crate::imports::Imports;
use std::collections::{BTreeSet, HashMap, HashSet};
use temper_tmpl::{DeclKind, Facts, Program, naming};

/// The naming interface does not carry state effects. Associate each
/// published Elixir function with the qualified scalar slots it accesses.
#[derive(Default)]
pub struct Workspace {
    slots: HashMap<(String, String), Vec<String>>,
}

impl Workspace {
    pub(super) fn extend(&mut self, other: Self) {
        self.slots.extend(other.slots);
    }

    pub(super) fn record(&mut self, g: &crate::translate::Generator<'_>) -> Option<String> {
        use temper_tmpl::Node;
        let mut layout = Vec::new();
        for &item in &g.current.items {
            let (Node::Function { decl, .. } | Node::ModuleLet { decl }) = g.p.nodes.get(item)
            else {
                continue;
            };
            if !g.p.decls.get(decl).facts.contains(Facts::EXPORTED) {
                continue;
            }
            let mut slots = BTreeSet::new();
            if g.effects.slots.contains(&decl) {
                if let Some(key) = g.dependency_slot(decl) {
                    slots.insert(key);
                }
            } else if g.effects.needs(decl)
                && let Some(access) = g.effects.access(decl)
            {
                for &id in access.reads.iter().chain(&access.writes) {
                    if let Some(keys) = g.imports.state_keys.get(&id) {
                        slots.extend(keys.iter().cloned());
                    } else if g.effects.slots.contains(&id)
                        && let Some(key) = g.dependency_slot(id)
                    {
                        slots.insert(key);
                    }
                }
            }
            if !slots.is_empty() {
                let name = g.names.get(decl);
                let keys: Vec<_> = slots.into_iter().collect();
                layout.push(format!(":{name} => [{}]", keys.join(", ")));
                self.slots
                    .insert((g.root.to_owned(), name.to_owned()), keys);
            }
        }
        // Persist the same per-export keys in the BEAM for consumers
        // compiling against installed packages. No extra public functions.
        (!layout.is_empty()).then(|| format!(
            "Elixir.Module.register_attribute(__MODULE__, :temper_state, persist: true)\n@temper_state %{{{}}}",
            layout.join(", ")
        ))
    }
}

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
    workspace: &Workspace,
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
            if matches!(decl.kind, DeclKind::Function | DeclKind::ModuleLet)
                && let Some(keys) = workspace
                    .slots
                    .get(&(module.clone(), names.get(id).to_owned()))
            {
                imports.sibling_keys.extend(keys.iter().cloned());
                imports.state_keys.insert(id, keys.clone());
                if decl.kind == DeclKind::Function {
                    // Producer declaration IDs are local to its program. Mark
                    // this imported call as opaque and select its actual keys
                    // when building the caller's initial snapshot.
                    imports.state_functions.insert(
                        id,
                        crate::state::Access {
                            reads: HashSet::from([id]),
                            writes: HashSet::from([id]),
                            opaque: true,
                        },
                    );
                } else {
                    imports.state_variables.insert(id);
                }
                imports.symbols.insert(id, module);
                continue;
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
        let keys = imports.state_keys.get(&id);
        let arity = arity + usize::from(keys.is_some());
        let layout = keys.map_or_else(|| "nil".into(), |keys| format!("[{}]", keys.join(", ")));
        exports.push(format!("{{{module}, :{name}, {arity}, {layout}}}"));
    }
    if exports.is_empty() {
        return String::new();
    }
    format!(
        r#"
for {{owner, name, arity, keys}} <- [
  {}
] do
  unless Code.ensure_loaded?(owner) and function_exported?(owner, name, arity) and
           not function_exported?(owner, name, arity + 1) do
    convention = if keys, do: :stateful, else: :stateless
    raise ArgumentError, "expected #{{convention}} Temper export #{{inspect(owner)}}.#{{name}}/#{{arity}}"
  end

  if keys do
    case owner.__info__(:attributes)[:temper_state] do
      [%{{^name => ^keys}}] -> :ok
      _ -> raise ArgumentError, "incompatible Temper state for #{{inspect(owner)}}.#{{name}}/#{{arity}}"
    end
  end
end

"#,
        exports.join(",\n  ")
    )
}
