//! Remove selected reference bodies before analysis. A host callback can
//! have completely different dependencies and effects from its fallback.
use std::collections::HashMap;
use temper_tmpl::{Builder, DeclId, DeclKind, Module, Node, Program, TypeId, host};

// No entry means no evidence. None records conflicting host types.
pub(crate) type HostTypes = HashMap<TypeId, Option<String>>;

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

fn module_type(target: &str) -> Option<String> {
    (crate::bindings::alias_name(target) && target.split('.').next() != Some("Elixir"))
        .then(|| format!("Elixir.{target}.t()"))
}

fn mapped_type(path: &str, text: &str, parameter: &str) -> Result<String, String> {
    let types: std::collections::BTreeMap<String, String> =
        serde_json::from_str(text).map_err(|err| format!("{path}: {err}"))?;
    types
        .get(parameter)
        .filter(|_| types.len() == 1)
        .and_then(|target| module_type(target))
        .ok_or_else(|| format!("{path}: expected a module name for {parameter}"))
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

    fn direct_type_inputs(&self, decl: DeclId) -> bool {
        let params = self.p.decls.type_params(decl);
        !params.is_empty()
            && self.p.signature(decl).is_some_and(|sig| {
                !sig.bubbles
                    && !sig.optional.contains(&true)
                    && params.iter().all(|&param| {
                        self.p.decls.supers(param).is_empty()
                            && sig.params.contains(&self.p.decls.get(param).ty)
                    })
            })
    }

    fn mapped_inputs(
        &self,
        decl: DeclId,
        path: &str,
        text: &str,
    ) -> Result<Vec<(TypeId, String)>, String> {
        let params = self.p.decls.type_params(decl);
        let types: std::collections::BTreeMap<String, String> =
            serde_json::from_str(text).map_err(|err| format!("{path}: {err}"))?;
        if !self.direct_type_inputs(decl) || types.len() != params.len() {
            return Err(format!(
                "{path}: expected one mapping per unbounded direct input type parameter"
            ));
        }
        params
            .iter()
            .map(|&param| {
                let key = self.p.name(param);
                let ty = types
                    .get(key)
                    .and_then(|target| match target.as_str() {
                        "pid()" => Some("pid()".to_owned()),
                        _ => module_type(target),
                    })
                    .ok_or_else(|| format!("{path}: expected a module name or pid() for {key}"))?;
                Ok((self.p.decls.get(param).ty, ty))
            })
            .collect()
    }

    fn bound_spec(
        &self,
        decl: DeclId,
        name: &str,
        bindings: &[(TypeId, String)],
        constraint: &str,
    ) -> Option<String> {
        let sig = self.p.signature(decl)?;
        let value = |ty| self.host_type_with(ty, bindings);
        let args = sig
            .params
            .iter()
            .map(|&ty| self.connected_argument(ty, &value))
            .collect::<Option<Vec<_>>>()?;
        Some(format!(
            "@spec {name}({}) :: {}{constraint}\n",
            args.join(", "),
            value(sig.result)?
        ))
    }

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
        if let Some(file) = self.p.host.files.iter().find(|file| file.path == path) {
            let bindings = self.mapped_inputs(decl, &path, &file.text)?;
            return self
                .bound_spec(decl, name, &bindings, "")
                .ok_or_else(|| format!("{path}: unsupported type in connected spec"));
        }
        if let [param] = self.p.decls.type_params(decl)
            && self.direct_type_inputs(decl)
            && let Some(sig) = self.p.signature(decl)
            && self.p.decls.get(*param).ty == sig.result
        {
            return Ok(self
                .bound_spec(decl, name, &[(sig.result, "t".to_owned())], " when t: var")
                .unwrap_or_default());
        }
        Ok(self.connected_spec(decl, name, None).unwrap_or_default())
    }

    // Link callee type parameters to the caller parameters actually supplied
    // at each call. Each parameter can acquire a type and then a conflict at
    // most once, so recursive cycles settle without relying on source order.
    fn infer_host_types(&self) -> HostTypes {
        let p = self.p;
        let mut callers: HashMap<TypeId, Vec<TypeId>> = HashMap::new();
        let mut pending = Vec::new();
        for module in &p.modules {
            for item in module.all_items() {
                match p.nodes.get(item) {
                    Node::BodilessFunction { decl, .. } if host::is_user_connected(p, decl) => {
                        let path = format!("{}/{}.types.json", directory(module), p.name(decl));
                        if let Some(file) = p.host.files.iter().find(|file| file.path == path)
                            && let Ok(bindings) = self.mapped_inputs(decl, &path, &file.text)
                        {
                            pending.extend(bindings.into_iter().map(|(ty, name)| (ty, Some(name))));
                        }
                    }
                    Node::Class { decl, members }
                        if host::uses_host(p, decl, &[crate::BACKEND.name]) =>
                    {
                        let members = p.nodes.list(members);
                        let mutable = self.has_mutable_field(members);
                        if let Ok(Some((ty, name))) =
                            self.connected_wrapper(module, decl, mutable, members)
                        {
                            pending.push((ty, Some(name)));
                        }
                    }
                    Node::Function { decl, body, .. } if !p.decls.type_params(decl).is_empty() => {
                        temper_tmpl::analysis::walk(p, body, &mut |node| {
                            let (callee, args) = match p.nodes.get(node) {
                                Node::CallFunction {
                                    callee, type_args, ..
                                } => (callee, type_args),
                                Node::New {
                                    ctor, type_args, ..
                                } => (p.decls.get(ctor).owner, type_args),
                                _ => return,
                            };
                            let formal = p.decls.type_params(callee);
                            let actual = p.types.args_of(args);
                            if formal.len() != actual.len() {
                                return;
                            }
                            for (&param, &ty) in formal.iter().zip(actual) {
                                if p.decls
                                    .type_params(decl)
                                    .iter()
                                    .any(|&d| p.decls.get(d).ty == ty)
                                {
                                    callers.entry(p.decls.get(param).ty).or_default().push(ty);
                                }
                            }
                        });
                    }
                    _ => {}
                }
            }
        }
        let mut resolved = HostTypes::new();
        while let Some((ty, mut target)) = pending.pop() {
            if let Some(previous) = resolved.get(&ty) {
                if previous.is_none() || previous == &target {
                    continue;
                }
                target = None;
            }
            if let Some(next) = callers.get(&ty) {
                pending.extend(next.iter().map(|&caller| (caller, target.clone())));
            }
            resolved.insert(ty, target);
        }
        resolved
    }

    pub(super) fn connected_caller_spec(&self, decl: DeclId) -> Option<String> {
        if !self.direct_type_inputs(decl) || self.p.host.files.is_empty() {
            return None;
        }
        let resolved = self.host_types.get_or_init(|| self.infer_host_types());
        let bindings = self
            .p
            .decls
            .type_params(decl)
            .iter()
            .map(|&param| {
                let ty = self.p.decls.get(param).ty;
                Some((ty, resolved.get(&ty)?.clone()?))
            })
            .collect::<Option<Vec<_>>>()?;
        self.bound_spec(decl, self.names.get(decl), &bindings, "")
    }

    // A connected constructor normally has an opaque host result. Only
    // identity captures let us tie the stored value to its input type.
    pub(super) fn connected_wrapper(
        &self,
        module: &Module,
        class: DeclId,
        mutable: bool,
        members: &[temper_tmpl::NodeId],
    ) -> Result<Option<(TypeId, String)>, String> {
        let base = format!("{}/{}", directory(module), self.p.name(class));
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
        let value = |ty| self.host_type_with(ty, wrapper.map_or(&[][..], std::slice::from_ref));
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
    if let Some((operation @ ("binary_entry" | "has_key" | "field" | "struct_entry"), spec)) =
        implementation
            .strip_prefix("Temper.Interop.")
            .and_then(|call| call.split_once('('))
    {
        let invalid_field = || format!("{path}: expected {operation} with a literal field name");
        let spec = spec.strip_suffix(')').ok_or_else(invalid_field)?;
        let (field, projection) = if operation == "struct_entry" {
            let (field, rest) = spec.split_once(',').ok_or_else(invalid_field)?;
            (field, Some(rest.trim()))
        } else {
            (spec, None)
        };
        let field = field_name(field).ok_or_else(invalid_field)?;
        let signature = p
            .signature(decl)
            .filter(|sig| immutable_method && !sig.bubbles && !sig.optional.contains(&true));
        let expected = match operation {
            "field" => "(): scalar",
            "has_key" => "(String): Boolean",
            _ => "(String): String?",
        };
        let invalid = || format!("{path}: {operation} requires an immutable {expected} method");
        let sig = signature.ok_or_else(invalid)?;
        match (operation, arguments, sig.params, sig.result) {
            (
                "field",
                [receiver],
                [],
                TypeId::STRING | TypeId::BOOLEAN | TypeId::INT32 | TypeId::INT64 | TypeId::FLOAT64,
            ) => return Ok(format!("{receiver}.{field}")),
            ("has_key", [receiver, key], [TypeId::STRING], TypeId::BOOLEAN) => {
                return Ok(format!("Elixir.Map.has_key?({receiver}.{field}, {key})"));
            }
            ("struct_entry", [receiver, key], [TypeId::STRING], result)
                if p.types.nullable_of(TypeId::STRING) == Some(result) =>
            {
                return projection.and_then(|spec| struct_entry(receiver, key, field, spec))
                    .ok_or_else(|| format!("{path}: expected a struct module list, literal field and optional unary remote capture"));
            }
            ("binary_entry", [receiver, key], [TypeId::STRING], result)
                if p.types.nullable_of(TypeId::STRING) == Some(result) =>
            {
                // Pin the dynamic key. Unfetched fields and nested form values are not text.
                return Ok(format!(
                    "case {receiver}.{field} do\n  %{{^{key} => text}} when is_binary(text) -> text\n  _ -> nil\nend"
                ));
            }
            _ => return Err(invalid()),
        }
    }
    let values = arguments.join(", ");
    if let Some(capture) = implementation.strip_prefix('&')
        && let Some(call) = option_call(capture, arguments)
    {
        return Ok(call);
    }
    if let Some((target, arity)) = implementation
        .strip_prefix('&')
        .and_then(|s| s.split_once('/'))
        && remote_target(target)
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

fn field_name(atom: &str) -> Option<&str> {
    atom.strip_prefix(':')
        .filter(|s| s.len() <= 255 && identifier(s))
}

// Match the module as well as the field so an ordinary map cannot stand
// in for a host struct. Only transform a field after a successful match.
fn struct_entry(receiver: &str, key: &str, field: &str, spec: &str) -> Option<String> {
    let (modules, tail) = spec.strip_prefix('[')?.split_once(']')?;
    let modules = modules.split(',').map(str::trim).collect::<Vec<_>>();
    if !modules.iter().all(|name| crate::bindings::alias_name(name)) {
        return None;
    }
    let tail = tail.trim_start().strip_prefix(',')?.trim();
    let (member, result) = match tail.split_once(',') {
        Some((member, transform)) => {
            let capture = transform.trim().strip_prefix('&')?;
            (member.trim(), option_call(capture, &["entry".to_owned()])?)
        }
        None => (tail, "entry".to_owned()),
    };
    let member = field_name(member)?;
    let modules = modules.join(", ");
    Some(format!(
        "case {receiver}.{field}[{key}] do\n  %kind{{{member}: entry}} when kind in [{modules}] -> {result}\n  _ -> nil\nend"
    ))
}

fn remote_target(target: &str) -> bool {
    let Some((module, function)) = target.rsplit_once('.') else {
        return false;
    };
    crate::bindings::alias_name(module)
        && identifier(function.strip_suffix(['?', '!']).unwrap_or(function))
}

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Only substitute complete placeholders in a flat remote call. Arguments
// are already bound variables. Elixir handles all other capture syntax.
fn option_call(capture: &str, arguments: &[String]) -> Option<String> {
    let (target, params) = capture.strip_suffix(')')?.split_once('(')?;
    if !remote_target(target) || arguments.is_empty() {
        return None;
    }
    let mut used = vec![false; arguments.len()];
    let mut keywords = false;
    let mut values = Vec::new();
    for param in params.split(',') {
        let param = param.trim();
        let (key, value) = match param.split_once(": ") {
            Some((key, value)) if identifier(key) => {
                keywords = true;
                (Some(key), value.trim_start())
            }
            None if !keywords => (None, param),
            _ => return None,
        };
        let value = if matches!(value, "[]" | "true" | "false") {
            value
        } else {
            let digits = value.strip_prefix('&')?;
            if digits.starts_with('0') || !digits.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let index = digits.parse::<usize>().ok()?.checked_sub(1)?;
            *used.get_mut(index)? = true;
            &arguments[index]
        };
        values.push(match key {
            Some(key) => format!("{key}: {value}"),
            None => value.to_owned(),
        });
    }
    used.iter()
        .all(|&seen| seen)
        .then(|| format!("{target}({})", values.join(", ")))
}

#[cfg(test)]
mod tests {
    use super::option_call;

    #[test]
    fn inline_only_complete_flat_captures() {
        let args = ["text".to_owned(), "limit".to_owned()];
        assert_eq!(
            option_call("Host.fetch!(&1, length: &2, again: &2)", &args).as_deref(),
            Some("Host.fetch!(text, length: limit, again: limit)")
        );
        for capture in [
            "Host.fetch(&1)",
            "Host.fetch(&1, &3)",
            "Host.fetch(&0, &1, &2)",
            "Host.fetch(&1, &02)",
            "Host.fetch(&1, length: &2 + 1)",
            "Host.fetch(&1, length: &2, &1)",
            "Host.fetch(&1, Host.size(&2))",
            "Host.fetch(&1, &2) # comment",
            "local(&1, &2)",
        ] {
            assert_eq!(option_call(capture, &args), None, "{capture}");
        }
    }
}
