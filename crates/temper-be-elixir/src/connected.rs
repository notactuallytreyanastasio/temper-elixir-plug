//! Remove selected reference bodies before analysis. A host callback can
//! have completely different dependencies and effects from its fallback.
use temper_tmpl::{Builder, DeclId, DeclKind, Module, Node, Program, host};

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

pub fn call(
    p: &Program,
    module: &Module,
    decl: DeclId,
    arguments: &[String],
) -> Result<String, String> {
    let owner = p.decls.get(decl).owner;
    let name = if p.decls.get(owner).kind == DeclKind::Class {
        format!("{}/{}", p.name(owner), p.name(decl))
    } else {
        p.name(decl).to_owned()
    };
    let path = match module.path.as_str() {
        "" => format!("_connected/{name}.ex"),
        dir => format!("{dir}/_connected/{name}.ex"),
    };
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
