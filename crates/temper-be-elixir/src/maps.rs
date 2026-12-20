//! A BEAM map can answer key-based queries, but does not record insertion
//! order. Only replace a builder when the entire mutation is private.
use super::{Code, DeclId, Generator, Kids, Node, NodeId};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapUpdate {
    Put,
    PutNew,
    Delete,
    Merge,
    Overlay,
}

impl Generator<'_> {
    // A native map has already discarded insertion order. Project from the
    // original pairs only while we can prove where the receiver came from.
    pub(super) fn map_pairs(&self, receiver: NodeId) -> Option<NodeId> {
        let n = &self.p.nodes;
        let receiver = match n.get(receiver) {
            Node::Upcast { value } => value,
            _ => receiver,
        };
        let Node::New { ctor, args, .. } = n.get(receiver) else {
            return None;
        };
        let [pairs] = n.list(args) else { return None };
        (self.qname(ctor) == "core.type Map.constructor()").then_some(*pairs)
    }

    pub(super) fn map_projection(
        &self,
        pairs: NodeId,
        method: &str,
        lines: &mut Vec<String>,
    ) -> Code {
        let input = self.eval(pairs, lines)?;
        let prefix = self.module_prefix("Enum");
        if method == "core.type Mapped.keys()" {
            return Ok(format!(
                "{prefix}Enum.uniq({prefix}Enum.map({input}, &elem(&1, 0)))"
            ));
        }
        self.helpers
            .borrow_mut()
            .insert(include_str!("map_entries.ex").trim_end());
        let entries = format!("temper_map_entries({input})");
        if method == "core.type Mapped.values()" {
            return Ok(format!("{prefix}Enum.map({entries}, &elem(&1, 1))"));
        }
        Ok(entries)
    }

    pub(super) fn map_operand(&self, id: NodeId) -> bool {
        let ty = self.p.types.non_null(self.p.nodes.ty(id));
        self.core_type(ty, "core.type Map") || self.core_type(ty, "core.type Mapped")
    }

    pub(crate) fn map_update(&self, params: Kids, body: NodeId) -> Option<MapUpdate> {
        use Node::*;
        let n = &self.p.nodes;
        let param = |id| match n.get(id) {
            Param { decl } => Some(decl),
            _ => None,
        };
        let read = |id| match n.get(id) {
            Local { local } => Some(local),
            _ => None,
        };
        let method = |id, expected: &str| {
            let CallMethod {
                receiver,
                method,
                args,
                ..
            } = n.get(id)
            else {
                return None;
            };
            (self.qname(method) == expected).then_some((receiver, n.list(args)))
        };
        match (n.list(params), n.kids(body)) {
            ([source, key, value], [branch]) => {
                let If {
                    cond,
                    then,
                    els: Some(other),
                } = n.get(*branch)
                else {
                    return None;
                };
                let (map, [lookup]) = method(cond, "core.type Mapped.has()")? else {
                    return None;
                };
                let returned = |block| match n.kids(block) {
                    [stmt] => match n.get(*stmt) {
                        Return { value } => value,
                        _ => None,
                    },
                    _ => None,
                };
                let CallFunction { callee, args, .. } = n.get(returned(other)?) else {
                    return None;
                };
                let [dest, k, v] = n.list(args) else {
                    return None;
                };
                let source = param(*source)?;
                let key = param(*key)?;
                (self.core_type(n.ty(map), "core.type Map")
                    && read(map)? == source
                    && read(*lookup)? == key
                    && read(returned(then)?)? == source
                    && read(*dest)? == source
                    && read(*k)? == key
                    && read(*v)? == param(*value)?
                    && self.is_put(callee))
                .then_some(MapUpdate::PutNew)
            }
            ([source, key, rest @ ..], [init, write, finish]) => {
                let Let {
                    local,
                    init: Some(make),
                } = n.get(*init)
                else {
                    return None;
                };
                let Return {
                    value: Some(snapshot),
                } = n.get(*finish)
                else {
                    return None;
                };
                let (map, []) = method(make, "core.type Mapped.toMapBuilder()")? else {
                    return None;
                };
                let (result, []) = method(snapshot, "core.type Mapped.toMap()")? else {
                    return None;
                };
                if !self.core_type(n.ty(map), "core.type Map")
                    || read(map)? != param(*source)?
                    || read(result)? != local
                {
                    return None;
                }
                let key = param(*key)?;
                match (rest, n.get(*write)) {
                    ([value], ExprStatement { expr }) => {
                        let (dest, [k, v]) = method(expr, "core.type MapBuilder.set()")? else {
                            return None;
                        };
                        (read(dest)? == local && read(*k)? == key && read(*v)? == param(*value)?)
                            .then_some(MapUpdate::Put)
                    }
                    // Map.delete ignores a miss, but Temper remove bubbles.
                    // Prove the guarded removal cannot take its panic path.
                    (
                        [],
                        If {
                            cond,
                            then,
                            els: None,
                        },
                    ) => {
                        let (checked, [k]) = method(cond, "core.type Mapped.has()")? else {
                            return None;
                        };
                        let [stmt] = n.kids(then) else { return None };
                        let ExprStatement { expr } = n.get(*stmt) else {
                            return None;
                        };
                        let OrElse { body, fallback } = n.get(expr) else {
                            return None;
                        };
                        let (dest, [removed]) = method(body, "core.type MapBuilder.remove()")?
                        else {
                            return None;
                        };
                        (read(checked)? == param(*source)?
                            && read(*k)? == key
                            && read(dest)? == local
                            && read(*removed)? == key
                            && matches!(n.get(fallback), Panic {}))
                        .then_some(MapUpdate::Delete)
                    }
                    _ => None,
                }
            }
            ([source, entries], [finish]) => {
                let Return { value: Some(fold) } = n.get(*finish) else {
                    return None;
                };
                let (list, [seed, callback]) = method(fold, "core.type Listed.reduceFrom()")?
                else {
                    return None;
                };
                if read(*seed)? != param(*source)? || !self.core_type(n.ty(list), "core.type List")
                {
                    return None;
                }
                // A map contributes each key once. The exact put fold below
                // makes insertion order unobservable without exposing toList.
                let update = if let Some((map, [])) = method(list, "core.type Mapped.toList()") {
                    if !self.core_type(n.ty(map), "core.type Map") || read(map)? != param(*entries)?
                    {
                        return None;
                    }
                    MapUpdate::Overlay
                } else if read(list)? == param(*entries)? {
                    MapUpdate::Merge
                } else {
                    return None;
                };
                let FunctionLiteral { params, body, .. } = n.get(*callback) else {
                    return None;
                };
                let ([state, item], [ret]) = (n.list(params), n.kids(body)) else {
                    return None;
                };
                let Return { value: Some(call) } = n.get(*ret) else {
                    return None;
                };
                let CallFunction { callee, args, .. } = n.get(call) else {
                    return None;
                };
                let [acc, key, value] = n.list(args) else {
                    return None;
                };
                let entry = param(*item)?;
                if read(*acc)? != param(*state)?
                    || !self.pair_field(*key, entry, "key")
                    || !self.pair_field(*value, entry, "value")
                    || !self.is_put(callee)
                {
                    return None;
                }
                Some(update)
            }
            _ => None,
        }
    }

    fn is_put(&self, callee: DeclId) -> bool {
        self.p.modules[0].all_items().any(|id| {
            matches!(self.p.nodes.get(id), Node::Function {decl,params,body}
                if decl == callee && self.p.nodes.list(params).len() == 3
                    // Only inspect direct builder writes. A conditional
                    // helper may call itself or another conditional helper.
                    && self.p.nodes.kids(body).len() == 3
                    && self.map_update(params, body) == Some(MapUpdate::Put))
        })
    }
}
