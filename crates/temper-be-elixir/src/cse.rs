//! Local value numbering for the Elixir emitter. Record reuse in source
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

#[derive(Hash, Eq, PartialEq)]
struct Key {
    kind: Kind,
    ty: TypeId,
    slots: (u32, u32),
    inputs: Vec<NodeId>,
}

#[derive(Default)]
struct Pass {
    plan: Plan,
    available: HashMap<Key, NodeId>,
    // A write through any alias changes the version of this field for
    // every receiver. Distinct fields can still be reused.
    written: HashMap<DeclId, NodeId>,
}

impl Pass {
    fn visit(&mut self, p: &Program, effects: &Effects, id: NodeId) -> NodeId {
        use Node::*;
        let nodes = &p.nodes;
        let node = nodes.get(id);
        match node {
            If { .. } | While { .. } => {
                for &child in nodes.kids(id) {
                    self.available.clear();
                    self.visit(p, effects, child);
                }
                self.available.clear();
                return id;
            }
            // Expression arms have separate bindings and failure paths.
            IfValue { .. }
            | OrElse { .. }
            | And { .. }
            | Or { .. }
            | Coalesce { .. }
            | BlockValue { .. }
            | FunctionLiteral { .. } => {
                self.available.clear();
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
            Local { .. }
            | This {}
            | GetModuleLet { .. }
            | BoolLit { .. }
            | StringLit { .. }
            | Int32Lit { .. }
            | Int64Lit { .. }
            | Float64Lit { .. }
            | Null {} => false,
            GetField { field, .. } => {
                inputs.extend(self.written.get(&field));
                true
            }
            SetField { field, .. } => {
                self.written.insert(field, id);
                return id;
            }
            Assign { .. } => {
                self.available.clear();
                return id;
            }
            CallMethod { .. } | CallFunction { .. } | New { .. } => {
                let Some(access) = called(node).and_then(|d| effects.access(d)) else {
                    self.available.clear();
                    return id;
                };
                for &field in &access.writes {
                    self.written.insert(field, id);
                }
                if access.opaque || !access.writes.is_empty() || matches!(node, New { .. }) {
                    return id;
                }
                inputs.extend(access.reads.iter().filter_map(|d| self.written.get(d)));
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
        let first = *self.available.entry(key).or_insert(id);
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
