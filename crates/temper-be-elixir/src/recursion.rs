//! Turn a loop closure into a module-private function. Its first argument
//! carries the changing bindings. Remaining arguments are loop invariants.
use super::{DeclId, Generator, Node, NodeId, indent};
use std::collections::HashSet;
use temper_tmpl::analysis::walk;

pub(crate) struct Frame {
    pub label: DeclId,
    pub state: String,
    pub outputs: Vec<DeclId>,
}

pub(super) enum Recursion {
    Private {
        name: String,
        extra: String,
        slot: usize,
    },
    Anonymous,
}

impl Recursion {
    pub(super) fn call(&self, state: &str) -> String {
        match self {
            Self::Private { name, extra, .. } => format!("{name}({state}{extra})"),
            Self::Anonymous => format!("temper_recur.(temper_recur, {state})"),
        }
    }

    pub(super) fn emit(&self, g: &Generator, state: &str, step: &str) -> (String, String) {
        if let Self::Private { slot, .. } = self {
            let call = self.call(state);
            g.loop_defs.borrow_mut()[*slot].1 = format!("defp {call} do\n{}\nend", indent(step));
            (String::new(), call)
        } else {
            (
                format!(
                    "temper_loop = fn temper_recur, {state} ->\n{}\nend\n",
                    indent(step)
                ),
                format!("temper_loop.(temper_loop, {state})"),
            )
        }
    }
}

impl Generator<'_> {
    fn invariants(&self, id: NodeId, outputs: &[DeclId]) -> Option<Vec<String>> {
        let mut bound: HashSet<_> = outputs.iter().copied().collect();
        let mut reads = vec![];
        let mut receiver = false;
        let frames = self.loops.borrow();
        walk(self.p, id, &mut |n| match self.p.nodes.get(n) {
            // A nested callback closes over its free reads, but its own
            // parameters and locals are not arguments of the loop.
            Node::Param { decl: local } | Node::Let { local, .. } => {
                bound.insert(local);
            }
            Node::Local { local } => reads.push(local),
            // A write to a captured variable needs its key as well as the heap.
            Node::Assign { local, .. } if self.effects.cells.contains(&local) => reads.push(local),
            Node::GetModuleLet { target } if self.main_local(target) => reads.push(target),
            Node::This {} => receiver = true,
            Node::Break { label } | Node::Continue { label } => {
                if let Some(frame) = frames.iter().rev().find(|f| f.label == label) {
                    reads.extend_from_slice(&frame.outputs);
                }
            }
            _ => {}
        });
        let mut args = vec![];
        if receiver {
            args.push(self.receiver.to_owned());
        }
        for decl in reads {
            if bound.insert(decl) {
                args.push(self.names.get(decl).to_owned());
            }
        }
        // The BEAM arity limit includes the changing state argument.
        if args.len() >= 255 || args.iter().any(|s| s.is_empty() || s == "_") {
            return None;
        }
        Some(args)
    }

    pub(super) fn recursion(&self, id: NodeId, outputs: &[DeclId], once: bool) -> Recursion {
        if once || self.loop_owner.is_empty() {
            return Recursion::Anonymous;
        }
        let Some(args) = self.invariants(id, outputs) else {
            return Recursion::Anonymous;
        };
        let mut defs = self.loop_defs.borrow_mut();
        let owner = self.loop_owner.trim_end_matches(['?', '!']);
        let base = if owner.ends_with("_loop") {
            format!("{owner}_step")
        } else {
            format!("{owner}_loop")
        };
        let mut name = base.clone();
        let mut i = 1;
        while self.names.has_name(&name) || defs.iter().any(|(n, _)| n == &name) {
            i += 1;
            name = format!("{base}_{i}");
        }
        if name.len() > 255 {
            return Recursion::Anonymous;
        }
        // Reserve before emitting the body so nested loops cannot take
        // their parent's name. This also keeps definitions in source order.
        let slot = defs.len();
        defs.push((name.clone(), String::new()));
        let extra = if args.is_empty() {
            String::new()
        } else {
            format!(", {}", args.join(", "))
        };
        Recursion::Private { name, extra, slot }
    }
}
