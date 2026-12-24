//! Experimental Elixir backend for Temper libraries.
mod bindings;
mod connected;
mod constants;
mod copies;
mod cse;
mod immediate;
mod imports;
mod init;
mod libraries;
mod mix;
mod module_inputs;
mod names;
mod recursive;
#[cfg(any(unix, windows))]
mod runner;
mod scalar;
mod sequence;
mod state;
mod translate;

use temper_tmpl::{Backend, OutFile, Program, QNames, naming, version::RuntimeVersion};

pub const BACKEND: Backend = Backend {
    name: "elixir",
    comment: "#",
    runtime: &[],
    runtime_version: &RuntimeVersion {
        spots: &[],
        unpublished: &[],
    },
    rules: &names::RULES,
    translate: |p, _| translate(p),
    default: false,
    #[cfg(any(unix, windows))]
    tools: Some(&temper_tmpl::Tools {
        prepare: None,
        test: runner::test,
        run: |dir, lib, _| {
            use temper_tmpl::tools::{program, tool};
            program(
                std::process::Command::new(tool("ELIXIR", "elixir"))
                    .current_dir(dir.join(&lib.name))
                    .arg("run.exs"),
                "elixir",
            )
        },
    }),
    #[cfg(not(any(unix, windows)))]
    tools: None,
};

pub use libraries::Workspace;

pub fn translate(p: &Program) -> Result<Vec<OutFile>, String> {
    Workspace::default().translate(p)
}

impl Workspace {
    /// Keep producer effects scoped to one dependency-ordered build.
    pub fn translate(&mut self, p: &Program) -> Result<Vec<OutFile>, String> {
        let mut published = Self::default();
        let files = generate(p, self, &mut published)?;
        self.extend(published);
        Ok(files)
    }
}

fn generate(
    p: &Program,
    workspace: &Workspace,
    published: &mut Workspace,
) -> Result<Vec<OutFile>, String> {
    // Elixir can evaluate a value despite a static type mismatch. Resolve
    // those wrappers before analysis, retaining ordinary runtime failures.
    let profile = temper_tmpl::Profile {
        native: temper_tmpl::Features::RUNS_TYPE_ERRORS,
        ..temper_tmpl::Profile::full()
    };
    let settled = temper_tmpl::errors::settle(p, &profile);
    let p = settled.as_ref().unwrap_or(p);
    let connected = connected::lower(p);
    let p = connected.as_ref().unwrap_or(p);
    let machines = temper_tmpl::coroutines::lower(
        p,
        temper_tmpl::coroutines::CoroutineStrategy::TranslateToRegularFunction,
    )?;
    let p = machines.as_ref().unwrap_or(p);
    let lowered = temper_tmpl::switches::to_if_chains(p);
    let p = lowered.as_ref().unwrap_or(p);
    let immediate = immediate::lower(p);
    let p = immediate.as_ref().unwrap_or(p);
    let recursive = recursive::lower(p);
    let p = recursive.as_ref().unwrap_or(p);
    let folded = constants::lower(p);
    let p = temper_tmpl::reach::partition(folded.as_ref().unwrap_or(p), |_| false);
    // Never silently substitute the reference body of a declaration
    // that requires host code on this backend.
    for item in p.modules.iter().flat_map(|m| m.all_items()) {
        use temper_tmpl::Node::*;
        let Function { decl, .. } = p.nodes.get(item) else {
            continue;
        };
        if temper_tmpl::host::uses_host(&p, decl, &[BACKEND.name]) {
            return Err(format!(
                "Elixir host implementation required for @connected {}",
                p.name(decl)
            ));
        }
    }
    let (p, mut joins) = sequence::lower(scalar::lower(init::lower(module_inputs::lower(p))));
    let qnames = QNames::derive(&p);
    let p = copies::lower(p, &qnames);
    let entry_index = if p.modules.len() == 1 {
        0
    } else {
        p.modules
            .iter()
            .position(|m| m.path.is_empty())
            .ok_or("Elixir requires a root module")?
    };
    let name = &p.library.name;
    let alias = naming::pascal_case(&name.replace('-', "_"));
    if !alias.starts_with(|c: char| c.is_ascii_uppercase())
        || !alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("invalid Elixir module name for {name}"));
    }
    let root = format!("Temper.{alias}");
    let names = naming::assign_qualified(&p, &names::RULES)?;
    let mut imports = imports::Imports::default();
    imports.libraries = libraries::link(&p, &names, &mut imports, &root, workspace)?;
    let identity = state::Identity::analyze(&p);
    let mut text = String::new();
    let mut network = false;
    for lib in &imports.libraries {
        text.push_str(&format!("unless Code.ensure_loaded?({}), do: Code.require_file(\"../../{}/lib/main.ex\", __DIR__)\n", lib.root, lib.name));
    }
    text.push_str(&libraries::check_exports(&p, &names, &imports));
    let mut startup = Vec::new();
    let mut files = Vec::new();
    // A client importing ".." runs after the root. Keep definitions in
    // dependency order and schedule its effects after the root initializer.
    let clients = p.modules[entry_index + 1..]
        .iter()
        .filter(|m| imports::Imports::has_startup(&p, m))
        .map(|m| imports::Imports::module_name(m, &root))
        .collect::<Result<Vec<_>, _>>()?;
    let host_types = std::cell::OnceCell::new();
    for (index, module) in p.modules.iter().enumerate() {
        let entry = index == entry_index;
        let alias = if entry {
            root.clone()
        } else {
            imports.dependency(module, &root)?
        };
        let mut from_classes = std::collections::HashSet::new();
        let mut from_functions = std::collections::HashSet::new();
        for item in module.all_items().chain(module.tests.iter().copied()) {
            let refs = temper_tmpl::analysis::module_refs(&p, item);
            if matches!(
                p.nodes.get(item),
                temper_tmpl::Node::Class { .. } | temper_tmpl::Node::Interface { .. }
            ) {
                from_classes.extend(refs.iter().copied());
            }
            from_functions.extend(refs);
        }
        // Tests run in a separate ExUnit module. Expose only the private
        // library functions it actually calls across the module boundary.
        let parts = temper_tmpl::analysis::test_parts(&p, module);
        from_classes.extend(&parts.used);
        // Elixir closes over a value. A later rebinding or a forward reference
        // requires a shared cell or recursive lowering instead.
        let mut assigned = std::collections::HashSet::new();
        let mut unstable = temper_tmpl::analysis::assigned_captures(&p);
        for root in module.roots() {
            temper_tmpl::analysis::walk(&p, root, &mut |id| {
                if let temper_tmpl::Node::Assign { local, .. }
                | temper_tmpl::Node::SetModuleLet { target: local, .. } = p.nodes.get(id)
                {
                    assigned.insert(local);
                }
                if let temper_tmpl::Node::Block { stmts }
                | temper_tmpl::Node::BlockValue { stmts, .. } = p.nodes.get(id)
                {
                    let children = p.nodes.list(stmts);
                    for (index, &stmt) in children.iter().enumerate() {
                        if let temper_tmpl::Node::Let { local, init: None } = p.nodes.get(stmt)
                            && sequence::initialized_in_arms(&p, &children[index + 1..], local)
                        {
                            joins.insert(local);
                        }
                    }
                    for group in temper_tmpl::analysis::function_groups(&p, children) {
                        unstable.extend(group.early);
                    }
                }
            });
        }
        let analysis = translate::Generator {
            host_types: &host_types,
            runs_type_errors: settled.is_some(),
            current: module,
            imports: &imports,
            unstable: &unstable,
            joins: &joins,
            ordered_maps: &Default::default(),
            assigned: &assigned,
            bound: None,
            binary_sizes: &[],
            effects: &Default::default(),
            layouts: &Default::default(),
            threaded: false,
            root: &alias,
            testing: None,
            class: None,
            receiver: "",
            heap: "state",
            locals: &Default::default(),
            cse: &Default::default(),
            modules: &Default::default(),
            from_classes: &from_classes,
            from_functions: &from_functions,
            p: &p,
            names: &names,
            qnames: &qnames,
            helpers: &Default::default(),
            loop_defs: &Default::default(),
            loops: &Default::default(),
            loop_owner: "",
            needs_wrap: &std::cell::Cell::new(false),
        };
        // Reuse the exact private list patterns used by code generation.
        let effects = state::Effects::analyze(&p, module, &analysis, &identity);
        let generator = translate::Generator {
            ordered_maps: &analysis.ordered_map_locals(module),
            effects: &effects,
            layouts: &translate::updates::layouts(&p, module, &effects),
            ..analysis
        };
        let layout = published.record(&generator);
        if !entry {
            let exports = imports::Imports::exports(&generator)?;
            if effects.public_state && index > entry_index {
                return Err("Elixir stateful clients must precede the library root".into());
            }
            if effects.public_state || imports::Imports::has_startup(&p, module) {
                // The frontend orders modules once, including shared dependencies.
                if index < entry_index {
                    startup.push(alias.clone());
                }
                text.push_str(&generator.module(module, &[], &[], layout)?);
            } else {
                text.push_str(&generator.dependency(module, layout)?);
            }
            text.push('\n');
            network |= generator
                .helpers
                .borrow()
                .contains(include_str!("net.ex").trim_end());
            imports.register_types(&p, module, &alias, &names)?;
            if effects.public_state {
                imports.state_modules.insert(alias.clone());
                if effects.imports_at_startup {
                    imports.state_initializers.insert(alias.clone());
                }
                for &slot in &effects.slots {
                    imports
                        .state_keys
                        .insert(slot, vec![format!("{{{alias}, :{}}}", names.get(slot))]);
                }
            }
            for decl in exports {
                if effects.slots.contains(&decl) {
                    imports.state_variables.insert(decl);
                } else if effects.needs(decl)
                    && let Some(access) = effects.access(decl)
                {
                    imports.state_functions.insert(decl, access.clone());
                }
                imports.symbols.insert(decl, alias.clone());
            }
            continue;
        }
        imports.check_nested(&generator)?;
        text.push_str(&generator.module(module, &startup, &clients, layout)?);
        let host = generator.bindings(module)?;
        files = vec![
            OutFile {
                path: format!("{name}/mix.exs"),
                text: mix::project(
                    &alias,
                    &p,
                    host.as_ref(),
                    generator.extends_protocol_in_tests(),
                    network
                        || generator
                            .helpers
                            .borrow()
                            .contains(include_str!("net.ex").trim_end()),
                    &imports.libraries,
                )?,
            },
            OutFile {
                path: format!("{name}/test/test_helper.exs"),
                text: "ExUnit.start()\n".into(),
            },
            OutFile {
                path: format!("{name}/run.exs"),
                text: format!(
                    "unless Code.ensure_loaded?({alias}), do: Code.require_file(\"lib/main.ex\", __DIR__)\n{alias}.temper_main()\n"
                ),
            },
        ];
        if let Some(host) = host {
            if host.debugger {
                files.push(OutFile {
                    path: format!("{name}/LICENSE-PLUG"),
                    text: include_str!("LICENSE-PLUG").into(),
                });
            }
            if !host.children.is_empty() {
                files.push(OutFile {
                    path: format!("{name}/lib/application.ex"),
                    text: mix::application(&alias, &host),
                });
            }
            files.push(OutFile {
                path: format!("{name}/lib/bindings.ex"),
                text: host.text,
            });
        }
        if !module.tests.is_empty() {
            files.push(OutFile {
                path: format!("{name}/test/main_test.exs"),
                text: generator.tests(module, &parts)?,
            });
        }
        if index + 1 < p.modules.len() {
            let exports = imports::Imports::exports(&generator)?;
            imports.register_types(&p, module, &alias, &names)?;
            for decl in exports {
                imports.symbols.insert(decl, alias.clone());
            }
            text.push('\n');
        }
    }
    files.push(OutFile {
        path: format!("{name}/lib/main.ex"),
        text,
    });
    Ok(files)
}
