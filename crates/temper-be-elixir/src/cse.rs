//! Value numbering for the Elixir emitter. Record reuse in source
//! order, never move a call to an earlier point or out of a lazy arm.
use crate::state::{Effects, called};
use std::collections::{HashMap, HashSet};
use temper_tmpl::{DeclId, Kind, Node, NodeId, Program, TypeId, analysis::walk};

#[derive(Default)]
pub struct Plan {
    first: HashMap<NodeId, NodeId>,
    shared: HashSet<NodeId>,
    bindings: HashMap<NodeId, String>,
}

impl Plan {
    pub fn analyze(p: &Program, effects: &Effects, root: NodeId) -> Self {
        let mut pass = Pass::default();
        pass.visit(p, effects, root);
        pass.plan
    }

    pub fn lookup(&self, id: NodeId) -> Option<String> {
        self.bindings.get(self.first.get(&id)?).cloned()
    }

    pub fn shared(&self, id: NodeId) -> bool {
        self.shared.contains(&id)
    }

    // Only emitted bindings dominate subsequent uses. For example, the
    // struct update optimization may have skipped a source field entirely.
    pub fn bind(&mut self, id: NodeId, name: &str) {
        if self.shared(id) && name != "_" {
            self.bindings.insert(id, name.to_owned());
        }
    }
}

#[derive(Clone, Hash, Eq, PartialEq)]
struct Key {
    kind: Kind,
    ty: TypeId,
    slots: (u32, u32),
    inputs: Vec<NodeId>,
}

#[derive(Default)]
struct Pass {
    plan: Plan,
    flow: Flow,
    // A mutable local can itself hold the cached result of a read.
    bound: HashMap<DeclId, NodeId>,
}

#[derive(Clone, Default)]
struct Flow {
    returned: bool,
    available: HashMap<Key, NodeId>,
    // A write through any alias changes the version of this field for
    // every receiver. Distinct fields can still be reused.
    written: HashMap<DeclId, NodeId>,
}

impl Pass {
    // Both arms see the condition's effects. Only bindings from before
    // the fork can be named outside Elixir's if. Merge field and local
    // versions from paths that actually continue past the join.
    fn fork(
        &mut self,
        p: &Program,
        effects: &Effects,
        id: NodeId,
        yes: NodeId,
        no: Option<NodeId>,
    ) {
        let mut entry = self.flow.clone();
        self.visit(p, effects, yes);
        let left = std::mem::replace(&mut self.flow, entry.clone());
        if let Some(other) = no {
            self.visit(p, effects, other);
        }
        let mut exits = 0;
        for arm in [&left, &self.flow] {
            if arm.returned {
                continue;
            }
            exits += 1;
            entry
                .available
                .retain(|key, first| arm.available.get(key) == Some(first));
            for (&decl, &version) in &arm.written {
                if entry.written.get(&decl) != Some(&version) {
                    entry.written.insert(decl, id);
                }
            }
        }
        entry.returned = exits == 0;
        self.flow = entry;
    }

    fn visit(&mut self, p: &Program, effects: &Effects, id: NodeId) -> NodeId {
        use Node::*;
        let nodes = &p.nodes;
        let node = nodes.get(id);
        // A callback can mutate fields through aliases unknown to the caller.
        if effects.handler_calls.contains(&id) {
            self.flow.available.clear();
            return id;
        }
        match node {
            If { cond, then, els } => {
                self.visit(p, effects, cond);
                self.fork(p, effects, id, then, els);
                return id;
            }
            IfValue { cond, then, els } => {
                self.visit(p, effects, cond);
                self.fork(p, effects, id, then, Some(els));
                return id;
            }
            And { left, right } | Or { left, right } | Coalesce { left, right } => {
                self.visit(p, effects, left);
                self.fork(p, effects, id, right, None);
                return id;
            }
            While { .. } | DoWhile { .. } => {
                for &child in nodes.kids(id) {
                    self.flow.available.clear();
                    self.visit(p, effects, child);
                }
                // The body may execute zero times.
                self.flow = Flow::default();
                return id;
            }
            OrElse { .. } | BlockValue { .. } | FunctionLiteral { .. } => {
                self.flow.available.clear();
                return id;
            }
            _ => {}
        }
        let mut inputs: Vec<_> = nodes
            .kids(id)
            .iter()
            .map(|&n| self.visit(p, effects, n))
            .collect();
        let bind = match node {
            Return { .. } => {
                self.flow.returned = true;
                return id;
            }
            Let {
                local,
                init: Some(value),
            } => {
                self.bound.insert(local, value);
                return id;
            }
            Local { local } if effects.cells.contains(&local) => return id,
            Local { local } => {
                inputs.extend(self.flow.written.get(&local));
                false
            }
            GetModuleLet { target } if effects.slots.contains(&target) => return id,
            SetModuleLet { target, .. } => {
                self.flow.written.insert(target, id);
                return id;
            }
            This {}
            | GetModuleLet { .. }
            | BoolLit { .. }
            | StringLit { .. }
            | Int32Lit { .. }
            | Int64Lit { .. }
            | Float64Lit { .. }
            | Null {} => false,
            GetField { field, .. } => {
                inputs.extend(self.flow.written.get(&field));
                true
            }
            SetField { field, .. } => {
                self.flow.written.insert(field, id);
                return id;
            }
            Assign { local, value } => {
                self.flow.written.insert(local, id);
                let old = self.bound.get(&local);
                self.flow
                    .available
                    .retain(|_, first| Some(&*first) != old && *first != value);
                return id;
            }
            CallMethod { .. } | CallFunction { .. } | New { .. } => {
                let Some(access) = called(node).and_then(|d| effects.access(d)) else {
                    self.flow.available.clear();
                    return id;
                };
                for &field in &access.writes {
                    self.flow.written.insert(field, id);
                }
                if access.opaque || !access.writes.is_empty() || matches!(node, New { .. }) {
                    return id;
                }
                inputs.extend(access.reads.iter().filter_map(|d| self.flow.written.get(d)));
                true
            }
            Op { op, .. } if op.info().is_some_and(|i| !i.bubbles) => true,
            IsNull { .. } | Is { .. } | Identical { .. } | EqNullable { .. } => true,
            _ => return id,
        };
        let key = Key {
            kind: nodes.kind(id),
            ty: nodes.ty(id),
            slots: nodes.slots(id),
            inputs,
        };
        let first = *self.flow.available.entry(key).or_insert(id);
        if bind && first != id {
            self.plan.first.insert(id, first);
            self.plan.shared.insert(first);
        }
        first
    }
}

// Pure functions normally emit nested Elixir expressions. Only introduce
// an earlier binding for total operations on simple operands, never a call.
pub fn total(p: &Program, id: NodeId) -> bool {
    let mut total = true;
    walk(p, id, &mut |n| {
        total &= match p.nodes.get(n) {
            Node::Op { op, .. } => op.info().is_some_and(|i| !i.bubbles),
            Node::Local { .. }
            | Node::This {}
            | Node::GetField { .. }
            | Node::BoolLit { .. }
            | Node::Int32Lit { .. }
            | Node::Int64Lit { .. }
            | Node::StringLit { .. }
            | Node::Float64Lit { .. }
            | Node::Null {} => true,
            _ => false,
        }
    });
    total
}
