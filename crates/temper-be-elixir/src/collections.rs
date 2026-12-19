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

    // Fuse only a direct projection of values selected by a literal
    // callback comparing the pair key to a local. Neither callback can
    // have effects, so no work crosses an observable evaluation boundary.
    fn pair_lookup(&self, receiver: NodeId, mapper: NodeId) -> Option<(NodeId, DeclId)> {
        use Node::*;
        let nodes = &self.p.nodes;
        let body = |callback| {
            let FunctionLiteral { params, body, .. } = nodes.get(callback) else {
                return None;
            };
            let ([param], [stmt]) = (nodes.list(params), nodes.kids(body)) else {
                return None;
            };
            let Param { decl } = nodes.get(*param) else {
                return None;
            };
            let Return { value: Some(value) } = nodes.get(*stmt) else {
                return None;
            };
            Some((decl, value))
        };
        let reads = |expr, param, name: &str| {
            let GetField { field, object } = nodes.get(expr) else {
                return false;
            };
            self.core_type(nodes.ty(object), "core.type Pair")
                && self.p.name(field) == name
                && matches!(nodes.get(object),Local{local} if local==param)
        };
        let CallMethod {
            method,
            receiver: list,
            args,
            ..
        } = nodes.get(receiver)
        else {
            return None;
        };
        if self.qname(method) != "core.type Listed.filter()" {
            return None;
        }
        let [filter] = nodes.list(args) else {
            return None;
        };
        let (item, projection) = body(mapper)?;
        let (entry, predicate) = body(*filter)?;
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
            && reads(*left, entry, "key")
            && reads(projection, item, "value"))
        .then_some((list, key))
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
