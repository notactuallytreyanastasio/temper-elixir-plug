//! Elixir does not sequence rebindings between sibling arguments. Emit
//! evaluations in source order before the enclosing statement, including
//! the receiver. Lazy branches get their own bindings and return a pair.
use super::{Code, Generator, indent};
use temper_tmpl::{Flags, Kids, Node, NodeId, naming::snake_case};

/// A call may need sequencing before the next operand even if it has
/// no state argument. State carries a Void mutation, Pair a result and state.
pub(super) enum Value {
    Inline(String),
    // A do/end expression needs delimiters as an operand, but can stand
    // alone in a binding or return position.
    Block(String),
    Ordered(String),
    State(String),
    Pair(String),
}

impl Value {
    pub(super) fn bind(self, name: &str, state: &str) -> String {
        match self {
            Self::State(code) if name == "_" => format!("{state} = {code}"),
            Self::State(code) => format!("{state} = {code}\n{name} = nil"),
            Self::Pair(code) => format!("{{{name}, {state}}} = {code}"),
            Self::Inline(code) | Self::Block(code) | Self::Ordered(code) => {
                format!("{name} = {code}")
            }
        }
    }
}

impl Generator<'_> {
    fn temp(&self, id: NodeId) -> String {
        use Node::*;
        let base = match self.p.nodes.get(id) {
            GetModuleLet { target } => self.names.get(target).to_owned(),
            GetField { object, field } => {
                let field = self.names.get(field);
                match self.p.nodes.get(object) {
                    Local { local } => format!("{}_{field}", self.names.get(local)),
                    _ => field.to_owned(),
                }
            }
            New { ctor, .. } => snake_case(self.names.get(self.p.decls.get(ctor).owner)),
            CallFunction { callee, .. } => self.names.get(callee).to_owned(),
            CallMethod { method, .. } if self.available_member(method) => {
                self.names.get(method).to_owned()
            }
            FunctionLiteral { decl, .. } if self.effects.handlers.contains(&decl) => {
                "handler".into()
            }
            CallMethod { .. }
                if temper_tmpl::analysis::fun_signature(self.p, self.p.nodes.ty(id)).is_some() =>
            {
                "handler".into()
            }
            CallMethod { .. } => "text".into(),
            IfValue { .. } => "selected".into(),
            OrElse { .. } => "recovered".into(),
            Coalesce { .. } => "resolved".into(),
            And { .. } | Or { .. } => "condition".into(),
            As { .. } => "converted".into(),
            Op { op, .. } => match op.info().map(|info| info.name) {
                Some("Int32.div" | "Int64.div") => "quotient",
                Some("Int32.mod" | "Int64.mod") => "remainder",
                _ => "result",
            }
            .into(),
            _ => "result".into(),
        };
        let base = if base.starts_with(|c: char| c.is_ascii_lowercase()) {
            base.as_str()
        } else {
            "result"
        };
        self.fresh_local(base)
    }

    pub(super) fn fresh_local(&self, base: &str) -> String {
        let mut bound = self.locals.borrow_mut();
        let mut name = base.to_owned();
        let mut suffix = 2;
        while name == self.receiver
            || name == self.heap
            || crate::names::RESERVED.contains(&name.as_str())
            || !bound.insert(name.clone())
        {
            name = format!("{base}_{suffix}");
            suffix += 1;
        }
        name
    }

    pub(super) fn result(&self, value: &str) -> String {
        if self.threaded {
            format!("{{{value}, {}}}", self.heap)
        } else {
            value.into()
        }
    }

    pub(super) fn uses_state(&self, id: NodeId) -> bool {
        self.effects.uses_state(self.p, id)
    }

    // Forward the pair directly in tail position. In particular, a recursive
    // call should not need another stack frame to unpack and repack it.
    pub(super) fn returned(&self, value: Option<NodeId>, lines: &mut Vec<String>) -> Code {
        let Some(id) = value else {
            return Ok(self.result("nil"));
        };
        match self.expression(id, lines)? {
            Value::State(code) => Ok(format!("{{nil, {code}}}")),
            Value::Pair(code) => Ok(code),
            Value::Inline(code) | Value::Block(code) | Value::Ordered(code) => {
                Ok(self.result(&code))
            }
        }
    }

    fn pair(&self, id: NodeId) -> Code {
        let mut lines = vec![];
        let value = self.returned(Some(id), &mut lines)?;
        lines.push(value);
        Ok(lines.join("\n"))
    }

    // Escapes can split one Temper literal into a tree of String.cat
    // operations. Reassemble the raw text before escaping it for Elixir.
    // Never evaluate calls, locals or conversions at compile time.
    pub(crate) fn literal_string(&self, id: NodeId) -> Option<String> {
        let nodes = &self.p.nodes;
        let mut pending = vec![id];
        let mut text = String::new();
        while let Some(part) = pending.pop() {
            match nodes.get(part) {
                Node::StringLit { value } => text.push_str(self.p.strings.get(value)),
                Node::Op { op, args, .. } if op.info()?.name == "String.cat" => {
                    let [left, right] = nodes.list(args) else {
                        return None;
                    };
                    pending.extend([*right, *left]);
                }
                _ => return None,
            }
        }
        Some(super::string(&text))
    }

    // Type-only errors can leave a non-string in a string local. Delay
    // conversion until interpolation and preserve Temper's spelling of null.
    pub(super) fn string_operand(&self, id: NodeId, lines: &mut Vec<String>) -> Code {
        let value = self.eval(id, lines)?;
        if !self.runs_type_errors
            || match self.p.nodes.get(id) {
                Node::StringLit { .. } => true,
                Node::Op { op, .. } => op.info().is_some_and(|info| info.name == "String.cat"),
                _ => false,
            }
        {
            return Ok(value);
        }
        self.helpers.borrow_mut().insert(
            r#"defp temper_string_operand(nil), do: "null"
defp temper_string_operand(value), do: to_string(value)"#,
        );
        Ok(format!("temper_string_operand({value})"))
    }

    // Preserve the first computation and any shared prefix. The remaining
    // operands are reads or literals, so reassociation cannot move effects
    // or bindings across a concatenation.
    pub(super) fn string_chain(&self, id: NodeId, lines: &mut Vec<String>) -> Option<Code> {
        let n = &self.p.nodes;
        let mut prefix = id;
        let mut suffix = vec![];
        while let Node::Op { op, args, .. } = n.get(prefix) {
            let [left, right] = n.list(args) else { break };
            if op.info()?.name != "String.cat"
                || !matches!(n.get(*right), Node::Local { .. } | Node::StringLit { .. })
                || (prefix != id
                    && (self.cse.borrow().shared(prefix)
                        || self.cse.borrow().lookup(prefix).is_some()))
            {
                break;
            }
            suffix.push(*right);
            prefix = *left;
        }
        if suffix.len() < 2 {
            return None;
        }
        Some((|| {
            let mut text = format!("({}", self.string_operand(prefix, lines)?);
            for part in suffix.into_iter().rev() {
                text.push_str(" <> ");
                text.push_str(&self.string_operand(part, lines)?);
            }
            text.push(')');
            Ok(text)
        })())
    }

    pub(super) fn eval(&self, id: NodeId, lines: &mut Vec<String>) -> Code {
        self.eval_in(id, lines, true)
    }

    // A block arm already delimits its result and any branch-local bindings.
    pub(super) fn conditional_arm(&self, id: NodeId) -> Code {
        let mut lines = vec![];
        let result = self.eval_in(id, &mut lines, false)?;
        lines.push(result);
        Ok(lines.join("\n"))
    }

    fn eval_in(&self, id: NodeId, lines: &mut Vec<String>, operand: bool) -> Code {
        let value = self.expression(id, lines)?;
        if let Value::State(code) = value {
            lines.push(format!("{} = {code}", self.heap));
            return Ok("nil".into());
        }
        if let Value::Inline(code) | Value::Block(code) = &value
            && !(self.cse.borrow().shared(id) && crate::cse::total(self.p, id))
        {
            if operand && matches!(value, Value::Block(_)) {
                return Ok(format!("({code})"));
            }
            return Ok(code.clone());
        }
        let name = self.temp(id);
        self.cse.borrow_mut().bind(id, &name);
        lines.push(value.bind(&name, self.heap));
        Ok(name)
    }

    pub(crate) fn method_args(&self, args: Kids) -> &[NodeId] {
        let mut args = self.p.nodes.list(args);
        while args
            .last()
            .is_some_and(|&n| matches!(self.p.nodes.get(n), Node::Omitted {}))
        {
            args = &args[..args.len() - 1];
        }
        args
    }

    pub(super) fn expression(&self, id: NodeId, lines: &mut Vec<String>) -> Result<Value, String> {
        use Node::*;
        if let Some(name) = self.cse.borrow().lookup(id) {
            return Ok(Value::Inline(name));
        }
        let state = self.heap;
        let nodes = &self.p.nodes;
        if let Local { local } = nodes.get(id)
            && self.effects.cells.contains(&local)
        {
            return Ok(Value::Ordered(format!(
                "{}Map.fetch!({state}, {})",
                self.module_prefix("Map"),
                self.names.get(local)
            )));
        }
        if let GetModuleLet { target } = nodes.get(id)
            && self.imports.state_variables.contains(&target)
        {
            return Ok(Value::Ordered(format!(
                "{}({state})",
                self.root_name(target)
            )));
        }
        if let GetModuleLet { target } = nodes.get(id)
            && self.effects.slots.contains(&target)
        {
            if let Some(slot) = self.dependency_slot(target) {
                return Ok(Value::Ordered(format!(
                    "Elixir.Map.fetch!({state}, {slot})"
                )));
            }
            // Snapshot before the next operand can replace the state map.
            return Ok(Value::Ordered(format!(
                "{state}.{}",
                self.names.get(target)
            )));
        }
        if let Upcast { value } = nodes.get(id)
            && self.core_type(nodes.ty(id), "core.type Mapped")
            && self.core_type(nodes.ty(value), "core.type Map")
        {
            return self
                .ordered_receiver(id, value, "Map to Mapped", lines)
                .map(Value::Inline);
        }
        if let CallFunction { callee, args, .. } = nodes.get(id)
            && self.qname(callee) == "std/json.parseJsonToProducer()"
            && let [source, target] = nodes.list(args)
        {
            return self.json_read(id, *source, *target, lines);
        }
        // A collection read uses the current heap, but only a write or a
        // stateful callback returns a pair. Let the lowering that selects
        // the operation choose its result convention as well.
        if let CallMethod {
            method,
            receiver,
            args,
            ..
        } = nodes.get(id)
            && self.uses_state(id)
        {
            let q = self.qname(method);
            let args = self.method_args(args);
            if self.effects.map_calls.contains(&id) {
                return self.map_method(id, &q, receiver, args, lines);
            }
            if self.effects.list_calls.contains(&id) {
                return self.list_method(id, &q, receiver, args, lines);
            }
            if q == "std/temporal.type Date.encodeToJson()"
                && let [producer] = args
            {
                let date = self.eval(receiver, lines)?;
                let key = self.eval(*producer, lines)?;
                self.json_events();
                return Ok(Value::State(format!(
                    "temper_json_event({}, {key}, {{:json_string, Elixir.Date.to_iso8601({date})}})",
                    self.heap
                )));
            }
            if let Some(method) = q.strip_prefix("std/json.type JsonSyntaxTreeProducer.")
                && matches!(method, "toJsonSyntaxTree()" | "get jsonError()")
                && args.is_empty()
            {
                return self.json_tree_method(id, method, receiver, lines);
            }
            if let Some(method) = q
                .strip_prefix("std/json.type JsonProducer.")
                .or_else(|| q.strip_prefix("std/json.type JsonSyntaxTreeProducer."))
            {
                return self.json_event(id, method, receiver, args, lines);
            }
            if let Some(method) = q.strip_prefix("std/json.type JsonTextProducer.") {
                return self.json_method(id, method, receiver, args, lines);
            }
            if let Some(method) = q.strip_prefix("core.type DenseBitVector.") {
                return self.bits_method(id, method, receiver, args, lines);
            }
            if let Some(method) = q.strip_prefix("core.type Deque.") {
                return self.deque_method(id, method, receiver, args, lines);
            }
            if let Some(method) = q.strip_prefix("core.type StringBuilder.") {
                return self.builder_method(id, method, receiver, args, lines);
            }
        }
        if let OrElse { body, fallback } = nodes.get(id)
            && let Some((map, key)) = self.tagged_fetch(body, fallback)
        {
            let map = self.eval(map, lines)?;
            let key = self.eval(key, lines)?;
            return Ok(Value::Block(format!(
                "case {}Map.fetch({map}, {key}) do\n  :error -> nil\n  hit -> hit\nend",
                self.module_prefix("Map")
            )));
        }
        if (!self.threaded && !self.uses_state(id))
            || self.scalar_literal(id)
            || matches!(
                nodes.get(id),
                Local { .. } | This {} | VoidLit {} | Omitted {} | GetModuleLet { .. }
            )
        {
            let code = self.render(id, lines)?;
            return Ok(
                if matches!(nodes.get(id), IfValue { .. }) && code.contains('\n') {
                    Value::Block(code)
                } else {
                    Value::Inline(code)
                },
            );
        }

        let mut pair = true;
        let code = match nodes.get(id) {
            // These conversions have no runtime representation. Preserve
            // the operand's calling convention, including in tail position.
            Upcast { value, .. }
            | Downcast { value }
            | AsNullable { value }
            | NonNull { value } => {
                return self.expression(value, lines);
            }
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
                    "if {test} do\n{}\nelse\n  {{{left}, {state}}}\nend",
                    indent(&self.pair(right)?)
                )
            }
            OrElse { body, fallback } => {
                let body = self.pair(body)?;
                let fallback = self.pair(fallback)?;
                format!(
                    "try do\n{}\ncatch\n  {{:temper_bubble, {state}}} ->\n{}\nend",
                    indent(&body),
                    indent(&indent(&fallback))
                )
            }
            _ => {
                let code = self.render(id, lines)?;
                // Pure operations on already evaluated values can stay inline.
                // Keep calls and possible failures ordered before later siblings.
                match nodes.get(id) {
                    Is { .. }
                    | IsNull { .. }
                    | Identical { .. }
                    | EqNullable { .. }
                    | ListLit { .. } => return Ok(Value::Inline(code)),
                    Op { op, .. } if op.info().is_some_and(|info| !info.bubbles) => {
                        return Ok(Value::Inline(code));
                    }
                    GetField { .. } if !self.uses_state(id) => return Ok(Value::Inline(code)),
                    Bubble { .. } => {
                        return Ok(Value::Inline(format!("throw({{:temper_bubble, {state}}})")));
                    }
                    _ => {}
                }
                pair = self.uses_state(id);
                // At the point of failure preserve all preceding writes.
                // Stateful callees already attach their own latest state.
                if !pair
                    && (nodes.flags(id).contains(Flags::MAY_BUBBLE)
                        || temper_tmpl::analysis::radix_may_bubble(self.p, id)
                        || matches!(nodes.get(id), As { .. } | Op { .. }))
                {
                    format!(
                        "(try do {code} catch :temper_bubble -> throw({{:temper_bubble, {state}}}) end)"
                    )
                } else {
                    code
                }
            }
        };
        Ok(if pair {
            Value::Pair(code)
        } else {
            Value::Ordered(code)
        })
    }
}
