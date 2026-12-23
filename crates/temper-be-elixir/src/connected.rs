//! Remove selected reference bodies before analysis. A host callback can
//! have completely different dependencies and effects from its fallback.
use temper_tmpl::{Builder, DeclId, DeclKind, Module, Node, Program, TypeId, host};

pub fn lower(p: &Program) -> Option<Program> {
    let mut replacements = vec![];
    let mut methods = vec![];
    for item in p.modules.iter().flat_map(Module::all_items) {
        if let Node::Function { decl, params, .. } = p.nodes.get(item)
            && host::uses_host(p, decl, &[crate::BACKEND.name])
        {
            replacements.push((item, decl, params));
        } else if let Node::Class { decl, members } = p.nodes.get(item)
            && host::uses_host(p, decl, &[crate::BACKEND.name])
        {
            for &member in p.nodes.list(members) {
                if let Node::Method { decl, params, .. } = p.nodes.get(member) {
                    methods.push((member, decl, params));
                }
            }
        }
    }
    if replacements.is_empty() && methods.is_empty() {
        return None;
    }
    let mut b = Builder::from_program(p.clone());
    for (item, decl, params) in replacements {
        let host = b.bodiless_function(decl, p.nodes.list(params));
        b.replace_with(item, host);
    }
    // Preserve signatures and field mutability for call lowering. The
    // class emitter supplies the actual bodies from the host files.
    for (member, decl, params) in methods {
        let body = b.block(&[]);
        let method = b.method(decl, p.nodes.list(params), body);
        b.replace_with(member, method);
    }
    Some(b.finish())
}

fn directory(module: &Module) -> String {
    match module.path.as_str() {
        "" => "_connected".to_owned(),
        dir => format!("{dir}/_connected"),
    }
}

fn mapped_type(path: &str, text: &str, parameter: &str) -> Result<String, String> {
    let types: std::collections::BTreeMap<String, String> =
        serde_json::from_str(text).map_err(|err| format!("{path}: {err}"))?;
    let target = types
        .get(parameter)
        .filter(|target| {
            types.len() == 1
                && crate::bindings::alias_name(target)
                && target.split('.').next() != Some("Elixir")
        })
        .ok_or_else(|| format!("{path}: expected a module name for {parameter}"))?;
    Ok(format!("Elixir.{target}.t()"))
}

impl crate::translate::Generator<'_> {
    // Callbacks cross a connected boundary at their native arity. Only
    // substitute the same direct types accepted by the surrounding spec.
    fn connected_argument(
        &self,
        ty: TypeId,
        value: &impl Fn(TypeId) -> Option<String>,
    ) -> Option<String> {
        if let Some(plain) = value(ty) {
            return Some(plain);
        }
        let callback = self.host_callback(ty)?;
        let args = callback
            .params
            .iter()
            .copied()
            .map(value)
            .collect::<Option<Vec<_>>>()?;
        let result = value(callback.result)?;
        if args.is_empty() {
            Some(format!("(-> {result})"))
        } else {
            Some(format!("({} -> {result})", args.join(", ")))
        }
    }

    // Preserve an unconstrained parameter passed through as the result.
    // A concrete host implementation may restrict it to a named module's t().
    pub(super) fn connected_function_spec(
        &self,
        decl: DeclId,
        name: &str,
    ) -> Result<String, String> {
        let path = format!(
            "{}/{}.types.json",
            directory(self.current),
            self.p.name(decl)
        );
        let file = self.p.host.files.iter().find(|file| file.path == path);
        let pass_through = || {
            let sig = self.p.signature(decl)?;
            let [param] = self.p.decls.type_params(decl) else {
                return None;
            };
            if sig.bubbles
                || sig.optional.contains(&true)
                || !self.p.decls.supers(*param).is_empty()
                || !matches!(self.p.types.get(sig.result), temper_tmpl::TypeData::TypeParam { decl } if decl == *param)
                || !sig.params.contains(&sig.result)
            {
                return None;
            }
            Some((sig, self.p.name(*param)))
        };
        let Some((sig, parameter)) = pass_through() else {
            if file.is_some() {
                return Err(format!(
                    "{path}: expected one unbounded type parameter shared by input and result"
                ));
            }
            return Ok(self.connected_spec(decl, name, None).unwrap_or_default());
        };
        let (ty, constraint) = if let Some(file) = file {
            (mapped_type(&path, &file.text, parameter)?, "")
        } else {
            ("t".to_owned(), " when t: var")
        };
        let value = |arg| {
            if arg == sig.result {
                Some(ty.clone())
            } else {
                self.host_type(arg)
            }
        };
        let mut args = Vec::new();
        for &arg in sig.params {
            if let Some(concrete) = self.connected_argument(arg, &value) {
                args.push(concrete);
            } else if file.is_some() {
                return Err(format!("{path}: unsupported parameter in connected spec"));
            } else {
                return Ok(String::new());
            }
        }
        Ok(format!(
            "@spec {name}({}) :: {ty}{constraint}\n",
            args.join(", ")
        ))
    }

    // A connected constructor normally has an opaque host result. Only
    // identity captures let us tie the stored value to its input type.
    pub(super) fn connected_wrapper(
        &self,
        class: DeclId,
        mutable: bool,
        members: &[temper_tmpl::NodeId],
    ) -> Result<Option<(TypeId, String)>, String> {
        let base = format!("{}/{}", directory(self.current), self.p.name(class));
        let path = format!("{base}.types.json");
        let files = &self.p.host.files;
        let Some(file) = files.iter().find(|file| file.path == path) else {
            return Ok(None);
        };
        let [param] = self.p.decls.type_params(class) else {
            return Err(format!("{path}: expected one class type parameter"));
        };
        let ty = self.p.decls.get(*param).ty;
        let ctor = members.iter().find_map(|&id| match self.p.nodes.get(id) {
            Node::Method { decl, .. } | Node::AbstractMethod { decl, .. }
                if self.p.decls.get(decl).kind == DeclKind::Constructor =>
            {
                self.p.signature(decl)
            }
            _ => None,
        });
        let implementation = format!("{base}/constructor.ex");
        if mutable
            || !self.p.decls.supers(*param).is_empty()
            || !ctor.is_some_and(|s| s.params == [ty])
            || !files
                .iter()
                .any(|f| f.path == implementation && f.text.trim() == "&Elixir.Function.identity/1")
        {
            return Err(format!(
                "{path}: expected an immutable unbounded wrapper with a single type parameter input and &Elixir.Function.identity/1"
            ));
        }
        Ok(Some((
            ty,
            mapped_type(&path, &file.text, self.p.name(*param))?,
        )))
    }

    // Only use for plain host calls. Mutable class wrappers also receive
    // and return a state map that the Temper signature doesn't describe.
    pub(super) fn connected_spec(
        &self,
        decl: DeclId,
        name: &str,
        wrapper: Option<&(TypeId, String)>,
    ) -> Option<String> {
        let sig = self.p.signature(decl)?;
        if sig.bubbles || sig.optional.contains(&true) {
            return None;
        }
        let kind = self.p.decls.get(decl).kind;
        let receiver = if wrapper.is_some() {
            "t()"
        } else {
            "%__MODULE__{}"
        };
        let value = |ty| match wrapper {
            Some((param, target)) if ty == *param => Some(target.clone()),
            _ => self.host_type(ty),
        };
        let mut args = Vec::new();
        if kind == DeclKind::Method {
            args.push(receiver.to_owned());
        }
        for &ty in sig.params {
            args.push(self.connected_argument(ty, &value)?);
        }
        let result = if kind == DeclKind::Constructor {
            receiver.to_owned()
        } else {
            value(sig.result)?
        };
        Some(format!("@spec {name}({}) :: {result}\n", args.join(", ")))
    }
}

pub fn call(
    p: &Program,
    module: &Module,
    decl: DeclId,
    arguments: &[String],
    immutable_method: bool,
) -> Result<String, String> {
    let owner = p.decls.get(decl).owner;
    let name = if p.decls.get(owner).kind == DeclKind::Class {
        format!("{}/{}", p.name(owner), p.name(decl))
    } else {
        p.name(decl).to_owned()
    };
    let directory = directory(module);
    let path = format!("{directory}/{name}.ex");
    let implementation = p
        .host
        .files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.text.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            format!("Elixir host implementation required for @connected {name}: expected {path}")
        })?;
    let mut expression = host_expression(
        p,
        decl,
        arguments,
        immutable_method,
        implementation,
        &path,
        &name,
    )?;
    let aliases = format!("{directory}/elixir.aliases.json");
    if let Some(file) = p.host.files.iter().find(|file| file.path == aliases) {
        let targets: std::collections::BTreeMap<String, String> =
            serde_json::from_str(&file.text).map_err(|err| format!("{aliases}: {err}"))?;
        let mut lines = Vec::new();
        for (alias, target) in targets {
            if alias.contains('.')
                || alias == "Elixir"
                || !crate::bindings::alias_name(&alias)
                || !crate::bindings::alias_name(&target)
                || target.split('.').next() == Some("Elixir")
            {
                return Err(format!(
                    "{aliases}: invalid Elixir alias {alias:?} for {target:?}"
                ));
            }
            // Only Elixir resolves identifiers. An occurrence in a string or
            // comment may add an unused alias, but never changes the source.
            if expression.contains(&alias) {
                lines.push(format!("alias Elixir.{target}, as: {alias}, warn: false"));
            }
        }
        if !lines.is_empty() {
            lines.push(expression);
            expression = format!("(\n{}\n)", crate::translate::indent(&lines.join("\n")));
        }
    }
    Ok(expression)
}

fn host_expression(
    p: &Program,
    decl: DeclId,
    arguments: &[String],
    immutable_method: bool,
    implementation: &str,
    path: &str,
    name: &str,
) -> Result<String, String> {
    if let Some(spec) = implementation.strip_prefix("Temper.Interop.binary_entry(") {
        let field = spec
            .strip_prefix(':')
            .and_then(|s| s.strip_suffix(')'))
            .filter(|s| {
                s.len() <= 255
                    && s.starts_with(|c: char| c.is_ascii_lowercase())
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .ok_or_else(|| {
                format!("{path}: expected binary_entry(:field) with a literal field name")
            })?;
        let [receiver, key] = arguments else {
            return Err(format!("{path}: expected receiver and one key"));
        };
        if !immutable_method
            || !p.signature(decl).is_some_and(|sig| {
                sig.params == [TypeId::STRING]
                    && p.types.nullable_of(TypeId::STRING) == Some(sig.result)
            })
        {
            return Err(format!(
                "{path}: binary_entry requires an immutable (String): String? method"
            ));
        }
        // Pin the dynamic key. Unfetched fields and nested form values are not text.
        return Ok(format!(
            "case {receiver}.{field} do\n  %{{^{key} => text}} when is_binary(text) -> text\n  _ -> nil\nend"
        ));
    }
    let values = arguments.join(", ");
    // Only a plain remote capture can become a direct call. Leave other
    // expressions, including captures with placeholders, to Elixir.
    if let Some((target, arity)) = implementation
        .strip_prefix('&')
        .and_then(|s| s.split_once('/'))
        && let Some((module, function)) = target.rsplit_once('.')
        && crate::bindings::alias_name(module)
        // Remote names may overlap Kernel imports such as length/1.
        && function.starts_with(|c: char| c.is_ascii_lowercase())
        && function.strip_suffix(['?', '!']).unwrap_or(function).bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !arity.is_empty()
        && arity.bytes().all(|b| b.is_ascii_digit())
    {
        if arity != arguments.len().to_string() {
            return Err(format!(
                "{path}: expected arity {} for @connected {name}, got {arity}",
                arguments.len()
            ));
        }
        return Ok(format!("{target}({values})"));
    }
    // Keep a trailing comment from swallowing the invocation.
    Ok(if implementation.contains(['\n', '#']) {
        format!(
            "(\n{}\n).({values})",
            crate::translate::indent(implementation)
        )
    } else {
        format!("({implementation}).({values})")
    })
}
