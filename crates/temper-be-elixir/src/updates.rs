//! Recognize immutable copy constructors by declaration identity. Skipping a
//! constructor is valid only if its entire body copies parameters into fields.
use super::{Code, Generator};
use crate::state::Effects;
use std::collections::{HashMap, HashSet};
use temper_tmpl::{DeclId, DeclKind, Facts, Kids, Module, Node, NodeId, Program};

/// For each eligible constructor, the destination fields in *argument* order.
pub(crate) type Layouts = HashMap<DeclId, Vec<DeclId>>;

pub(crate) fn layouts(p: &Program, module: &Module, effects: &Effects) -> Layouts {
    let mut result = HashMap::new();
    for &item in &module.items {
        let Node::Class { decl, members } = p.nodes.get(item) else {
            continue;
        };
        if temper_tmpl::host::uses_host(p, decl, &[crate::BACKEND.name])
            || effects.needs_identity(decl)
            || !p.decls.type_params(decl).is_empty()
        {
            continue;
        }
        let members = p.nodes.list(members);
        let fields: HashSet<_> = members
            .iter()
            .filter_map(|&m| match p.nodes.get(m) {
                Node::Field { decl } => Some(decl),
                _ => None,
            })
            .collect();
        for &member in members {
            if let Node::Method { decl, params, body } = p.nodes.get(member)
                && p.decls.get(decl).kind == DeclKind::Constructor
                && !effects.needs(decl)
                && let Some(layout) = layout(p, &fields, params, body)
            {
                result.insert(decl, layout);
            }
        }
    }
    result
}

fn layout(
    p: &Program,
    fields: &HashSet<DeclId>,
    params: Kids,
    body: NodeId,
) -> Option<Vec<DeclId>> {
    let nodes = &p.nodes;
    let params = nodes.list(params);
    if fields.len() != params.len() || fields.len() != nodes.kids(body).len() {
        return None;
    }
    let mut remaining = fields.clone();
    let mut by_param = HashMap::new();
    for &stmt in nodes.kids(body) {
        let Node::SetField {
            object,
            field,
            value,
        } = nodes.get(stmt)
        else {
            return None;
        };
        let Node::Local { local } = nodes.get(value) else {
            return None;
        };
        if !matches!(nodes.get(object), Node::This {}) || !remaining.remove(&field) {
            return None;
        }
        by_param.insert(local, field);
    }
    params
        .iter()
        .map(|&param| {
            let Node::Param { decl } = nodes.get(param) else {
                return None;
            };
            if p.decls.get(decl).facts.contains(Facts::OPTIONAL) {
                return None;
            }
            by_param.remove(&decl)
        })
        .collect()
}

impl Generator<'_> {
    pub(super) fn construct(&self, ctor: DeclId, args: Kids, lines: &mut Vec<String>) -> Code {
        let fallback = |lines: &mut Vec<String>| self.call_member(ctor, None, args, lines);
        let Some(fields) = self.layouts.get(&ctor) else {
            return fallback(lines);
        };
        let nodes = &self.p.nodes;
        let args = nodes.list(args);
        if args.len() != fields.len()
            || args
                .iter()
                .any(|&id| matches!(nodes.get(id), Node::Omitted {}))
        {
            return fallback(lines);
        }

        // Only skip direct reads of the same field on a stable binding.
        // Count matching reads to choose the base with the fewest changes.
        let copied = |field, arg| {
            let Node::GetField {
                field: read,
                object,
            } = nodes.get(arg)
            else {
                return None;
            };
            if read != field {
                return None;
            }
            let key = match nodes.get(object) {
                Node::This {} => DeclId::NONE,
                Node::Local { local } => local,
                Node::GetModuleLet { target } if self.main_local(target) => target,
                _ => return None,
            };
            Some((key, object))
        };
        let mut counts = HashMap::new();
        let mut best = None;
        let mut most = 0;
        for (&field, &arg) in fields.iter().zip(args) {
            if let Some((key, object)) = copied(field, arg) {
                let n = counts.entry(key).or_insert(0);
                *n += 1;
                if *n > most {
                    most = *n;
                    best = Some((key, object));
                }
            }
        }
        let Some((key, object)) = best else {
            return fallback(lines);
        };
        let base = self.eval(object, lines)?;
        let mut changes = vec![];
        for (&field, &arg) in fields.iter().zip(args) {
            if copied(field, arg).is_some_and(|(source, _)| source == key) {
                continue;
            }
            let value = self.eval(arg, lines)?;
            changes.push(format!("{}: {value}", self.names.get(field)));
        }
        if changes.is_empty() {
            Ok(base)
        } else {
            Ok(format!("%{{{base} | {}}}", changes.join(", ")))
        }
    }
}
