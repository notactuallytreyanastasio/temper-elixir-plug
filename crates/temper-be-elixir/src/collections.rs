//! Immutable lists use ordinary BEAM lists. Invoke callbacks synchronously
//! only when they don't need to pass a heap or write an outer binding.
use super::{Code, Generator, indent};
use crate::state::called;
use std::cell::RefCell;
use temper_tmpl::{DeclId, Node, NodeId, analysis::walk};

impl Generator<'_> {
    pub(crate) fn core_type(&self, ty: temper_tmpl::TypeId, name: &str) -> bool {
        temper_tmpl::analysis::nominal_decl(self.p, ty).is_some_and(|d| self.qname(d) == name)
    }

    pub(super) fn split_string(
        &self,
        text: NodeId,
        separator: NodeId,
        lines: &mut Vec<String>,
    ) -> Code {
        let text = self.eval(text, lines)?;
        let string = self.module_prefix("String");
        if let Node::StringLit { value } = self.p.nodes.get(separator) {
            return if self.p.strings.get(value).is_empty() {
                // String.split(text, "") splits graphemes and adds empty ends.
                Ok(format!("{string}String.codepoints({text})"))
            } else {
                let sep = self.eval(separator, lines)?;
                Ok(format!(":binary.split({text}, {sep}, [:global])"))
            };
        }
        let sep = self.eval(separator, lines)?;
        Ok(format!(
            "(case {{{text}, {sep}}} do\n  {{s, \"\"}} -> {string}String.codepoints(s)\n  {{s, delimiter}} -> :binary.split(s, delimiter, [:global])\nend)"
        ))
    }

    fn unary_body(&self, callback: NodeId) -> Option<(DeclId, NodeId)> {
        use Node::*;
        let nodes = &self.p.nodes;
        let FunctionLiteral { params, body, .. } = nodes.get(callback) else {
            return None;
        };
        let ([param], [stmt]) = (nodes.list(params), nodes.kids(body)) else {
            return None;
        };
        let Param { decl } = nodes.get(*param) else {
            return None;
        };
        Some((decl, *stmt))
    }

    fn pair_field(&self, expr: NodeId, param: DeclId, name: &str) -> bool {
        let nodes = &self.p.nodes;
        let Node::GetField { field, object } = nodes.get(expr) else {
            return false;
        };
        self.core_type(nodes.ty(object), "core.type Pair")
            && self.p.name(field) == name
            && matches!(nodes.get(object), Node::Local { local } if local == param)
    }

    fn pair_key(&self, predicate: NodeId, entry: DeclId) -> Option<DeclId> {
        use Node::*;
        let nodes = &self.p.nodes;
        let Op { op, args, .. } = nodes.get(predicate) else {
            return None;
        };
        let [left, right] = nodes.list(args) else {
            return None;
        };
        let Local { local: key } = nodes.get(*right) else {
            return None;
        };
        (key != entry
            && matches!(
                op.info()?.name,
                "String.eq" | "Int32.eq" | "Int64.eq" | "Boolean.eq"
            )
            && self.pair_field(*left, entry, "key"))
        .then_some(key)
    }

    fn filter_body(&self, call: NodeId) -> Option<(NodeId, DeclId, NodeId)> {
        let nodes = &self.p.nodes;
        let Node::CallMethod {
            method,
            receiver,
            args,
            ..
        } = nodes.get(call)
        else {
            return None;
        };
        let [filter] = nodes.list(args) else {
            return None;
        };
        if self.qname(method) != "core.type Listed.filter()" {
            return None;
        }
        let (entry, stmt) = self.unary_body(*filter)?;
        Some((receiver, entry, stmt))
    }

    // A direct projection and a primitive comparison have no observable
    // effects, so a single comprehension can perform both operations.
    fn pair_lookup(&self, receiver: NodeId, mapper: NodeId) -> Option<(NodeId, DeclId)> {
        let nodes = &self.p.nodes;
        let (list, entry, filter) = self.filter_body(receiver)?;
        let (item, map) = self.unary_body(mapper)?;
        let Node::Return {
            value: Some(predicate),
        } = nodes.get(filter)
        else {
            return None;
        };
        let Node::Return {
            value: Some(projection),
        } = nodes.get(map)
        else {
            return None;
        };
        let key = self.pair_key(predicate, entry)?;
        self.pair_field(projection, item, "value")
            .then_some((list, key))
    }

    // Match the whole body. The false flag is private, becomes true only
    // on the first match, and cannot be read after the filter returns.
    pub(super) fn pair_delete(&self, stmts: &[NodeId]) -> Option<String> {
        use Node::*;
        let nodes = &self.p.nodes;
        let [init, ret] = stmts else { return None };
        let Let {
            local: flag,
            init: Some(start),
        } = nodes.get(*init)
        else {
            return None;
        };
        let Return { value: Some(call) } = nodes.get(*ret) else {
            return None;
        };
        let (receiver, entry, stmt) = self.filter_body(call)?;
        let Local { local: list } = nodes.get(receiver) else {
            return None;
        };
        let If {
            cond,
            then,
            els: Some(els),
        } = nodes.get(stmt)
        else {
            return None;
        };
        let And { left, right } = nodes.get(cond) else {
            return None;
        };
        let Op { op, args, .. } = nodes.get(left) else {
            return None;
        };
        let [read] = nodes.list(args) else {
            return None;
        };
        let key = self.pair_key(right, entry)?;
        let ([set, drop], [keep]) = (nodes.kids(then), nodes.kids(els)) else {
            return None;
        };
        let Assign { local, value } = nodes.get(*set) else {
            return None;
        };
        let returns = |stmt, expected| {
            matches!(nodes.get(stmt), Return {value: Some(v)}
            if matches!(nodes.get(v), BoolLit { value } if value == expected))
        };
        (key != flag
            && local == flag
            && op.info()?.name == "Boolean.not"
            && matches!(nodes.get(*read), Local { local } if local == flag)
            && matches!(nodes.get(start), BoolLit { value: false })
            && matches!(nodes.get(value), BoolLit { value: true })
            && returns(*drop, false)
            && returns(*keep, true))
        .then(|| {
            format!(
                "{}List.keydelete({}, {}, 0)",
                self.module_prefix("List"),
                self.names.get(list),
                self.names.get(key)
            )
        })
    }

    pub(super) fn enumerate(
        &self,
        receiver: NodeId,
        callback: NodeId,
        op: &str,
        lines: &mut Vec<String>,
    ) -> Code {
        if op == "map"
            && let Some((list, key)) = self.pair_lookup(receiver, callback)
        {
            let values = self.eval(list, lines)?;
            return Ok(format!(
                "(for {{^{}, value}} <- {values}, do: value)",
                self.names.get(key)
            ));
        }
        let Node::FunctionLiteral { decl, params, body } = self.p.nodes.get(callback) else {
            return Err(self.unsupported(callback, "expected a map or filter function literal"));
        };
        let captures = self.p.decls.captures(decl);
        let mut safe = true;
        walk(self.p, body, &mut |id| {
            let node = self.p.nodes.get(id);
            if matches!(node, Node::Assign {local, ..} if captures.contains(&local))
                || called(node).is_some_and(|d| self.effects.needs(d))
            {
                safe = false;
            }
        });
        if !safe {
            return Err(
                self.unsupported(callback, "map or filter callback requiring mutable state")
            );
        }
        let list = self.eval(receiver, lines)?;
        // A unary forwarding closure can use an ordinary function capture.
        let nodes = &self.p.nodes;
        if let ([param], [stmt]) = (nodes.list(params), nodes.kids(body))
            && let Node::Param { decl: arg } = nodes.get(*param)
            && let Node::Return { value: Some(call) } = nodes.get(*stmt)
            && let Node::CallFunction { callee, args, .. } = nodes.get(call)
            && matches!(nodes.list(args), [a] if matches!(nodes.get(*a),Node::Local {local} if local == arg))
            && self.p.modules[0]
                .all_items()
                .any(|n| matches!(nodes.get(n), Node::Function{decl,..} if decl == callee))
        {
            return Ok(format!(
                "{}Enum.{op}({list}, &{}/1)",
                self.module_prefix("Enum"),
                self.root_name(callee)
            ));
        }
        let locals = RefCell::default();
        let cse = RefCell::default();
        let scope = Generator { cse: &cse, ..*self };
        let f = scope.function(decl, callback, &locals);
        let args = f.parameters(params)?.join(", ");
        let mut early_return = false;
        let code = f.tail_block(body, &mut early_return)?;
        let code = if early_return {
            indent(&format!(
                "try do\n{code}\ncatch\n  {{:temper_return, temper_result}} -> temper_result\nend"
            ))
        } else {
            code
        };
        Ok(format!(
            "{}Enum.{op}({list}, fn {args} ->\n{code}\nend)",
            self.module_prefix("Enum")
        ))
    }
}
