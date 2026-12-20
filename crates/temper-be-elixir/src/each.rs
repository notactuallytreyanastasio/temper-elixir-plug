//! Prove a synchronous List traversal before converting a local capture
//! into the accumulator of Enum.reduce/3.
use super::{Code, DeclId, Facts, Generator, Kids, Node::*, NodeId, indent, walk};
use std::collections::{HashMap, HashSet};

pub(super) struct Reduction<'a> {
    call: NodeId,
    iterator: DeclId,
    input: NodeId,
    seed: NodeId,
    accumulator: DeclId,
    element: DeclId,
    reads_element: bool,
    reads_previous: bool,
    bindings: &'a [NodeId],
    next: NodeId,
    panic_on_failure: bool,
}

impl Generator<'_> {
    // Only the exact index loop from zero to length, with one direct
    // invocation and one unit increment, has Enum.each semantics.
    fn indexed_each(&self, params: Kids, body: NodeId) -> Option<()> {
        let n = &self.p.nodes;
        let [list, callback] = n.list(params) else {
            return None;
        };
        let param = |id| match n.get(id) {
            Param { decl } if !self.p.decls.get(decl).facts.contains(Facts::OPTIONAL) => Some(decl),
            _ => None,
        };
        let list = param(*list)?;
        let callback = param(*callback)?;
        let [block] = n.kids(body) else { return None };
        let Block { stmts } = n.get(*block) else {
            return None;
        };
        let [init, loop_id] = n.list(stmts) else {
            return None;
        };
        let Let {
            local: index,
            init: Some(zero),
        } = n.get(*init)
        else {
            return None;
        };
        let While { cond, body, .. } = n.get(*loop_id) else {
            return None;
        };
        let [invoke, advance] = n.kids(body) else {
            return None;
        };
        let ExprStatement { expr } = n.get(*invoke) else {
            return None;
        };
        let CallValue {
            callee,
            args,
            may_bubble: false,
        } = n.get(expr)
        else {
            return None;
        };
        let [item] = n.list(args) else { return None };
        let Assign { local, value } = n.get(*advance) else {
            return None;
        };
        let reads = |id, expected| matches!(n.get(id), Local { local } if local == expected);
        let index_op = |id, name| {
            let Op { op, args, .. } = n.get(id) else {
                return None;
            };
            let [left, right] = n.list(args) else {
                return None;
            };
            (op.info()?.name == name && reads(*left, index)).then_some(*right)
        };
        let one = index_op(value, "Int32.add")?;
        let length = index_op(cond, "Int32.lt")?;
        let method_on_list = |id, name| match n.get(id) {
            CallMethod {
                receiver,
                method,
                args,
                ..
            } if reads(receiver, list)
                && self.core_type(n.ty(receiver), "core.type List")
                && self.qname(method) == name =>
            {
                Some(n.list(args))
            }
            _ => None,
        };
        (local == index
            && reads(callee, callback)
            && matches!(n.get(zero), Int32Lit { value: 0 })
            && matches!(n.get(one), Int32Lit { value: 1 })
            && method_on_list(length, "core.type List.get length()")?.is_empty()
            && matches!(method_on_list(*item, "core.type List.get()")?, [i] if reads(*i, index)))
        .then_some(())
    }

    fn reduction(&self, body: NodeId, iterators: &HashSet<DeclId>) -> Option<Reduction<'_>> {
        let n = &self.p.nodes;
        let (accumulator, seed, step) = self.accumulator(n.kids(body))?;
        let ExprStatement { expr: call } = n.get(step) else {
            return None;
        };
        let CallFunction {
            callee: iterator,
            args,
            ..
        } = n.get(call)
        else {
            return None;
        };
        let &[input, callback] = n.list(args) else {
            return None;
        };
        if !iterators.contains(&iterator)
            || !self.scalar_literal(seed)
            || !matches!(n.get(input), Local { .. })
            || !self.core_type(n.ty(input), "core.type List")
        {
            return None;
        }
        let FunctionLiteral { decl, params, body } = n.get(callback) else {
            return None;
        };
        let [param] = n.list(params) else { return None };
        let Param { decl: element } = n.get(*param) else {
            return None;
        };
        if self.effects.needs(decl)
            || self.p.decls.get(decl).facts.contains(Facts::GENERATOR)
            || self.p.decls.captures(decl) != [accumulator]
        {
            return None;
        }
        let (work, panic_on_failure) = match n.kids(body) {
            [stmt] if matches!(n.get(*stmt), ExprStatement { .. }) => {
                let ExprStatement { expr } = n.get(*stmt) else {
                    return None;
                };
                let OrElse { body, fallback } = n.get(expr) else {
                    return None;
                };
                let BlockValue { stmts, value } = n.get(body) else {
                    return None;
                };
                if !matches!(n.get(value), VoidLit {}) || !matches!(n.get(fallback), Panic {}) {
                    return None;
                }
                (n.list(stmts), true)
            }
            stmts => (stmts, false),
        };
        let (&last, bindings) = work.split_last()?;
        let Assign { local, value: next } = n.get(last) else {
            return None;
        };
        if local != accumulator
            || !bindings
                .iter()
                .all(|&id| matches!(n.get(id), Let { init: Some(_), .. }))
        {
            return None;
        }
        // No writes before a fallible step, escaping callbacks or early exits.
        let mut safe = true;
        let mut reads_element = false;
        let mut reads_previous = false;
        walk(self.p, body, &mut |id| {
            safe &= match n.get(id) {
                Local { local } => {
                    reads_element |= local == element;
                    reads_previous |= local == accumulator;
                    true
                }
                Assign { .. } => id == last,
                Return { .. }
                | Break { .. }
                | Continue { .. }
                | FunctionLiteral { .. }
                | SetField { .. }
                | SetModuleLet { .. }
                | Yield { .. } => false,
                _ => !self.uses_state(id),
            };
        });
        safe.then_some(Reduction {
            call,
            iterator,
            input,
            seed,
            accumulator,
            element,
            reads_element,
            reads_previous,
            bindings,
            next,
            panic_on_failure,
        })
    }

    pub(super) fn reductions(
        &self,
        items: &[NodeId],
    ) -> (HashMap<DeclId, Reduction<'_>>, HashSet<DeclId>) {
        let n = &self.p.nodes;
        let functions = || {
            items.iter().filter_map(|&id| match n.get(id) {
                Function { decl, params, body }
                    if !self.effects.needs(decl)
                        && !self.p.decls.get(decl).facts.contains(Facts::GENERATOR) =>
                {
                    Some((decl, params, body))
                }
                _ => None,
            })
        };
        let iterators: HashSet<_> = functions()
            .filter_map(|(decl, params, body)| self.indexed_each(params, body).map(|()| decl))
            .collect();
        let mut reductions = HashMap::new();
        let mut elide = HashSet::new();
        if iterators.is_empty() {
            return (reductions, elide);
        }
        let mut sites = HashSet::new();
        for (decl, _, body) in functions() {
            if let Some(plan) = self.reduction(body, &iterators) {
                sites.insert(plan.call);
                if self.visibility(plan.iterator) == "defp" {
                    elide.insert(plan.iterator);
                }
                reductions.insert(decl, plan);
            }
        }
        if !elide.is_empty() {
            for root in self.p.modules[0].roots() {
                walk(self.p, root, &mut |id| match n.get(id) {
                    CallFunction { callee, .. } | FunctionRef { target: callee }
                        if !sites.contains(&id) =>
                    {
                        elide.remove(&callee);
                    }
                    _ => {}
                });
            }
        }
        (reductions, elide)
    }

    pub(super) fn emit_reduction(&self, plan: &Reduction<'_>) -> Code {
        let mut lines = vec![];
        let mut bindings = plan.bindings;
        let mut next = plan.next;
        if let Some((&last, rest)) = bindings.split_last()
            && let Let {
                local,
                init: Some(value),
            } = self.p.nodes.get(last)
            && matches!(self.p.nodes.get(next), Local { local: read } if local == read)
        {
            bindings = rest;
            next = value;
        }
        for &binding in bindings {
            lines.push(self.stmt(binding, None)?);
        }
        let next = self.eval(next, &mut lines)?;
        lines.push(next);
        let mut step = lines.join("\n");
        if plan.panic_on_failure {
            step = format!(
                "try do\n{}\ncatch\n  :temper_bubble -> raise(\"Temper panic\")\nend",
                indent(&step)
            );
        }
        Ok(format!(
            "{}Enum.reduce({}, {}, fn {}, {} ->\n{}\nend)",
            self.module_prefix("Enum"),
            self.lazy(plan.input)?,
            self.lazy(plan.seed)?,
            if plan.reads_element {
                self.names.get(plan.element)
            } else {
                "_"
            },
            if plan.reads_previous {
                self.names.get(plan.accumulator)
            } else {
                "_"
            },
            indent(&step)
        ))
    }
}
