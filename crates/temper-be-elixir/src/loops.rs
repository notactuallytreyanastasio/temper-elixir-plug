use super::{Code, DeclId, Generator, Kids, Node, NodeId, indent};
use temper_tmpl::analysis::walk;

impl Generator<'_> {
    // A labelled jump carries the target's bindings as they stand at
    // the jump site, including writes made inside intervening loops.
    pub(super) fn jump(&self, label: DeclId, kind: &str) -> Code {
        let loops = self.loops.borrow();
        let Some((depth, (_, state))) = loops.iter().enumerate().rfind(|(_, (l, _))| *l == label)
        else {
            return Err("unknown loop label".into());
        };
        Ok(format!("throw({{:temper_{kind}, {depth}, {state}}})"))
    }

    pub(super) fn loop_statement(&self, id: NodeId, rest: Option<&[NodeId]>) -> Code {
        let (label, cond, body, post) = match self.p.nodes.get(id) {
            Node::While { label, cond, body } => (label, cond, body, false),
            Node::DoWhile { label, cond, body } => (label, cond, body, true),
            _ => unreachable!(),
        };
        let (state, output) = self.state(id, rest);
        let mut breaks = false;
        let mut continues = false;
        walk(self.p, body, &mut |n| match self.p.nodes.get(n) {
            Node::Break { label: l } if l == label => breaks = true,
            Node::Continue { label: l } if l == label => continues = true,
            _ => {}
        });
        let depth = self.loops.borrow().len();
        self.loops.borrow_mut().push((label, state.clone()));
        let recur = format!("temper_recur.(temper_recur, {state})");
        let step = self.branch(
            body,
            if continues {
                &state
            } else if post {
                ""
            } else {
                &recur
            },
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
        let test = self.eval(cond, &mut lines)?;
        lines.push(format!(
            "if {test} do\n{}\nelse\n  {state}\nend",
            indent(&yes)
        ));
        let mut call = format!("temper_loop.(temper_loop, {state})");
        if breaks {
            call = format!(
                "try do\n  {call}\ncatch\n  {{:temper_break, {depth}, result}} -> result\nend"
            );
        }
        Ok(format!(
            "temper_loop = fn temper_recur, {state} ->\n{}\nend\n{output} = {call}",
            indent(&lines.join("\n"))
        ))
    }
}

// Only the matcher below constructs this proof. A boundary that knows the
// two callbacks can substitute their bodies and pass only their environment.
pub(crate) struct CallbackFold(());

impl CallbackFold {
    pub(crate) fn emit(
        self,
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

struct Fold {
    initial: NodeId,
    acc: DeclId,
    list: DeclId,
    element: DeclId,
    test: NodeId,
    next: NodeId,
}

impl Generator<'_> {
    // The frontend expands "for (let item of list)" to an indexed loop.
    // Recover a short-circuiting fold only when neither the index nor the
    // cached length is observable. Repeated :lists.nth would be quadratic.
    fn fold_shape(&self, stmts: &[NodeId]) -> Option<Fold> {
        use Node::*;
        let [start, block, ret] = stmts else {
            return None;
        };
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
        let (acc, initial) = binding(*start)?;
        let Return {
            value: Some(result),
        } = n.get(*ret)
        else {
            return None;
        };
        if read(result)? != acc || !matches!(n.get(*block), Block { .. }) {
            return None;
        }
        let [size, zero, loop_id] = n.kids(*block) else {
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
        if list == acc
            || !self.core_type(n.ty(receiver), "core.type List")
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
        let [item, bump, stop, update] = n.kids(body) else {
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
        for expr in [test, next] {
            let mut safe = true;
            walk(self.p, expr, &mut |id| match n.get(id) {
                Local { local } if local == index || local == length => safe = false,
                BlockValue { .. } | FunctionLiteral { .. } => safe = false,
                _ => {}
            });
            if !safe {
                return None;
            }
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
