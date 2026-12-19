//! Optional host-facing modules. Compile separately so ordinary Temper tests
//! can exercise the portable functions without loading Plug or starting Mix.
use crate::translate::{Generator, indent};
use serde::Deserialize;
use std::collections::HashSet;
use temper_tmpl::{Facts, Module, Node, TypeId};

const FILE: &str = "elixir.bindings.json";

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Binding {
    Plug {
        module: String,
        function: String,
        inputs: Vec<String>,
        update: String,
    },
    Conn {
        module: String,
        function: String,
        inputs: Vec<String>,
    },
    StringOrFalse {
        module: String,
        function: String,
    },
}

// Only known host fields can appear as atoms in the generated source.
fn field(name: &str) -> Result<TypeId, String> {
    match name {
        "method" | "host" | "request_path" | "query_string" => Ok(TypeId::STRING),
        "port" => Ok(TypeId::INT32),
        "halted" => Ok(TypeId::BOOLEAN),
        _ => Err(format!("unsupported Plug.Conn field {name:?}")),
    }
}

fn module_name(name: &str) -> bool {
    name.starts_with("Temper.")
        && name.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_uppercase())
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

impl Generator<'_> {
    pub(crate) fn bindings(&self, m: &Module) -> Result<Option<String>, String> {
        let Some(file) = self.p.host.files.iter().find(|file| file.path == FILE) else {
            return Ok(None);
        };
        let bindings: Vec<Binding> =
            serde_json::from_str(&file.text).map_err(|e| format!("{FILE}: {e}"))?;
        let mut seen = HashSet::new();
        let mut modules = vec![];
        for (index, binding) in bindings.iter().enumerate() {
            let (module, function) = match binding {
                Binding::Plug {
                    module, function, ..
                }
                | Binding::Conn {
                    module, function, ..
                }
                | Binding::StringOrFalse { module, function } => (module, function),
            };
            let context = format!("{FILE} binding {} ({function})", index + 1);
            if !module_name(module)
                || module == self.root
                || module.starts_with(&format!("{}.", self.root))
                || !seen.insert(module)
            {
                return Err(format!(
                    "{context}: invalid, conflicting or duplicate module {module:?}"
                ));
            }
            let body = self
                .binding(m, function, binding)
                .map_err(|e| format!("{context}: {e}"))?;
            modules.push(format!("defmodule {module} do\n{}\nend\n", indent(&body)));
        }
        Ok(Some(modules.join("\n")))
    }

    fn binding(&self, m: &Module, function: &str, binding: &Binding) -> Result<String, String> {
        let decl = m
            .items
            .iter()
            .find_map(|&id| match self.p.nodes.get(id) {
                Node::Function { decl, .. } if self.p.name(decl) == function => Some(decl),
                _ => None,
            })
            .ok_or("expected an exported top-level function")?;
        let d = self.p.decls.get(decl);
        let sig = self
            .p
            .types
            .signature(d.ty)
            .ok_or("missing function signature")?;
        if !d.facts.contains(Facts::EXPORTED)
            || !self.p.decls.type_params(decl).is_empty()
            || sig.bubbles
            || sig.optional.iter().any(|&x| x)
            || self.effects.needs(decl)
        {
            return Err("expected an exported, non-generic function with required arguments, no bubbles and no mutable heap".into());
        }
        let name = self.names.get(decl);
        let target = format!("{}.{name}", self.root);
        let (inputs, update) = match binding {
            Binding::StringOrFalse { .. } => {
                if sig.params != [TypeId::STRING]
                    || self.p.types.nullable_of(TypeId::STRING) != Some(sig.result)
                {
                    return Err("expected (String): String?".into());
                }
                return Ok(format!(
                    "def {name}(text) when is_binary(text), do: {target}(text) || false"
                ));
            }
            Binding::Conn { inputs, .. } => (inputs, None),
            Binding::Plug { inputs, update, .. } => (inputs, Some(update)),
        };
        if inputs.len() != sig.params.len() {
            return Err(format!("expected {} inputs", sig.params.len()));
        }
        let mut body_key = None;
        let mut args = vec![];
        for (input, &ty) in inputs.iter().zip(sig.params) {
            let (expected, value) = if let Some(key) = input.strip_prefix("body_params.") {
                if update.is_none()
                    || body_key.is_some()
                    || key.is_empty()
                    || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                {
                    return Err("expected one simple body_params key on a plug".into());
                }
                body_key = Some(key);
                (TypeId::STRING, "value".to_owned())
            } else if input == "scheme" {
                (TypeId::STRING, "Atom.to_string(conn.scheme)".to_owned())
            } else {
                (field(input)?, format!("conn.{input}"))
            };
            if ty != expected {
                return Err(format!("incompatible input type for {input}"));
            }
            args.push(value);
        }
        let call = format!("{target}({})", args.join(", "));
        let Some(update) = update else {
            let conn = if args.is_empty() { "_conn" } else { "conn" };
            return Ok(format!("def {name}(%Plug.Conn{{}} = {conn}), do: {call}"));
        };
        if field(update)? != sig.result {
            return Err(format!("incompatible result type for {update}"));
        }
        let write = format!("%{{conn | {update}: {call}}}");
        let callback = if let Some(key) = body_key {
            format!(
                r#"def call(%Plug.Conn{{body_params: %{{"{key}" => value}}}} = conn, []) when is_binary(value) do
  if String.valid?(value), do: {write}, else: conn
end"#
            )
        } else {
            format!("def call(%Plug.Conn{{}} = conn, []), do: {write}")
        };
        Ok(format!(
            "@behaviour Plug\n\n@impl true\ndef init([]), do: []\n\n@impl true\n{callback}\ndef call(conn, []), do: conn"
        ))
    }
}
