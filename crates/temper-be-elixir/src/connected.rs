//! Remove selected reference bodies before analysis. A host callback can
//! have completely different dependencies and effects from its fallback.
use temper_tmpl::{Builder, DeclId, Module, Node, Program, host};

pub fn lower(p: &Program) -> Option<Program> {
    let mut replacements = vec![];
    for item in p.modules.iter().flat_map(Module::all_items) {
        if let Node::Function { decl, params, .. } = p.nodes.get(item)
            && host::uses_host(p, decl, &[crate::BACKEND.name])
        {
            replacements.push((item, decl, params));
        }
    }
    if replacements.is_empty() {
        return None;
    }
    let mut b = Builder::from_program(p.clone());
    for (item, decl, params) in replacements {
        let host = b.bodiless_function(decl, p.nodes.list(params));
        b.replace_with(item, host);
    }
    Some(b.finish())
}

pub fn implementation<'a>(
    p: &'a Program,
    module: &Module,
    decl: DeclId,
) -> Result<&'a str, String> {
    let name = p.name(decl);
    let path = match module.path.as_str() {
        "" => format!("_connected/{name}.ex"),
        dir => format!("{dir}/_connected/{name}.ex"),
    };
    p.host
        .files
        .iter()
        .find(|file| file.path == path)
        .map(|file| file.text.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            format!("Elixir host implementation required for @connected {name}: expected {path}")
        })
}
