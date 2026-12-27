use super::{Code, DeclId, Generator, Kids, Node, NodeId, indent};
use temper_tmpl::analysis::walk;

fn break_handler(depth: usize, call: &str) -> String {
    format!(
        "try do\n{}\ncatch\n  {{:temper_break, {depth}, result}} -> result\nend",
        indent(call)
    )
}

impl Generator<'_> {
    // A labelled jump carries the target's bindings as they stand at
    // the jump site, including writes made inside intervening loops.
    pub(super) fn jump(&self, label: DeclId, kind: &str) -> Code {
        let loops = self.loops.borrow();
        let Some((depth, frame)) = loops
            .iter()
            .enumerate()
            .rfind(|(_, frame)| frame.label == label)
        else {
            return Err("unknown loop label".into());
        };
        let state = &frame.state;
        Ok(format!("throw({{:temper_{kind}, {depth}, {state}}})"))
    }

    // Labelled loops can be wrapped in one or more lexical blocks.
    pub(super) fn single_loop(&self, mut id: NodeId) -> Option<NodeId> {
        while let Node::Block { .. } = self.p.nodes.get(id) {
            let [child] = self.p.nodes.kids(id) else {
                return None;
            };
            id = *child;
        }
        matches!(
            self.p.nodes.get(id),
            Node::While { .. } | Node::DoWhile { .. }
        )
        .then_some(id)
    }

    pub(super) fn loop_statement(
        &self,
        id: NodeId,
        rest: Option<&[NodeId]>,
        local_scope: Option<&[NodeId]>,
    ) -> Code {
        let (prefix, output, call) = self.loop_parts(id, rest, local_scope)?;
        Ok(format!("{prefix}{output} = {call}"))
    }

    pub(super) fn loop_parts(
        &self,
        id: NodeId,
        rest: Option<&[NodeId]>,
        local_scope: Option<&[NodeId]>,
    ) -> Result<(String, String, String), String> {
        let (label, cond, body, post) = match self.p.nodes.get(id) {
            Node::While { label, cond, body } => (label, cond, body, false),
            Node::DoWhile { label, cond, body } => (label, cond, body, true),
            _ => unreachable!(),
        };
        let (state, output, outputs) = self.state(id, rest, local_scope);
        if self.can_route(id, label) {
            let (prefix, value) = self.value_loop(id, &state, outputs, false)?;
            return Ok((prefix, output, value));
        }
        let mut breaks = false;
        let mut continues = false;
        walk(self.p, body, &mut |n| match self.p.nodes.get(n) {
            Node::Break { label: l } if l == label => breaks = true,
            Node::Continue { label: l } if l == label => continues = true,
            _ => {}
        });
        // branch() stops at an unconditional jump or return. Without a
        // continue targeting this loop, there is then no back edge.
        let once = !post
            && !continues
            && self.p.nodes.kids(body).iter().any(|&stmt| {
                matches!(
                    self.p.nodes.get(stmt),
                    Node::Return { .. } | Node::Break { .. } | Node::Continue { .. }
                )
            });
        let recursion = self.recursion(id, &outputs, once);
        let depth = self.loops.borrow().len();
        self.loops.borrow_mut().push(super::recursion::Frame {
            label,
            state: state.clone(),
            outputs: outputs.clone(),
        });
        let recur = recursion.call(&state);
        let step = self.branch(
            body,
            if continues {
                &state
            } else if post {
                ""
            } else {
                &recur
            },
            continues.then_some(outputs.as_slice()),
        );
        self.loops.borrow_mut().pop();
        let mut step = step?;
        // Catch continue around just the body. Recursion stays in tail
        // position and a do-while still evaluates its test on continue.
        if continues {
            step = format!(
                "{state} = try do\n{}\ncatch\n  {{:temper_continue, {depth}, next}} -> next\nend",
                indent(&step)
            );
        }
        let mut lines = vec![];
        let yes = if post {
            lines.push(step);
            recur
        } else if continues {
            format!("{step}\n{recur}")
        } else {
            step
        };
        if let Some(mut call) = recursion.guarded(self, &state, &yes, false)? {
            if breaks {
                call = break_handler(depth, &call);
            }
            return Ok((String::new(), output, call));
        }
        // Unlike an argument, the loop test has a dedicated statement
        // position. Updated locals reach both the body and the exit tuple.
        let test = match self.p.nodes.get(cond) {
            Node::BlockValue { stmts, value }
                if self.p.nodes.list(stmts).iter().all(|&id| {
                    matches!(
                        self.p.nodes.get(id),
                        Node::Let { .. }
                            | Node::Assign { .. }
                            | Node::SetField { .. }
                            | Node::If { .. }
                    )
                }) =>
            {
                for &stmt in self.p.nodes.list(stmts) {
                    let line = self.stmt(stmt, None)?;
                    if !line.is_empty() {
                        lines.push(line);
                    }
                }
                self.eval(value, &mut lines)?
            }
            _ => self.eval(cond, &mut lines)?,
        };
        if outputs.is_empty() && matches!(self.p.nodes.get(cond), Node::BoolLit { value: true }) {
            lines.push(yes);
        } else {
            lines.push(format!(
                "if {test} do\n{}\nelse\n  {state}\nend",
                indent(&yes)
            ));
        }
        let (prefix, mut call) = if once {
            let expr = if lines.len() == 1 {
                lines.pop().unwrap()
            } else {
                format!("(\n{}\n)", indent(&lines.join("\n")))
            };
            (String::new(), expr)
        } else {
            recursion.emit(self, &state, &lines.join("\n"))
        };
        if breaks {
            call = break_handler(depth, &call);
        }
        Ok((prefix, output, call))
    }
}

// Only the matcher below constructs this proof. A boundary that knows the
// two callbacks can substitute their bodies and pass only their environment.
pub(crate) struct CallbackFold(());

impl CallbackFold {
    pub(crate) fn emit(
        &self,
        visibility: &str,
        name: &str,
        env: &[&str],
        stop: &str,
        next: &str,
    ) -> String {
        let ignored = vec!["_"; env.len()].join(", ");
        let env = env.join(", ");
        format!(
            r#"{visibility} {name}(current, [], {ignored}), do: current

{visibility} {name}(current, [step | steps], {env}) do
  if {stop} do
    current
  else
    {name}({next}, steps, {env})
  end
end"#
        )
    }
}

struct Iteration<'a> {
    list: DeclId,
    element: DeclId,
    label: DeclId,
    work: &'a [NodeId],
}

struct Fold {
    initial: NodeId,
    acc: DeclId,
    list: DeclId,
    element: DeclId,
    test: NodeId,
    next: NodeId,
}

impl Generator<'_> {
    // Recover the frontend's indexed list traversal only if the index
    // and cached length cannot be observed or modified by the loop body.
    fn iteration(&self, block: NodeId) -> Option<Iteration<'_>> {
        use Node::*;
        if !matches!(self.p.nodes.get(block), Block { .. }) {
            return None;
        }
        let n = &self.p.nodes;
        let binding = |id| match n.get(id) {
            Let {
                local,
                init: Some(value),
            } => Some((local, value)),
            _ => None,
        };
        let read = |id| match n.get(id) {
            Local { local } => Some(local),
            _ => None,
        };
        let operation = |id, name: &str| {
            let Op { op, args, .. } = n.get(id) else {
                return None;
            };
            let [a, b] = n.list(args) else { return None };
            (op.info()?.name == name).then_some((*a, *b))
        };
        let [size, zero, loop_id] = n.kids(block) else {
            return None;
        };
        let (length, count) = binding(*size)?;
        let (index, first) = binding(*zero)?;
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(count)
        else {
            return None;
        };
        let list = read(receiver)?;
        if !self.core_type(n.ty(receiver), "core.type List")
            || self.qname(method) != "core.type List.get length()"
            || !n.list(args).is_empty()
            || !matches!(n.get(first), Int32Lit { value: 0 })
        {
            return None;
        }
        let While { label, cond, body } = n.get(*loop_id) else {
            return None;
        };
        let (i, end) = operation(cond, "Int32.lt")?;
        if read(i)? != index || read(end)? != length {
            return None;
        }
        let [item, bump, work @ ..] = n.kids(body) else {
            return None;
        };
        let (element, get) = binding(*item)?;
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(get)
        else {
            return None;
        };
        let [pos] = n.list(args) else { return None };
        let Assign { local, value } = n.get(*bump) else {
            return None;
        };
        let (old, one) = operation(value, "Int32.add")?;
        if read(receiver)? != list
            || self.qname(method) != "core.type List.get()"
            || read(*pos)? != index
            || local != index
            || read(old)? != index
            || !matches!(n.get(one), Int32Lit { value: 1 })
        {
            return None;
        }
        for &expr in work {
            let mut safe = true;
            walk(self.p, expr, &mut |id| match n.get(id) {
                Local { local } if local == index || local == length => safe = false,
                Assign { local, .. } if [index, length, list].contains(&local) => safe = false,
                BlockValue { .. } | FunctionLiteral { .. } => safe = false,
                _ => {}
            });
            if !safe {
                return None;
            }
        }
        Some(Iteration {
            list,
            element,
            label,
            work,
        })
    }

    pub(super) fn accumulator(&self, stmts: &[NodeId]) -> Option<(DeclId, NodeId, NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let [start, block, ret] = stmts else {
            return None;
        };
        let Let {
            local: acc,
            init: Some(initial),
        } = n.get(*start)
        else {
            return None;
        };
        let Return {
            value: Some(result),
        } = n.get(*ret)
        else {
            return None;
        };
        matches!(n.get(result), Local {local} if local == acc).then_some((acc, initial, *block))
    }

    fn fold_shape(&self, stmts: &[NodeId]) -> Option<Fold> {
        use Node::*;
        let n = &self.p.nodes;
        let (acc, initial, block) = self.accumulator(stmts)?;
        let Iteration {
            list,
            element,
            label,
            work,
        } = self.iteration(block)?;
        if list == acc {
            return None;
        }
        let [stop, update] = work else { return None };
        let If {
            cond: test,
            then,
            els: None,
        } = n.get(*stop)
        else {
            return None;
        };
        let [exit] = n.kids(then) else { return None };
        let Assign { local, value: next } = n.get(*update) else {
            return None;
        };
        if local != acc || !matches!(n.get(*exit), Break {label: target} if target == label) {
            return None;
        }
        Some(Fold {
            initial,
            acc,
            list,
            element,
            test,
            next,
        })
    }

    // A direct tail call is safe only if both callbacks receive the
    // latest value, and the step is the entire body of the while loop.
    pub(crate) fn callback_while(&self, params: Kids, body: NodeId) -> bool {
        use Node::*;
        let n = &self.p.nodes;
        let Some((acc, initial, loop_id)) = self.accumulator(n.kids(body)) else {
            return false;
        };
        let [start, test, step] = n.list(params) else {
            return false;
        };
        let While { cond, body, .. } = n.get(loop_id) else {
            return false;
        };
        let [update] = n.kids(body) else { return false };
        let Assign { local, value } = n.get(*update) else {
            return false;
        };
        let reads = |id, param| {
            matches!((n.get(id),n.get(param)),
            (Local {local},Param {decl}) if local == decl && !self.p.decls.get(decl).facts.contains(temper_tmpl::Facts::OPTIONAL))
        };
        let calls = |id, param| {
            matches!(n.get(id),CallValue {callee,args,may_bubble:false}
            if reads(callee,param) && matches!(n.list(args), [arg] if matches!(n.get(*arg),Local {local} if local == acc)))
        };
        local == acc && reads(initial, *start) && calls(cond, *test) && calls(value, *step)
    }

    // The empty clause must precede the predicate. Temper never calls
    // either callback after the last item. Require direct parameter calls
    // so no capture, argument evaluation or extra work can move.
    pub(crate) fn callback_fold(&self, params: Kids, body: NodeId) -> Option<CallbackFold> {
        use Node::*;
        let nodes = &self.p.nodes;
        let fold = self.fold_shape(nodes.kids(body))?;
        let [initial, list, stop, invoke] = nodes.list(params) else {
            return None;
        };
        let param = |id| match nodes.get(id) {
            Param { decl }
                if !self
                    .p
                    .decls
                    .get(decl)
                    .facts
                    .contains(temper_tmpl::Facts::OPTIONAL) =>
            {
                Some(decl)
            }
            _ => None,
        };
        let reads =
            |id, expected| matches!(nodes.get(id), Local {local} if Some(local) == expected);
        let calls = |id, f, expected: &[DeclId]| {
            let CallValue {
                callee,
                args,
                may_bubble: false,
            } = nodes.get(id)
            else {
                return false;
            };
            reads(callee, param(f))
                && nodes.list(args).len() == expected.len()
                && nodes
                    .list(args)
                    .iter()
                    .zip(expected)
                    .all(|(&arg, &decl)| reads(arg, Some(decl)))
        };
        (reads(fold.initial, param(*initial))
            && Some(fold.list) == param(*list)
            && calls(fold.test, *stop, &[fold.acc])
            && calls(fold.next, *invoke, &[fold.acc, fold.element]))
        .then_some(CallbackFold(()))
    }

    // A discarded filter still evaluates every callback. Only erase its
    // result when the predicate is a literal and the sole write updates
    // the private accumulator. Retained lists need a different lowering.
    fn filter_step(&self, stmt: NodeId, acc: DeclId) -> Option<(DeclId, DeclId, NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let ExprStatement { expr } = n.get(stmt) else {
            return None;
        };
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(expr)
        else {
            return None;
        };
        let Local { local: list } = n.get(receiver) else {
            return None;
        };
        if list == acc
            || self.qname(method) != "core.type Listed.filter()"
            || !self.core_type(n.ty(receiver), "core.type List")
        {
            return None;
        }
        let [callback] = n.list(args) else {
            return None;
        };
        let FunctionLiteral { decl, params, body } = n.get(*callback) else {
            return None;
        };
        let ([item], [update, ret]) = (n.list(params), n.kids(body)) else {
            return None;
        };
        let Param { decl: element } = n.get(*item) else {
            return None;
        };
        let Return {
            value: Some(predicate),
        } = n.get(*ret)
        else {
            return None;
        };
        (self.p.decls.captures(decl).contains(&acc) && matches!(n.get(predicate), BoolLit { .. }))
            .then_some((list, element, *update))
    }

    pub(super) fn list_fold(&self, stmts: &[NodeId]) -> Option<Code> {
        use Node::*;
        let n = &self.p.nodes;
        let (acc, initial, mut step) = self.accumulator(stmts)?;
        let mut layers = vec![];
        if let Some((list, element, update)) = self.filter_step(step, acc) {
            layers.push((list, element));
            step = update;
        } else {
            while let Some(Iteration {
                list,
                element,
                work,
                ..
            }) = self.iteration(step)
            {
                let [next] = work else { return None };
                if list == acc {
                    return None;
                }
                layers.push((list, element));
                step = *next;
            }
        }
        let Assign { local, value } = n.get(step) else {
            return None;
        };
        if layers.is_empty() || acc != local || !crate::cse::total(self.p, value) {
            return None;
        }
        Some((|| {
            let seed = self.lazy(initial)?;
            let mut body = self.lazy(value)?;
            let state = self.names.get(acc);
            for (depth, (list, item)) in layers.into_iter().enumerate().rev() {
                let initial = if depth == 0 { seed.as_str() } else { state };
                body = format!(
                    "{}Enum.reduce({}, {initial}, fn {}, {state} ->\n{}\nend)",
                    self.module_prefix("Enum"),
                    self.names.get(list),
                    self.names.get(item),
                    indent(&body)
                );
            }
            Ok(body)
        })())
    }

    // Enum.find evaluates its default eagerly. Only move a total fallback
    // before the loop, and require the exact element as the early return.
    pub(super) fn list_find(&self, stmts: &[NodeId]) -> Option<Code> {
        use Node::*;
        let n = &self.p.nodes;
        let [pass, ret] = stmts else { return None };
        let Iteration {
            list,
            element,
            work,
            ..
        } = self.iteration(*pass)?;
        let (mapped, test) = match work {
            [test] => (None, test),
            [bind, test] => (Some(*bind), test),
            _ => return None,
        };
        let If {
            cond,
            then,
            els: None,
        } = n.get(*test)
        else {
            return None;
        };
        let [exit] = n.kids(then) else { return None };
        let Return { value: Some(found) } = n.get(*exit) else {
            return None;
        };
        let Return {
            value: Some(fallback),
        } = n.get(*ret)
        else {
            return None;
        };
        // Map one element, test that exact result and stop at the first
        // match. A tagged halt preserves false and nil as valid results.
        if let Some(bind) = mapped {
            let Let {
                local: result,
                init: Some(map),
            } = n.get(bind)
            else {
                return None;
            };
            let unary = |call, input| {
                let CallValue {
                    callee,
                    args,
                    may_bubble: false,
                } = n.get(call)
                else {
                    return false;
                };
                matches!(n.get(callee), Local { .. })
                    && matches!(n.list(args), [arg] if matches!(n.get(*arg), Local { local } if local == input))
            };
            if !unary(map, element) || !unary(cond, result) {
                return None;
            }
            // find_value treats false and nil as misses. Tag a successful
            // transformation and evaluate the fallback only after a full miss.
            if unary(found, result)
                && let CallValue {
                    callee,
                    args,
                    may_bubble: false,
                } = n.get(fallback)
                && matches!(n.get(callee), Local { .. })
                && n.list(args).is_empty()
            {
                return Some((|| {
                    let item = self.names.get(element);
                    let value = self.names.get(result);
                    let mapped = self.lazy(map)?;
                    let accepted = self.lazy(cond)?;
                    let hit = self.lazy(found)?;
                    let miss = self.lazy(fallback)?;
                    Ok(format!(
                        "case {}Enum.find_value({}, fn {item} ->\n  {value} = {mapped}\n  if {accepted}, do: {{:ok, {hit}}}\nend) do\n  {{:ok, {value}}} -> {value}\n  nil -> {miss}\nend",
                        self.module_prefix("Enum"),
                        self.names.get(list)
                    ))
                })());
            }
            if !matches!(n.get(found), Local { local } if local == result)
                || !matches!(n.get(fallback), Local { .. })
            {
                return None;
            }
            return Some((|| {
                let initial = self.lazy(fallback)?;
                let item = self.names.get(element);
                let value = self.names.get(result);
                let mapped = self.lazy(map)?;
                let accepted = self.lazy(cond)?;
                Ok(format!(
                    "{}Enum.reduce_while({}, {initial}, fn {item}, _ ->\n  {value} = {mapped}\n  if {accepted}, do: {{:halt, {value}}}, else: {{:cont, {initial}}}\nend)",
                    self.module_prefix("Enum"),
                    self.names.get(list)
                ))
            })());
        }
        // A Boolean existence test must stop on the first match.
        // A direct predicate on locals runs once per visited element, in
        // order. Keep argument evaluation and bubbling out of this rewrite.
        let predicate = matches!(n.get(cond),
            CallValue { callee, args, may_bubble: false }
            if matches!(n.get(callee), Local { .. })
                && n.list(args).iter().all(|&arg| matches!(n.get(arg), Local { .. })));
        if matches!(n.get(found), BoolLit { value: true })
            && matches!(n.get(fallback), BoolLit { value: false })
            && (self.simple_condition(cond) || predicate)
        {
            let mut used = false;
            temper_tmpl::analysis::walk(self.p, cond, &mut |id| {
                used |= matches!(n.get(id), Local { local } if local == element);
            });
            let item = if used { self.names.get(element) } else { "_" };
            return Some(self.lazy(cond).map(|test| {
                format!(
                    "{}Enum.any?({}, fn {item} -> {test} end)",
                    self.module_prefix("Enum"),
                    self.names.get(list)
                )
            }));
        }
        let cheap_default = self.scalar_literal(fallback)
            || matches!(n.get(fallback), Local { .. })
            || matches!(n.get(fallback), Op {op, args, ..}
                if matches!(op.info()?.name, "Int32.neg" | "Int64.neg")
                && matches!(n.list(args), [arg] if self.scalar_literal(*arg)));
        if !matches!(n.get(found), Local {local} if local == element)
            || !cheap_default
            || !crate::cse::total(self.p, cond)
        {
            return None;
        }
        Some((|| {
            Ok(format!(
                "{}Enum.find({}, {}, fn {} -> {} end)",
                self.module_prefix("Enum"),
                self.names.get(list),
                self.lazy(fallback)?,
                self.names.get(element),
                self.lazy(cond)?
            ))
        })())
    }

    pub(super) fn stopping_fold(&self, stmts: &[NodeId]) -> Option<Code> {
        let Fold {
            initial,
            acc,
            list,
            element,
            test,
            next,
        } = self.fold_shape(stmts)?;
        Some((|| {
            let seed = self.lazy(initial)?;
            let stop = self.lazy(test)?;
            let step = self.lazy(next)?;
            let state = self.names.get(acc);
            Ok(format!(
                "{}Enum.reduce_while({}, {seed}, fn {}, {state} ->\n  if {stop}, do: {{:halt, {state}}}, else: {{:cont, {step}}}\nend)",
                self.module_prefix("Enum"),
                self.names.get(list),
                self.names.get(element)
            ))
        })())
    }
}
