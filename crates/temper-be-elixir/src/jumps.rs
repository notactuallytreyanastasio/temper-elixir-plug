//! Lower jumps in statement position without unwinding the BEAM stack.
use super::{Code, DeclId, Generator, Node, NodeId, indent};
use temper_tmpl::analysis::walk;

#[derive(Clone, Copy)]
struct Target<'a> {
    recursion: &'a super::recursion::Recursion,
    depth: usize,
    // A loop with non-local exits distinguishes normal completion from a jump.
    tagged: bool,
}

impl Target<'_> {
    fn finish(self, state: &str) -> String {
        if self.tagged {
            format!("{{:ok, {state}}}")
        } else {
            state.into()
        }
    }
}

fn route(target: Option<Target<'_>>, depth: usize, kind: &str, state: &str) -> String {
    if let Some(t) = target
        && t.depth == depth
    {
        if kind == "break" {
            return t.finish(state);
        }
        return t.recursion.call(state);
    }
    format!("{{:{kind}, {depth}, {state}}}")
}

fn conditional(test: &str, yes: &str, no: &str) -> String {
    format!("if {test} do\n{}\nelse\n{}\nend", indent(yes), indent(no))
}

impl Generator<'_> {
    pub(super) fn can_route(&self, id: NodeId, label: DeclId) -> bool {
        self.jumps_to(id, label) && self.crossing(id).is_empty() && self.structured(id)
    }

    fn has_jump(&self, id: NodeId) -> bool {
        let mut found = false;
        walk(self.p, id, &mut |n| {
            found |= matches!(
                self.p.nodes.get(n),
                Node::Break { .. } | Node::Continue { .. }
            )
        });
        found
    }

    // Expression emitters cannot propagate control results. Require every
    // jump to be in a sequence we handle, including predicate preludes.
    fn structured(&self, id: NodeId) -> bool {
        let nodes = &self.p.nodes;
        match nodes.get(id) {
            Node::Break { .. } | Node::Continue { .. } => true,
            Node::Block { .. } => nodes.kids(id).iter().all(|&n| self.structured(n)),
            Node::If { cond, then, els } => {
                !self.has_jump(cond)
                    && self.structured(then)
                    && els.is_none_or(|n| self.structured(n))
            }
            Node::While { cond, body, label } | Node::DoWhile { cond, body, label } => {
                if !self.structured(body) {
                    return false;
                }
                if !self.has_jump(cond) {
                    return true;
                }
                let Node::BlockValue { stmts, value } = nodes.get(cond) else {
                    return false;
                };
                !self.has_jump(value)
                    && !self.jumps_to(cond, label)
                    && nodes.list(stmts).iter().all(|&n| self.structured(n))
            }
            _ => !self.has_jump(id),
        }
    }

    fn jumps_to(&self, id: NodeId, label: DeclId) -> bool {
        let mut found = false;
        walk(self.p, id, &mut |n| {
            found |= matches!(self.p.nodes.get(n),
            Node::Break { label: l } | Node::Continue { label: l } if l == label)
        });
        found
    }

    // Only exits that cross this boundary need dispatch. Inner labels
    // are consumed by their own loops, even if the source names coincide.
    fn crossing(&self, id: NodeId) -> Vec<(usize, &'static str)> {
        let loops = self.loops.borrow();
        let mut exits = vec![];
        walk(self.p, id, &mut |n| {
            let (label, kind) = match self.p.nodes.get(n) {
                Node::Break { label } => (label, "break"),
                Node::Continue { label } => (label, "continue"),
                _ => return,
            };
            if let Some(depth) = loops.iter().rposition(|frame| frame.label == label)
                && !exits.contains(&(depth, kind))
            {
                exits.push((depth, kind));
            }
        });
        exits
    }

    fn dispatch(
        &self,
        expr: &str,
        normal: &str,
        rest: &str,
        exits: &[(usize, &str)],
        target: Option<Target<'_>>,
    ) -> String {
        let mut arms = vec![format!("{normal} ->\n{}", indent(rest))];
        let mut forward = false;
        for &(depth, kind) in exits {
            if target.is_some_and(|t| t.depth == depth) {
                let action = route(target, depth, kind, "temper_result");
                arms.push(format!("{{:{kind}, {depth}, temper_result}} -> {action}"));
            } else {
                forward = true;
            }
        }
        if forward {
            arms.push("temper_result -> temper_result".into());
        }
        let subject = if expr.contains('\n') && !expr.starts_with("(\n") {
            format!("(\n{}\n)", indent(expr))
        } else {
            expr.into()
        };
        format!("case {subject} do\n{}\nend", indent(&arms.join("\n")))
    }

    // Do not emit a fallthrough clause or recursive parameter when
    // every branch leaves the iteration.
    fn terminal(&self, id: NodeId) -> bool {
        match self.p.nodes.get(id) {
            Node::Block { .. } => self.p.nodes.kids(id).iter().any(|&n| self.terminal(n)),
            Node::If {
                then,
                els: Some(other),
                ..
            } if self.has_jump(id) => self.terminal(then) && self.terminal(other),
            _ => crate::sequence::exits(self.p, id),
        }
    }

    // The suffix is emitted once. A terminal guard can use the suffix as
    // its other arm. A joining branch returns bindings to a single case.
    fn flow(&self, stmts: &[NodeId], normal: &str, target: Option<Target<'_>>) -> Code {
        self.flow_from(stmts, 0, stmts.len(), normal, target)
    }

    // Predicate locals can be read by the final boolean expression, which
    // is emitted separately from the sequence of predicate statements.
    fn flow_from(
        &self,
        stmts: &[NodeId],
        start: usize,
        end: usize,
        normal: &str,
        target: Option<Target<'_>>,
    ) -> Code {
        let mut lines = vec![];
        let nodes = &self.p.nodes;
        // Keep earlier declarations in scope across labelled blocks and
        // case arms. Only emit the current range, retaining trailing reads.
        for i in start..end {
            let id = stmts[i];
            let live = &stmts[i + 1..];
            let exits = self.crossing(id);
            if exits.is_empty() {
                let line = self.scoped_stmt(stmts, i, None)?;
                if !line.is_empty() {
                    lines.push(line);
                }
                if crate::sequence::exits(self.p, id) {
                    return Ok(lines.join("\n"));
                }
                continue;
            }
            let expr = match nodes.get(id) {
                Node::Break { .. } | Node::Continue { .. } => {
                    let (depth, kind) = exits[0];
                    route(target, depth, kind, &self.loops.borrow()[depth].state)
                }
                Node::If { cond, then, els } => {
                    let test = self.eval(cond, &mut lines)?;
                    let yes = self.in_arm(cond, true);
                    let no = self.in_arm(cond, false);
                    if i + 1 == end || self.terminal(id) || (els.is_none() && self.terminal(then)) {
                        let a = yes.flow(nodes.kids(then), normal, target)?;
                        let b = match els {
                            Some(arm) => no.flow(nodes.kids(arm), normal, target)?,
                            None => self.flow_from(stmts, i + 1, end, normal, target)?,
                        };
                        conditional(&test, &a, &b)
                    } else {
                        let (state, output, _) = self.state(id, Some(live), Some(&stmts[..i]));
                        let ok = format!("{{:ok, {state}}}");
                        let a = yes.flow(nodes.kids(then), &ok, None)?;
                        let b = match els {
                            Some(arm) => no.flow(nodes.kids(arm), &ok, None)?,
                            None => ok,
                        };
                        let tail = self.flow_from(stmts, i + 1, end, normal, target)?;
                        self.dispatch(
                            &conditional(&test, &a, &b),
                            &format!("{{:ok, {output}}}"),
                            &tail,
                            &exits,
                            target,
                        )
                    }
                }
                Node::While { .. } | Node::DoWhile { .. } => {
                    let (state, output, outputs) = self.state(id, Some(live), Some(&stmts[..i]));
                    let (prefix, inner) = self.value_loop(id, &state, outputs, true)?;
                    if !prefix.is_empty() {
                        lines.push(prefix.trim_end().to_owned());
                    }
                    let tail = self.flow_from(stmts, i + 1, end, normal, target)?;
                    self.dispatch(&inner, &format!("{{:ok, {output}}}"), &tail, &exits, target)
                }
                Node::Block { .. } => {
                    let block = [&stmts[..i], nodes.kids(id), live].concat();
                    self.flow_from(&block, i, end - 1 + nodes.kids(id).len(), normal, target)?
                }
                _ => return Err("jump outside a structured statement".into()),
            };
            lines.push(expr);
            return Ok(lines.join("\n"));
        }
        lines.push(normal.into());
        Ok(lines.join("\n"))
    }

    pub(super) fn value_loop(
        &self,
        id: NodeId,
        state: &str,
        outputs: Vec<DeclId>,
        tagged: bool,
    ) -> Result<(String, String), String> {
        let nodes = &self.p.nodes;
        let (label, cond, body, post) = match nodes.get(id) {
            Node::While { label, cond, body } => (label, cond, body, false),
            Node::DoWhile { label, cond, body } => (label, cond, body, true),
            _ => unreachable!(),
        };
        let depth = self.loops.borrow().len();
        let mut continues = false;
        walk(self.p, body, &mut |n| {
            continues |= matches!(nodes.get(n),Node::Continue {label:l} if l==label)
        });
        let once = !continues && self.terminal(body);
        let recursion = self.recursion(id, &outputs, once);
        let target = Target {
            depth,
            tagged,
            recursion: &recursion,
        };
        self.loops.borrow_mut().push(super::recursion::Frame {
            label,
            state: state.into(),
            outputs,
        });
        let result = (|| {
            let exits = self.crossing(body);
            let recur = route(Some(target), depth, "continue", state);
            let (prelude, value) = match nodes.get(cond) {
                Node::BlockValue { stmts, value } => (nodes.list(stmts), value),
                _ => (&[][..], cond),
            };
            let mut lines = vec![];
            if matches!(
                recursion,
                super::recursion::Recursion::Private { guard: Some(_), .. }
            ) {
                let yes = self.flow(nodes.kids(body), &recur, Some(target))?;
                let call = recursion
                    .guarded(self, state, &yes, tagged)?
                    .expect("guarded loop");
                return Ok((String::new(), call));
            }
            let test = self.eval(value, &mut lines)?;
            let yes = if post {
                recur.clone()
            } else {
                self.flow(nodes.kids(body), &recur, Some(target))?
            };
            lines.push(conditional(&test, &yes, &target.finish(state)));
            let check = self.flow_from(
                &[prelude, &[value]].concat(),
                0,
                prelude.len(),
                &lines.join("\n"),
                Some(target),
            )?;
            let step = if post && continues {
                // Both fallthrough and continue must run the post-test.
                let next = route(None, depth, "continue", state);
                let step = self.flow(nodes.kids(body), &next, None)?;
                let others = exits
                    .into_iter()
                    .filter(|&e| e != (depth, "continue"))
                    .collect::<Vec<_>>();
                self.dispatch(&step, &next, &check, &others, Some(target))
            } else if post {
                self.flow(nodes.kids(body), &check, Some(target))?
            } else {
                check
            };
            if once {
                Ok((String::new(), format!("(\n{}\n)", indent(&step))))
            } else {
                Ok(recursion.emit(self, state, &step))
            }
        })();
        self.loops.borrow_mut().pop();
        result
    }
}
