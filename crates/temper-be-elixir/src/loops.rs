use super::{Code, DeclId, Generator, Node, NodeId, indent};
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
