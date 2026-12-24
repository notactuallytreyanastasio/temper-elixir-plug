//! A BEAM map can answer key-based queries, but does not record insertion
//! order. Only replace a builder when the entire mutation is private.
use super::{Code, DeclId, Generator, Kids, Node, NodeId};
use std::collections::{HashMap, HashSet};
use temper_tmpl::{Module, analysis::walk};

#[derive(Default)]
pub(crate) struct MapOrder {
    pub(super) locals: HashSet<DeclId>,
    pub inputs: HashMap<DeclId, Vec<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MapUpdate {
    Put,
    PutNew,
    Delete,
    Merge,
    Overlay,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Projection {
    Keys,
    Values,
    Entries,
    Collect,
    Each,
}

impl Projection {
    pub(super) fn of(method: &str) -> Option<Self> {
        match method {
            "core.type Mapped.keys()" => Some(Self::Keys),
            "core.type Mapped.values()" => Some(Self::Values),
            "core.type Mapped.toList()" => Some(Self::Entries),
            "core.type Mapped.toListWith()" => Some(Self::Collect),
            "core.type Mapped.forEach()" => Some(Self::Each),
            _ => None,
        }
    }
}

impl Generator<'_> {
    fn uncast(&self, id: NodeId) -> NodeId {
        match self.p.nodes.get(id) {
            Node::Upcast { value } => value,
            _ => id,
        }
    }

    fn map_pairs(&self, receiver: NodeId) -> Option<NodeId> {
        let n = &self.p.nodes;
        let Node::New { ctor, args, .. } = n.get(self.uncast(receiver)) else {
            return None;
        };
        let [pairs] = n.list(args) else { return None };
        (self.qname(ctor) == "core.type Map.constructor()").then_some(*pairs)
    }

    // Module constants must be safe to read without re-running the source
    // initializer. Only fold literal pairs of scalars, with Int or String keys.
    pub(super) fn constant_map(&self, value: NodeId) -> Option<(String, String)> {
        let n = &self.p.nodes;
        if !self.core_type(n.ty(value), "core.type Map") {
            return None;
        }
        let Node::ListLit { items } = n.get(self.map_pairs(value)?) else {
            return None;
        };
        let mut keys = Vec::new();
        let mut values = std::collections::HashMap::new();
        for &item in n.list(items) {
            let Node::New { ctor, args, .. } = n.get(item) else {
                return None;
            };
            let [key, value] = n.list(args) else {
                return None;
            };
            if self.qname(ctor) != "core.type Pair.constructor()"
                || !matches!(n.get(*key), Node::StringLit { .. } | Node::Int32Lit { .. })
                || !self.scalar_literal(*value)
            {
                return None;
            }
            let key = self.render(*key, &mut vec![]).ok()?;
            let value = self.render(*value, &mut vec![]).ok()?;
            if values.insert(key.clone(), value).is_none() {
                keys.push(key);
            }
        }
        let pairs = keys
            .iter()
            .map(|key| format!("{key} => {}", values[key]))
            .collect::<Vec<_>>();
        Some((
            format!("[{}]", keys.join(", ")),
            format!("%{{{}}}", pairs.join(", ")),
        ))
    }

    fn map_local(&self, receiver: NodeId) -> Option<DeclId> {
        match self.p.nodes.get(self.uncast(receiver)) {
            Node::Local { local } | Node::GetModuleLet { target: local } => Some(local),
            _ => None,
        }
    }

    fn snapshot_source(&self, value: NodeId) -> Option<NodeId> {
        if let Node::CallMethod {
            receiver, method, ..
        } = self.p.nodes.get(self.uncast(value))
            && self.qname(method) == "core.type Mapped.toMap()"
        {
            Some(receiver)
        } else {
            None
        }
    }

    fn capture_source(&self, value: NodeId) -> Option<NodeId> {
        if let Node::GetField { field, object } = self.p.nodes.get(self.uncast(value))
            && self.p.name(field) == "groups"
            && self.qname(field).starts_with("std/regex.type ")
        {
            Some(object)
        } else {
            None
        }
    }

    fn map_origin(&self, value: NodeId) -> bool {
        self.map_pairs(value).is_some()
            || self.snapshot_source(value).is_some()
            || self.capture_source(value).is_some()
    }

    pub(super) fn ordered_receiver(
        &self,
        id: NodeId,
        receiver: NodeId,
        method: &str,
        lines: &mut Vec<String>,
    ) -> Code {
        let value = self.uncast(receiver);
        if !self.core_type(self.p.nodes.ty(value), "core.type Map") {
            return self.map_view(receiver, lines);
        }
        if let Some(pairs) = self.map_pairs(value) {
            self.ordered_map(pairs, lines)
        } else if let Some(local) = self.map_local(value)
            && self.ordered_maps.locals.contains(&local)
        {
            Ok(self.names.get(local).to_owned())
        } else if let Node::GetModuleLet { target } = self.p.nodes.get(value)
            && !self.main_local(target)
            && let Some((keys, _)) = self.initializer(target).and_then(|v| self.constant_map(v))
        {
            Ok(format!("{{{keys}, {}()}}", self.root_name(target)))
        } else if let Some(source) = self.capture_source(value) {
            // A find expression can bubble or have effects. Evaluate it once.
            let hit = self.eval(source, lines)?;
            Ok(format!(
                "(case {hit} do %{{group_keys: keys, groups: groups}} -> {{keys, groups}} end)"
            ))
        } else if let Some(source) = self.snapshot_source(value) {
            self.ordered_receiver(id, source, method, lines)
        } else {
            Err(self.unsupported(id, method))
        }
    }

    // Only keep the order alongside a native map for a stable binding whose
    // constructor we can see and whose order is actually observed.
    pub(crate) fn ordered_map_locals(&self, module: &Module) -> MapOrder {
        let n = &self.p.nodes;
        let mut captured = HashSet::new();
        let mut calls = Vec::new();
        let mut constructed = HashSet::new();
        let mut projected = HashSet::new();
        for root in module.roots() {
            walk(self.p, root, &mut |id| match self.p.nodes.get(id) {
                Node::FunctionRef { target } => {
                    captured.insert(target);
                }
                Node::CallFunction { callee, args, .. } => calls.push((callee, args)),
                Node::Let {
                    local,
                    init: Some(value),
                } if !self.assigned.contains(&local) && self.map_origin(value) => {
                    constructed.insert(local);
                }
                Node::InitLet { target, value }
                    if self.map_origin(value) && self.main_local(target) =>
                {
                    constructed.insert(target);
                }
                Node::Upcast { value }
                    if self.core_type(self.p.nodes.ty(id), "core.type Mapped")
                        && let Some(local) = self.map_local(value) =>
                {
                    projected.insert(local);
                }
                Node::CallMethod {
                    receiver, method, ..
                } if let Some(local) = self.map_local(receiver)
                    && (Projection::of(&self.qname(method)).is_some()
                        || matches!(
                            self.qname(method).as_str(),
                            "core.type Mapped.toMapBuilder()" | "core.type Mapped.toMap()"
                        )) =>
                {
                    projected.insert(local);
                }
                _ => {}
            });
        }
        // A private, directly called traversal can accept the ordered pair.
        // Exports and first-class functions retain the native map convention.
        let mut inputs = HashMap::<DeclId, Vec<usize>>::new();
        for item in module.all_items() {
            let Node::Function { decl, params, body } = n.get(item) else {
                continue;
            };
            if self.visibility(decl) != "defp"
                || captured.contains(&decl)
                || self.map_update(params, body).is_some()
            {
                continue;
            }
            for (pos, &param) in n.list(params).iter().enumerate() {
                let Node::Param { decl: local } = n.get(param) else {
                    continue;
                };
                if projected.contains(&local)
                    && !self.assigned.contains(&local)
                    && self.core_type(self.p.decls.get(local).ty, "core.type Map")
                    && !self
                        .p
                        .decls
                        .get(local)
                        .facts
                        .contains(temper_tmpl::Facts::OPTIONAL)
                {
                    constructed.insert(local);
                    inputs.entry(decl).or_default().push(pos);
                }
            }
        }
        for (callee, args) in calls {
            if let Some(positions) = inputs.get(&callee) {
                for &pos in positions {
                    if let Some(&actual) = n.list(args).get(pos)
                        && let Some(local) = self.map_local(actual)
                    {
                        projected.insert(local);
                    }
                }
            }
        }
        constructed.retain(|d| {
            projected.contains(d) && self.core_type(self.p.decls.get(*d).ty, "core.type Map")
        });
        MapOrder {
            locals: constructed,
            inputs,
        }
    }

    pub(super) fn call_arguments(
        &self,
        id: NodeId,
        callee: DeclId,
        args: Kids,
        lines: &mut Vec<String>,
    ) -> Result<Vec<String>, String> {
        let Some(positions) = self.ordered_maps.inputs.get(&callee) else {
            return self.args(args, lines);
        };
        self.p
            .nodes
            .list(args)
            .iter()
            .enumerate()
            .map(|(pos, &arg)| {
                if positions.contains(&pos) {
                    self.ordered_receiver(id, arg, "ordered map argument", lines)
                } else {
                    self.eval(arg, lines)
                }
            })
            .collect()
    }

    // Ordinary uses, including captures and returns, see only the native map.
    pub(super) fn local_read(&self, local: DeclId) -> String {
        let name = self.names.get(local);
        if self.ordered_maps.locals.contains(&local) {
            format!("elem({name}, 1)")
        } else {
            name.to_owned()
        }
    }

    fn ordered_map(&self, pairs: NodeId, lines: &mut Vec<String>) -> Code {
        let input = self.eval(pairs, lines)?;
        self.helpers
            .borrow_mut()
            .insert(include_str!("ordered_map.ex").trim_end());
        Ok(format!("temper_ordered_map({input})"))
    }

    pub(super) fn bind_local(&self, local: DeclId, value: NodeId, lines: &mut Vec<String>) -> Code {
        let name = self.names.get(local);
        if self.ordered_maps.locals.contains(&local) {
            let ordered = self.ordered_receiver(value, value, "ordered map snapshot", lines)?;
            return Ok(format!("{name} = {ordered}"));
        }
        let rhs = self.expression(value, lines)?;
        self.cse.borrow_mut().bind(value, name);
        Ok(rhs.bind(name, self.heap))
    }

    pub(super) fn map_projection(
        &self,
        id: NodeId,
        receiver: NodeId,
        method: &str,
        projection: Projection,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Code {
        let prefix = self.module_prefix("Enum");
        if projection == Projection::Keys
            && let Some(pairs) = self.map_pairs(receiver)
        {
            let input = self.eval(pairs, lines)?;
            return Ok(format!(
                "{prefix}Enum.uniq({prefix}Enum.map({input}, &elem(&1, 0)))"
            ));
        }
        let ordered = self.ordered_receiver(id, receiver, method, lines)?;
        let transform = match (projection, args) {
            (Projection::Keys, []) => return Ok(format!("elem({ordered}, 0)")),
            (Projection::Values, []) => "fn _, value -> value end".to_owned(),
            (Projection::Entries, []) => "&{&1, &2}".to_owned(),
            (Projection::Collect, [callback]) => self.eval(*callback, lines)?,
            (Projection::Each, [callback]) => {
                let visit = self.eval(*callback, lines)?;
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("map_each.ex").trim_end());
                return Ok(format!("temper_map_each({ordered}, {visit})"));
            }
            _ => return Err(self.unsupported(id, method)),
        };
        self.helpers
            .borrow_mut()
            .insert(include_str!("map_collect.ex").trim_end());
        Ok(format!("temper_map_collect({ordered}, {transform})"))
    }

    pub(super) fn map_operand(&self, id: NodeId) -> bool {
        let ty = self.p.types.non_null(self.p.nodes.ty(id));
        self.core_type(ty, "core.type Map") || self.core_type(ty, "core.type Mapped")
    }

    // A tagged recovery already expects Map.fetch's success tuple.
    // Match only an immutable map local and a simple key. A computed
    // receiver or key can itself bubble and must stay inside the catch.
    pub(super) fn tagged_fetch(&self, body: NodeId, fallback: NodeId) -> Option<(NodeId, NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let AsNullable { value } = n.get(body) else {
            return None;
        };
        let New { ctor, args, .. } = n.get(value) else {
            return None;
        };
        let [lookup] = n.list(args) else { return None };
        let CallMethod {
            method,
            receiver,
            args,
            ..
        } = n.get(*lookup)
        else {
            return None;
        };
        let [key] = n.list(args) else { return None };
        let map = self.uncast(receiver);
        (matches!(n.get(fallback), Null {})
            && crate::sequence::success_member(self.p, ctor)
            && self.qname(method) == "core.type Mapped.get()"
            && !self.uses_state(*lookup)
            && self.core_type(n.ty(map), "core.type Map")
            && matches!(n.get(map), Local { .. })
            && matches!(
                n.get(*key),
                Local { .. } | StringLit { .. } | Int32Lit { .. } | Int64Lit { .. }
            ))
        .then_some((map, *key))
    }

    // Host maps can contain arbitrary terms. Only a direct getOr with the
    // original receiver, key and fallback can stand in for Map.get/3.
    pub(crate) fn direct_map_lookup(&self, params: Kids, body: NodeId) -> bool {
        let n = &self.p.nodes;
        let [stmt] = n.kids(body) else { return false };
        let Node::Return { value: Some(call) } = n.get(*stmt) else {
            return false;
        };
        let Node::CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(call)
        else {
            return false;
        };
        let [key, fallback] = n.list(args) else {
            return false;
        };
        self.qname(method) == "core.type Mapped.getOr()"
            && n.list(params).len() == 3
            && n.list(params).iter().zip([receiver, *key, *fallback]).all(|(&param, arg)| {
                matches!((n.get(param), n.get(arg)), (Node::Param { decl }, Node::Local { local }) if decl == local)
            })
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
        self.current.all_items().any(|id| {
            matches!(self.p.nodes.get(id), Node::Function {decl,params,body}
                if decl == callee && self.p.nodes.list(params).len() == 3
                    // Only inspect direct builder writes. A conditional
                    // helper may call itself or another conditional helper.
                    && self.p.nodes.kids(body).len() == 3
                    && self.map_update(params, body) == Some(MapUpdate::Put))
        })
    }
}
