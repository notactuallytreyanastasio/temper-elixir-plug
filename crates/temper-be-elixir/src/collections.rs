//! Immutable lists use ordinary BEAM lists. Invoke callbacks synchronously
//! only when they don't need to pass a heap or write an outer binding.
use super::{Code, Generator, indent};
use crate::state::called;
use std::cell::RefCell;
use temper_tmpl::{Node, NodeId, analysis::walk};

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

    pub(super) fn enumerate(
        &self,
        receiver: NodeId,
        callback: NodeId,
        op: &str,
        lines: &mut Vec<String>,
    ) -> Code {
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
