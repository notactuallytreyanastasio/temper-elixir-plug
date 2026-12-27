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

// Work that must run after the guard succeeds, inside the helper.
enum Residual {
    Right(NodeId),
    Assign(DeclId, NodeId),
    Block(DeclId, NodeId),
}

pub(super) struct Guard {
    residual: Option<Residual>,
    pattern: String,
    test: String,
    // The first call evaluates an invariant bound outside the guard.
    bound: Option<(String, String)>,
}

pub(super) enum Recursion {
    Private {
        name: String,
        args: Vec<String>,
        guard: Option<Guard>,
        slot: usize,
    },
    Anonymous,
}

fn invocation<'a>(name: &str, state: &'a str, args: impl Iterator<Item = &'a str>) -> String {
    let params = std::iter::once(state)
        .chain(args)
        .collect::<Vec<_>>()
        .join(", ");
    format!("{name}({params})")
}

impl Recursion {
    pub(super) fn guarded(
        &self,
        g: &Generator,
        state: &str,
        body: &str,
        tagged: bool,
    ) -> Result<Option<String>, String> {
        let Self::Private {
            name,
            args,
            guard: Some(guard),
            slot,
        } = self
        else {
            return Ok(None);
        };
        let mut lines = Vec::new();
        if let Some(residual) = &guard.residual {
            let test = match *residual {
                Residual::Right(expr) => g.eval(expr, &mut lines)?,
                Residual::Assign(local, value) => {
                    let rhs = g.eval(value, &mut lines)?;
                    let flag = g.names.get(local);
                    lines.push(format!("{flag} = {rhs}"));
                    flag.to_owned()
                }
                Residual::Block(local, block) => {
                    lines.push(g.branch(block, "", None)?);
                    g.names.get(local).to_owned()
                }
            };
            let exit = if tagged {
                format!("{{:ok, {state}}}")
            } else {
                state.into()
            };
            lines.push(format!(
                "if {test} do\n{}\nelse\n  {exit}\nend",
                indent(body)
            ));
        } else {
            lines.push(body.into());
        }
        let head = self.call(&guard.pattern);
        let entry = invocation(
            name,
            state,
            args.iter()
                .map(String::as_str)
                .chain(guard.bound.iter().map(|(_, expr)| expr.as_str())),
        );
        // The terminal clause forwards the entire tuple without rebuilding it.
        let result = if state.starts_with('{') {
            "bindings"
        } else {
            state
        };
        let base = invocation(
            name,
            result,
            std::iter::repeat_n("_", args.len() + usize::from(guard.bound.is_some())),
        );
        let done = if tagged {
            format!("{{:ok, {result}}}")
        } else {
            result.to_owned()
        };
        g.loop_defs.borrow_mut()[*slot].1 = format!(
            "defp {head} when {} do
{}
end

defp {base}, do: {done}",
            guard.test,
            indent(&lines.join("\n"))
        );
        Ok(Some(entry))
    }

    pub(super) fn call(&self, state: &str) -> String {
        match self {
            Self::Private {
                name, args, guard, ..
            } => {
                let bound = guard
                    .as_ref()
                    .and_then(|g| g.bound.as_ref())
                    .map(|(param, _)| param.as_str());
                invocation(name, state, args.iter().map(String::as_str).chain(bound))
            }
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
    // Do not put arbitrary expressions in guards. A failed guard falls
    // through to the exit clause, losing exceptions and pending writes.
    fn guard_local(&self, id: NodeId) -> Option<DeclId> {
        let Node::Local { local } = self.p.nodes.get(id) else {
            return None;
        };
        (!self.effects.cells.contains(&local) && !self.ordered_maps.locals.contains(&local))
            .then_some(local)
    }

    fn guard_operand(&self, id: NodeId) -> Option<String> {
        match self.p.nodes.get(id) {
            Node::Int32Lit { value } => Some(value.to_string()),
            Node::Int64Lit { value } => Some(value.to_string()),
            _ => Some(self.names.get(self.guard_local(id)?).into()),
        }
    }

    fn guard_condition(&self, id: NodeId) -> Option<String> {
        use Node::*;
        let nodes = &self.p.nodes;
        match nodes.get(id) {
            Local { .. } if nodes.ty(id) == temper_tmpl::TypeId::BOOLEAN => self.guard_operand(id),
            Coalesce { left, right }
                if matches!(nodes.get(right), BoolLit { value: false })
                    && nodes.ty(id) == temper_tmpl::TypeId::BOOLEAN =>
            {
                Some(format!(
                    "{} === true",
                    self.names.get(self.guard_local(left)?)
                ))
            }
            And { left, right } | Or { left, right } => {
                let op = if matches!(nodes.get(id), And { .. }) {
                    "and"
                } else {
                    "or"
                };
                Some(format!(
                    "({}) {op} ({})",
                    self.guard_condition(left)?,
                    self.guard_condition(right)?
                ))
            }
            Op { op, args, .. } => {
                let name = op.info()?.name;
                if let ("Boolean.not", [test]) = (name, nodes.list(args)) {
                    return Some(format!("not ({})", self.guard_condition(*test)?));
                }
                let (ty, op) = name.split_once('.')?;
                if !matches!(ty, "Int32" | "Int64") {
                    return None;
                }
                let [a, b] = nodes.list(args) else {
                    return None;
                };
                let symbol = match op {
                    "lt" => "<",
                    "le" => "<=",
                    "gt" => ">",
                    "ge" => ">=",
                    "eq" => "===",
                    _ => return None,
                };
                Some(format!(
                    "{} {symbol} {}",
                    self.guard_operand(*a)?,
                    self.guard_operand(*b)?
                ))
            }
            _ => None,
        }
    }

    // A guarded clause has no implicit exit path. A straight-line write
    // before any read can discard its old slot in this clause only.
    fn loop_pattern(&self, cond: NodeId, body: NodeId, outputs: &[DeclId]) -> String {
        let mut read = HashSet::new();
        let mut dead = HashSet::new();
        for stmt in std::iter::once(cond).chain(self.p.nodes.kids(body).iter().copied()) {
            let mut control = false;
            walk(self.p, stmt, &mut |n| match self.p.nodes.get(n) {
                Node::Local { local } => {
                    read.insert(local);
                }
                Node::Assign { .. } if n != stmt => control = true,
                Node::Break { .. } | Node::Continue { .. } | Node::Return { .. } => control = true,
                _ => {}
            });
            if control {
                break;
            }
            if let Node::Assign { local, .. } = self.p.nodes.get(stmt)
                && !read.contains(&local)
                && !self.ordered_maps.locals.contains(&local)
            {
                dead.insert(local);
            }
        }
        self.binding_result(
            outputs
                .iter()
                .map(|&d| {
                    if dead.contains(&d) {
                        "_"
                    } else {
                        self.names.get(d)
                    }
                })
                .collect(),
        )
    }

    // Match the failure gate emitted by sequence::protected_loop. On
    // nil the old test writes nil (or does nothing), then exits. Only
    // the non-nil arm may perform the next test and commit its writes.
    fn recovery_gate(&self, cond: NodeId, outputs: &[DeclId]) -> Option<(String, Residual)> {
        use Node::*;
        let nodes = &self.p.nodes;
        let BlockValue { stmts, value } = nodes.get(cond) else {
            return None;
        };
        let Coalesce { left, right } = nodes.get(value) else {
            return None;
        };
        let flag = self.guard_local(left)?;
        if !outputs.contains(&flag)
            || !matches!(nodes.get(right), BoolLit { value: false })
            || nodes.ty(value) != temper_tmpl::TypeId::BOOLEAN
        {
            return None;
        }
        let [update] = nodes.list(stmts) else {
            return None;
        };
        let (check, residual) = match nodes.get(*update) {
            Assign { local, value } if local == flag => {
                let IfValue { cond, then, els } = nodes.get(value) else {
                    return None;
                };
                if !matches!(nodes.get(then), Null {}) {
                    return None;
                }
                (cond, Residual::Assign(flag, els))
            }
            If {
                cond,
                then,
                els: Some(arm),
            } if nodes.kids(then).is_empty() => (cond, Residual::Block(flag, arm)),
            _ => return None,
        };
        let IsNull { value } = nodes.get(check) else {
            return None;
        };
        if self.guard_local(value)? != flag {
            return None;
        }
        Some((format!("not is_nil({})", self.names.get(flag)), residual))
    }

    fn loop_guard(&self, id: NodeId, outputs: &[DeclId], arity: usize) -> Option<Guard> {
        use Node::*;
        let nodes = &self.p.nodes;
        let While { cond, body, .. } = nodes.get(id) else {
            return None;
        };
        if let Some(test) = self.guard_condition(cond) {
            return Some(Guard {
                test,
                pattern: self.loop_pattern(cond, body, outputs),
                bound: None,
                residual: None,
            });
        }
        // A predicate jump needs the enclosing flow emitter. Never lower
        // it as an ordinary residual expression.
        let mut jumps = false;
        walk(self.p, cond, &mut |n| {
            jumps |= matches!(nodes.get(n), Break { .. } | Continue { .. } | Return { .. })
        });
        if jumps {
            return None;
        }
        let pattern = self.binding_result(outputs.iter().map(|&d| self.names.get(d)).collect());
        if let Some((test, work)) = self.recovery_gate(cond, outputs) {
            return Some(Guard {
                test,
                pattern,
                bound: None,
                residual: Some(work),
            });
        }
        // Only the left side of && is always evaluated. Keep callbacks,
        // indexing and other short-circuited operations in the clause body.
        let (prefix, residual) = match nodes.get(cond) {
            And { left, right } => (left, Some(Residual::Right(right))),
            _ => (cond, None),
        };
        let pattern = if residual.is_some() {
            pattern
        } else {
            self.loop_pattern(cond, body, outputs)
        };
        if let Some(test) = self.guard_condition(prefix) {
            return Some(Guard {
                test,
                pattern,
                bound: None,
                residual,
            });
        }
        // Evaluate an invariant size at entry (outside the guard) so a
        // bad host argument still raises. Reassigned inputs stay dynamic.
        if arity >= 254 {
            return None;
        }
        let (index, receiver, param, operation) = match nodes.get(prefix) {
            CallMethod {
                receiver,
                method,
                args,
                ..
            } if self.qname(method) == "core.type String.hasIndex()" => {
                let [index] = nodes.list(args) else {
                    return None;
                };
                (*index, receiver, "byte_count", "byte_size")
            }
            Op { op, args, .. } if op.info()?.name == "Int32.lt" => {
                let [index, end] = nodes.list(args) else {
                    return None;
                };
                let CallMethod {
                    receiver,
                    method,
                    args,
                    ..
                } = nodes.get(*end)
                else {
                    return None;
                };
                if !nodes.list(args).is_empty()
                    || !matches!(
                        self.qname(method).as_str(),
                        "core.type List.get length()" | "core.type Listed.get length()"
                    )
                    || !self.core_type(nodes.ty(receiver), "core.type List")
                {
                    return None;
                }
                (*index, receiver, "item_count", "length")
            }
            _ => return None,
        };
        let local = self.guard_local(receiver)?;
        if outputs.contains(&local) {
            return None;
        }
        let cursor = self.guard_operand(index)?;
        let size = self.fresh_local(param);
        Some(Guard {
            test: format!("{cursor} < {size}"),
            pattern,
            residual,
            bound: Some((size, format!("{operation}({})", self.names.get(local)))),
        })
    }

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
        let guard = self.loop_guard(id, outputs, args.len());
        Recursion::Private {
            name,
            args,
            guard,
            slot,
        }
    }
}
