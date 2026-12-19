//! Elixir does not sequence rebindings between sibling arguments. Emit
//! evaluations in source order before the enclosing statement, including
//! the receiver. Lazy branches get their own bindings and return a pair.
use super::{Code, Generator, indent};
use temper_tmpl::{Flags, Node, NodeId};

impl Generator<'_> {
    fn temp(&self, id: NodeId) -> String {
        let mut name = format!("temper_value_{}", id.index());
        while self.names.has_name(&name) {
            name.push('_');
        }
        name
    }

    pub(super) fn result(&self, value: &str) -> String {
        if self.threaded {
            format!("{{{value}, temper_state}}")
        } else {
            value.into()
        }
    }

    pub(super) fn returns_pair(&self, id: NodeId) -> bool {
        crate::state::called(self.p.nodes.get(id)).is_some_and(|d| self.effects.needs(d))
    }

    // Forward the pair directly in tail position. In particular, a recursive
    // call should not need another stack frame to unpack and repack it.
    pub(super) fn returned(&self, value: Option<NodeId>, lines: &mut Vec<String>) -> Code {
        if let Some(id) = value {
            if self.returns_pair(id) {
                return self.render(id, lines);
            }
        }
        Ok(self.result(&self.optional(value, lines)?))
    }

    fn pair(&self, id: NodeId) -> Code {
        let mut lines = vec![];
        let value = self.returned(Some(id), &mut lines)?;
        lines.push(value);
        Ok(lines.join("\n"))
    }

    pub(super) fn eval(&self, id: NodeId, lines: &mut Vec<String>) -> Code {
        use Node::*;
        let nodes = &self.p.nodes;
        if !self.threaded
            || self.scalar_literal(id)
            || matches!(
                nodes.get(id),
                Local { .. } | This {} | VoidLit {} | Omitted {} | GetModuleLet { .. }
            )
        {
            return self.render(id, lines);
        }

        let mut pair = true;
        let code = match nodes.get(id) {
            IfValue { cond, then, els } => {
                let cond = self.eval(cond, lines)?;
                format!(
                    "if {cond} do\n{}\nelse\n{}\nend",
                    indent(&self.pair(then)?),
                    indent(&self.pair(els)?)
                )
            }
            And { left, right } | Or { left, right } | Coalesce { left, right } => {
                let left = self.eval(left, lines)?;
                let test = match nodes.get(id) {
                    And { .. } => left.clone(),
                    Or { .. } => format!("not {left}"),
                    _ => format!("is_nil({left})"),
                };
                format!(
                    "if {test} do\n{}\nelse\n  {{{left}, temper_state}}\nend",
                    indent(&self.pair(right)?)
                )
            }
            OrElse { body, fallback } => {
                let body = self.pair(body)?;
                let fallback = self.pair(fallback)?;
                format!(
                    "try do\n{}\ncatch\n  {{:temper_bubble, temper_state}} ->\n{}\nend",
                    indent(&body),
                    indent(&indent(&fallback))
                )
            }
            _ => {
                let code = self.render(id, lines)?;
                // Pure operations on already evaluated values can stay inline.
                // Keep calls and possible failures ordered before later siblings.
                match nodes.get(id) {
                    Upcast { .. }
                    | Downcast { .. }
                    | AsNullable { .. }
                    | NonNull { .. }
                    | Is { .. }
                    | IsNull { .. }
                    | Identical { .. }
                    | EqNullable { .. }
                    | ListLit { .. } => return Ok(code),
                    Op { op, .. } if op.info().is_some_and(|info| !info.bubbles) => {
                        return Ok(code);
                    }
                    GetField { .. } if !self.returns_pair(id) => return Ok(code),
                    Bubble { .. } => return Ok("throw({:temper_bubble, temper_state})".into()),
                    _ => {}
                }
                pair = self.returns_pair(id);
                // At the point of failure preserve all preceding writes.
                // Stateful callees already attach their own latest state.
                if !pair
                    && (nodes.flags(id).contains(Flags::MAY_BUBBLE)
                        || matches!(nodes.get(id), As { .. } | Op { .. }))
                {
                    format!(
                        "(try do {code} catch :temper_bubble -> throw({{:temper_bubble, temper_state}}) end)"
                    )
                } else {
                    code
                }
            }
        };
        let var = self.temp(id);
        let pattern = if pair { self.result(&var) } else { var.clone() };
        lines.push(format!("{pattern} = {code}"));
        Ok(var)
    }
}
