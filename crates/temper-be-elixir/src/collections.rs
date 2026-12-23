//! Immutable lists use ordinary BEAM lists. Immediate maps may thread
//! either a heap or a captured accumulator through Enum.map_reduce.
use super::{Code, Generator, indent};
use std::cell::RefCell;
use temper_tmpl::{DeclId, Node, NodeId, analysis::walk};

impl Generator<'_> {
    pub(crate) fn core_type(&self, ty: temper_tmpl::TypeId, name: &str) -> bool {
        temper_tmpl::analysis::nominal_decl(self.p, ty).is_some_and(|d| self.qname(d) == name)
    }

    // Inspect at most two cons cells for small bounds on immutable lists.
    // Retain a shared length calculation when another use needs the count.
    pub(super) fn list_length_test(
        &self,
        op: &str,
        args: temper_tmpl::Kids,
        lines: &mut Vec<String>,
    ) -> Option<Code> {
        use Node::*;
        let n = &self.p.nodes;
        let [left, right] = n.list(args) else {
            return None;
        };
        let (length, bound, reversed) = match (n.get(*left), n.get(*right)) {
            (_, Int32Lit { value }) => (*left, value, false),
            (Int32Lit { value }, _) => (*right, value, true),
            _ => return None,
        };
        let op = match (op, reversed) {
            ("lt", true) => "gt",
            ("le", true) => "ge",
            ("gt", true) => "lt",
            ("ge", true) => "le",
            _ => op,
        };
        let test: fn(String) -> String = match (op, bound) {
            ("eq" | "le", 0) | ("lt", 1) => |xs| format!("({xs} === [])"),
            ("gt", 0) | ("ge", 1) => |xs| format!("({xs} !== [])"),
            ("eq", 1) => |xs| format!("match?([_], {xs})"),
            ("gt", 1) | ("ge", 2) => |xs| format!("match?([_, _ | _], {xs})"),
            ("le", 1) | ("lt", 2) => |xs| format!("(not match?([_, _ | _], {xs}))"),
            _ => return None,
        };
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(length)
        else {
            return None;
        };
        let eligible = matches!(
            self.qname(method).as_str(),
            "core.type List.get length()" | "core.type Listed.get length()"
        ) && n.list(args).is_empty()
            && self.core_type(n.ty(receiver), "core.type List")
            && matches!(n.get(receiver), Local { .. })
            && !self.cse.borrow().shared(length)
            && self.cse.borrow().lookup(length).is_none();
        eligible.then(|| self.eval(receiver, lines).map(test))
    }

    pub(super) fn split_string(
        &self,
        text: NodeId,
        separator: NodeId,
        discard_empty: bool,
        lines: &mut Vec<String>,
    ) -> Code {
        let text = self.eval(text, lines)?;
        let string = self.module_prefix("String");
        let options = if discard_empty {
            "[:global, :trim_all]"
        } else {
            "[:global]"
        };
        if let Node::StringLit { value } = self.p.nodes.get(separator) {
            return if self.p.strings.get(value).is_empty() {
                // String.split(text, "") splits graphemes and adds empty ends.
                Ok(format!("{string}String.codepoints({text})"))
            } else {
                let sep = self.eval(separator, lines)?;
                Ok(format!(":binary.split({text}, {sep}, {options})"))
            };
        }
        let sep = self.eval(separator, lines)?;
        Ok(format!(
            "(case {{{text}, {sep}}} do\n  {{s, \"\"}} -> {string}String.codepoints(s)\n  {{s, delimiter}} -> :binary.split(s, delimiter, {options})\nend)"
        ))
    }

    fn unshared_split(&self, split: NodeId) -> Option<(NodeId, NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(split)
        else {
            return None;
        };
        if self.qname(method) != "core.type String.split()"
            || self.cse.borrow().shared(split)
            || self.cse.borrow().lookup(split).is_some()
        {
            return None;
        }
        let [separator] = n.list(args) else {
            return None;
        };
        Some((receiver, *separator))
    }

    // Global binary replacement visits the same non-overlapping matches
    // as split, including leading, adjacent and trailing delimiters.
    // Empty delimiters have scalar semantics and cannot be binary patterns.
    pub(super) fn replacement_split(
        &self,
        split: NodeId,
        callback: NodeId,
    ) -> Option<(NodeId, NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let (text, separator) = self.unshared_split(split)?;
        let StringLit { value } = n.get(separator) else {
            return None;
        };
        if self.p.strings.get(value).is_empty() {
            return None;
        }
        let (param, stmt) = self.unary_body(callback)?;
        let Return { value: Some(expr) } = n.get(stmt) else {
            return None;
        };
        matches!(n.get(expr), Local { local } if local == param).then_some((text, separator))
    }

    // :trim_all drops exactly the empty segments. A split on the empty
    // string already returns only nonempty code points. Any other filter
    // body must run normally, including extra statements before the test.
    pub(super) fn nonempty_split(
        &self,
        split: NodeId,
        callback: NodeId,
    ) -> Option<(NodeId, NodeId)> {
        use Node::*;
        let n = &self.p.nodes;
        let (receiver, separator) = self.unshared_split(split)?;
        let (item, stmt) = self.unary_body(callback)?;
        let Return { value: Some(test) } = n.get(stmt) else {
            return None;
        };
        let Op { op, args, .. } = n.get(test) else {
            return None;
        };
        let [empty] = n.list(args) else { return None };
        let CallMethod {
            receiver: part,
            method,
            args,
            ..
        } = n.get(*empty)
        else {
            return None;
        };
        (op.info()?.name == "Boolean.not"
            && self.qname(method) == "core.type String.get isEmpty()"
            && n.list(args).is_empty()
            && matches!(n.get(part), Local { local } if local == item))
        .then_some((receiver, separator))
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

    pub(super) fn pair_field(&self, expr: NodeId, param: DeclId, name: &str) -> bool {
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

    fn transform_body(&self, call: NodeId, expected: &str) -> Option<(NodeId, DeclId, NodeId)> {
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
        if self.qname(method) != expected {
            return None;
        }
        let (entry, stmt) = self.unary_body(*filter)?;
        Some((receiver, entry, stmt))
    }

    // A direct projection and a primitive comparison have no observable
    // effects, so a single comprehension can perform both operations.
    fn pair_lookup(&self, receiver: NodeId, mapper: NodeId) -> Option<(NodeId, DeclId)> {
        let nodes = &self.p.nodes;
        let (list, entry, filter) = self.transform_body(receiver, "core.type Listed.filter()")?;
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
        if !self.core_type(nodes.ty(list), "core.type List") {
            return None;
        }
        let key = self.pair_key(predicate, entry)?;
        self.pair_field(projection, item, "value")
            .then_some((list, key))
    }

    // Require exactly one operation between construction and the snapshot.
    // Callers check that the operands cannot observe the private builder.
    fn builder_snapshot(&self, stmts: &[NodeId], operation: &str) -> Option<(NodeId, &[NodeId])> {
        use Node::*;
        let n = &self.p.nodes;
        let [init, append, ret] = stmts else {
            return None;
        };
        let Let {
            local: builder,
            init: Some(make),
        } = n.get(*init)
        else {
            return None;
        };
        let ExprStatement { expr } = n.get(*append) else {
            return None;
        };
        let Return {
            value: Some(finish),
        } = n.get(*ret)
        else {
            return None;
        };
        let method = |id, expected: &str| {
            let CallMethod {
                method,
                receiver,
                args,
                ..
            } = n.get(id)
            else {
                return None;
            };
            (self.qname(method) == expected).then_some((receiver, n.list(args)))
        };
        let (literal, []) = method(make, "core.type List.toListBuilder()")? else {
            return None;
        };
        let (dest, args) = method(expr, operation)?;
        let (source, []) = method(finish, "core.type ListBuilder.toList()")? else {
            return None;
        };
        if ![source, dest]
            .iter()
            .all(|&id| matches!(n.get(id), Local {local} if local == builder))
        {
            return None;
        }
        Some((literal, args))
    }

    fn append_snapshot(&self, stmts: &[NodeId], operation: &str) -> Option<(NodeId, NodeId)> {
        let (literal, [items, index]) = self.builder_snapshot(stmts, operation)? else {
            return None;
        };
        matches!(self.p.nodes.get(*index), Node::Omitted {}).then_some((literal, *items))
    }

    pub(crate) fn concat_operands(&self, stmts: &[NodeId]) -> Option<(NodeId, DeclId)> {
        use Node::*;
        let n = &self.p.nodes;
        let (literal, items) = self.append_snapshot(stmts, "core.type ListBuilder.addAll()")?;
        let tail = match n.get(items) {
            Upcast { value } => value,
            _ => items,
        };
        let Local { local: rest } = n.get(tail) else {
            return None;
        };
        self.core_type(n.ty(tail), "core.type List")
            .then_some((literal, rest))
    }

    fn singleton_local(&self, literal: NodeId) -> Option<DeclId> {
        let n = &self.p.nodes;
        let Node::ListLit { items } = n.get(literal) else {
            return None;
        };
        let [head] = n.list(items) else { return None };
        let Node::Local { local } = n.get(*head) else {
            return None;
        };
        Some(local)
    }

    pub(super) fn single_cons(&self, body: NodeId) -> bool {
        self.concat_operands(self.p.nodes.kids(body))
            .and_then(|(literal, _)| self.singleton_local(literal))
            .is_some()
    }

    pub(crate) fn private_list_snapshot(&self, stmts: &[NodeId]) -> Option<String> {
        use Node::*;
        let n = &self.p.nodes;
        if let Some((input, [])) = self.builder_snapshot(stmts, "core.type ListBuilder.reverse()")
            && let Local { local } = n.get(input)
            && self.core_type(n.ty(input), "core.type List")
        {
            return Some(format!(":lists.reverse({})", self.names.get(local)));
        }
        let (literal, rest) = self.concat_operands(stmts)?;
        let right = self.names.get(rest);
        match n.get(literal) {
            Local { local } if self.core_type(n.ty(literal), "core.type List") => {
                Some(format!("({} ++ {right})", self.names.get(local)))
            }
            ListLit { .. } => {
                let local = self.singleton_local(literal)?;
                Some(format!("[{} | {right}]", self.names.get(local)))
            }
            _ => None,
        }
    }

    // Match a flag that switches once. Callers verify both callback
    // returns and every use of the flag after iteration.
    fn first_match(
        &self,
        init: NodeId,
        entry: DeclId,
        stmt: NodeId,
    ) -> Option<(DeclId, DeclId, NodeId, NodeId)> {
        use Node::*;
        let nodes = &self.p.nodes;
        let Let {
            local: flag,
            init: Some(start),
        } = nodes.get(init)
        else {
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
        (key != flag
            && local == flag
            && op.info()?.name == "Boolean.not"
            && matches!(nodes.get(*read), Local { local } if local == flag)
            && matches!(nodes.get(start), BoolLit { value: false })
            && matches!(nodes.get(value), BoolLit { value: true }))
        .then_some((flag, key, *drop, *keep))
    }

    pub(super) fn pair_delete(&self, stmts: &[NodeId]) -> Option<String> {
        use Node::*;
        let nodes = &self.p.nodes;
        let [init, ret] = stmts else { return None };
        let Return { value: Some(call) } = nodes.get(*ret) else {
            return None;
        };
        let (receiver, entry, stmt) = self.transform_body(call, "core.type Listed.filter()")?;
        if !self.known_list(receiver) {
            return None;
        }
        let Local { local: list } = nodes.get(receiver) else {
            return None;
        };
        let (_, key, drop, keep) = self.first_match(*init, entry, stmt)?;
        let returns = |stmt, expected| {
            matches!(nodes.get(stmt), Return {value: Some(v)}
            if matches!(nodes.get(v), BoolLit { value } if value == expected))
        };
        (returns(drop, false) && returns(keep, true)).then(|| {
            format!(
                "{}List.keydelete({}, {}, 0)",
                self.module_prefix("List"),
                self.names.get(list),
                self.names.get(key)
            )
        })
    }

    // Match both the replacement and the miss path. The same two
    // parameters must construct the pair in both places, and the flag
    // and builder must be private to this function.
    pub(crate) fn pair_store(&self, params: super::Kids, body: NodeId) -> bool {
        use Node::*;
        let n = &self.p.nodes;
        let [list, key, value] = n.list(params) else {
            return false;
        };
        let (Param { decl: list }, Param { decl: key }, Param { decl: value }) =
            (n.get(*list), n.get(*key), n.get(*value))
        else {
            return false;
        };
        let [init, transform, finish] = n.kids(body) else {
            return false;
        };
        let Let {
            local: changed,
            init: Some(call),
        } = n.get(*transform)
        else {
            return false;
        };
        let Some((receiver, entry, stmt)) = self.transform_body(call, "core.type Listed.map()")
        else {
            return false;
        };
        let Some((flag, matched, hit, skip)) = self.first_match(*init, entry, stmt) else {
            return false;
        };
        let If {
            cond,
            then,
            els: Some(els),
        } = n.get(*finish)
        else {
            return false;
        };
        let [ret] = n.kids(then) else { return false };
        let Some((source, added)) =
            self.append_snapshot(n.kids(els), "core.type ListBuilder.add()")
        else {
            return false;
        };
        let read = |id, expected| matches!(n.get(id), Local {local} if local == expected);
        let pair = |id| {
            matches!(n.get(id), New {ctor,args,..}
            if self.qname(ctor) == "core.type Pair.constructor()"
            && matches!(n.list(args), [k, v] if read(*k, key) && read(*v, value)))
        };
        self.core_type(n.ty(receiver), "core.type List")
            && read(receiver, list)
            && matched == key
            && read(cond, flag)
            && matches!(n.get(hit), Return {value: Some(v)} if pair(v))
            && matches!(n.get(skip), Return {value: Some(v)} if read(v, entry))
            && matches!(n.get(*ret), Return {value: Some(v)} if read(v, changed))
            && read(source, changed)
            && pair(added)
    }

    pub(super) fn enumerate(
        &self,
        receiver: NodeId,
        callback: NodeId,
        op: &str,
        initial: Option<NodeId>,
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
        let nodes = &self.p.nodes;
        let list = self.list_snapshot(receiver, self.eval(receiver, lines)?);
        let seed = initial.map(|id| self.eval(id, lines)).transpose()?;
        let inputs = match &seed {
            Some(value) => format!("{list}, {value}"),
            None => list,
        };
        let Node::FunctionLiteral { decl, params, body } = nodes.get(callback) else {
            // An imported scalar function is already known to be a plain
            // remote call. Reverse the two arguments directly for Enum.
            if op == "reduce"
                && let Node::FunctionRef { target } = nodes.get(callback)
                && self.imports.symbols.contains_key(&target)
            {
                return Ok(format!(
                    "{}Enum.reduce({inputs}, &{}(&2, &1))",
                    self.module_prefix("Enum"),
                    self.root_name(target)
                ));
            }
            // Ordinary function values already use the Elixir calling convention.
            // Bind captures before reversing arguments to avoid nested & syntax.
            let mut function = self.eval(callback, lines)?;
            if op == "reduce" {
                if !matches!(nodes.get(callback), Node::Local { .. }) {
                    let name = self.fresh_local("step");
                    lines.push(format!("{name} = {function}"));
                    function = name;
                }
                function = format!("&{function}.(&2, &1)");
            }
            return Ok(format!(
                "{}Enum.{op}({inputs}, {function})",
                self.module_prefix("Enum")
            ));
        };
        self.check_callback(callback, decl, body, false)?;
        if seed.is_some() {
            // Temper passes the accumulator first. Enum.reduce passes
            // the element first. A direct application needs no wrapper.
            if op == "reduce"
                && let ([acc, item], [stmt]) = (nodes.list(params), nodes.kids(body))
                && let Node::Param { decl: state } = nodes.get(*acc)
                && let Node::Param { decl: element } = nodes.get(*item)
                && let Node::Return { value: Some(call) } = nodes.get(*stmt)
            {
                let local = |id, expected| matches!(nodes.get(id), Node::Local {local} if local == expected);
                let capture = match nodes.get(call) {
                    Node::CallValue {
                        callee,
                        args,
                        may_bubble: false,
                    } if local(callee, element)
                        && matches!(nodes.list(args), [a] if local(*a, state)) =>
                    {
                        Some("& &1.(&2)".to_owned())
                    }
                    Node::CallFunction { callee, args, .. }
                        if !self.ordered_maps.inputs.contains_key(&callee) && self.current.all_items().any(
                            |n| matches!(nodes.get(n), Node::Function{decl,..} if decl == callee),
                        ) =>
                    {
                        match nodes.list(args) {
                            [a, b] if local(*a, state) && local(*b, element) => {
                                Some(format!("&{}(&2, &1)", self.root_name(callee)))
                            }
                            [a, b] if local(*a, element) && local(*b, state) => {
                                Some(format!("&{}/2", self.root_name(callee)))
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(capture) = capture {
                    return Ok(format!(
                        "{}Enum.reduce({inputs}, {capture})",
                        self.module_prefix("Enum")
                    ));
                }
            }
        }
        // A unary forwarding closure can use an ordinary function capture.
        if let ([param], [stmt]) = (nodes.list(params), nodes.kids(body))
            && let Node::Param { decl: arg } = nodes.get(*param)
            && let Node::Return { value: Some(call) } = nodes.get(*stmt)
            && let Node::CallFunction { callee, args, .. } = nodes.get(call)
            && !self.ordered_maps.inputs.contains_key(&callee)
            && matches!(nodes.list(args), [a] if matches!(nodes.get(*a),Node::Local {local} if local == arg))
            && self
                .current
                .all_items()
                .any(|n| matches!(nodes.get(n), Node::Function{decl,..} if decl == callee))
        {
            return Ok(format!(
                "{}Enum.{op}({inputs}, &{}/1)",
                self.module_prefix("Enum"),
                self.root_name(callee)
            ));
        }
        let function = self.literal(callback, op == "reduce")?;
        Ok(format!(
            "{}Enum.{op}({inputs}, {function})",
            self.module_prefix("Enum")
        ))
    }

    fn check_callback(
        &self,
        callback: NodeId,
        decl: DeclId,
        body: NodeId,
        escaping: bool,
    ) -> Result<(), String> {
        let captures = self.p.decls.captures(decl);
        if escaping
            && captures
                .iter()
                .any(|c| self.unstable.contains(c) && !self.effects.cells.contains(c))
        {
            return Err(self.unsupported(
                callback,
                "function literal capturing a reassigned or recursive binding",
            ));
        }
        let threaded =
            self.effects.needs(decl) && (!escaping || self.effects.handlers.contains(&decl));
        let mut safe = true;
        walk(self.p, body, &mut |id| {
            let node = self.p.nodes.get(id);
            if matches!(node, Node::Assign {local, ..} if captures.contains(&local) && !self.effects.cells.contains(&local))
                || (!threaded && self.uses_state(id))
            {
                safe = false;
            }
        });
        if !safe {
            return Err(self.unsupported(
                callback,
                if escaping {
                    "function literal requiring mutable state"
                } else {
                    "collection callback requiring mutable state"
                },
            ));
        }
        Ok(())
    }

    pub(super) fn inline_callback(&self, callback: NodeId) -> Code {
        let Node::FunctionLiteral { decl, body, .. } = self.p.nodes.get(callback) else {
            unreachable!()
        };
        self.check_callback(callback, decl, body, false)?;
        self.literal(callback, false)
    }

    // An immediate map over a snapshot visits every element once in order.
    // Keep the rebinding at a statement boundary so later operands cannot
    // accidentally see a new value before earlier operands have run.
    pub(super) fn bind_accumulating_map(
        &self,
        output: DeclId,
        value: NodeId,
        rest: Option<&[NodeId]>,
        lines: &mut Vec<String>,
    ) -> Option<Code> {
        use Node::*;
        let n = &self.p.nodes;
        let CallMethod {
            method,
            receiver,
            args,
            ..
        } = n.get(value)
        else {
            return None;
        };
        let [callback] = self.method_args(args) else {
            return None;
        };
        let FunctionLiteral { decl, params, body } = n.get(*callback) else {
            return None;
        };
        let [param] = n.list(params) else { return None };
        let Param { decl: element } = n.get(*param) else {
            return None;
        };
        let [step, ret] = n.kids(body) else {
            return None;
        };
        let Assign {
            local: acc,
            value: next,
        } = n.get(*step)
        else {
            return None;
        };
        let Return {
            value: Some(mapped),
        } = n.get(*ret)
        else {
            return None;
        };
        if self.qname(method) != "core.type Listed.map()"
            || output == acc
            || !self.p.decls.captures(decl).contains(&acc)
            || self.effects.needs(decl)
            || self.ordered_maps.locals.contains(&acc)
            || !crate::cse::total(self.p, next)
            || !crate::cse::total(self.p, mapped)
        {
            return None;
        }
        let uses = |id, target, include_capture| {
            let mut found = false;
            walk(self.p, id, &mut |site| {
                found |= matches!(n.get(site), Local { local } if local == target)
                    || (include_capture
                        && matches!(n.get(site), FunctionLiteral { decl, .. }
                        if self.p.decls.captures(decl).contains(&target)));
            });
            found
        };
        let live = |target| {
            if rest.is_none_or(|tail| tail.iter().any(|&id| uses(id, target, true))) {
                self.names.get(target)
            } else {
                "_"
            }
        };
        let seed = self.names.get(acc);
        let item = if uses(body, element, false) {
            self.names.get(element)
        } else {
            "_"
        };
        let previous = if uses(next, acc, false) { seed } else { "_" };
        Some((|| {
            let items = self.list_snapshot(receiver, self.eval(receiver, lines)?);
            let locals = RefCell::default();
            let cse = RefCell::default();
            let scope = Generator { cse: &cse, ..*self };
            let f = scope.function(decl, *callback, &locals);
            let mut inner = vec![];
            let update = f.bind_local(acc, next, &mut inner)?;
            inner.push(update);
            let result = f.eval(mapped, &mut inner)?;
            inner.push(format!("{{{result}, {seed}}}"));
            Ok(format!(
                "{{{}, {}}} = {}Enum.map_reduce({items}, {seed}, fn {item}, {previous} ->\n{}\nend)",
                live(output),
                live(acc),
                self.module_prefix("Enum"),
                indent(&inner.join("\n"))
            ))
        })())
    }

    pub(super) fn stateful_map(
        &self,
        receiver: NodeId,
        callback: NodeId,
        lines: &mut Vec<String>,
    ) -> Code {
        let items = self.list_snapshot(receiver, self.eval(receiver, lines)?);
        let function = self.inline_callback(callback)?;
        Ok(format!(
            "{}Enum.map_reduce({items}, {}, {function})",
            self.module_prefix("Enum"),
            self.heap
        ))
    }

    pub(super) fn closure(&self, callback: NodeId, decl: DeclId, body: NodeId) -> Code {
        self.check_callback(callback, decl, body, true)?;
        self.literal(callback, false)
    }

    fn literal(&self, callback: NodeId, reverse: bool) -> Code {
        let Node::FunctionLiteral { decl, params, body } = self.p.nodes.get(callback) else {
            unreachable!()
        };
        // Local functions have one full-arity clause. Their lowered body
        // applies defaults, including those that read the enclosing scope.
        let locals = RefCell::default();
        let cse = RefCell::default();
        let scope = Generator { cse: &cse, ..*self };
        let f = scope.function(decl, callback, &locals);
        let mut args = f.parameters(params, false)?;
        // Preserve callback arity, including unused parameters on error
        // paths. Nested closures can still read an outer parameter.
        let mut reads = std::collections::HashSet::new();
        walk(self.p, body, &mut |id| {
            if let Node::Local { local } = self.p.nodes.get(id) {
                reads.insert(local);
            }
        });
        for (arg, &param) in args.iter_mut().zip(self.p.nodes.list(params)) {
            if let Node::Param { decl } = self.p.nodes.get(param)
                && !reads.contains(&decl)
            {
                *arg = "_".into();
            }
        }
        if reverse {
            args.reverse();
        }
        let factory = self.effects.factories.contains(&decl);
        if f.threaded && !factory {
            args.push(f.heap.to_owned());
        }
        let args = args.join(", ");
        let mut early_return = false;
        let code = f.tail_block(body, &mut early_return)?;
        let code = if early_return {
            indent(&format!(
                "try do\n{code}\ncatch\n  {{:temper_return, temper_result}} -> temper_result\nend"
            ))
        } else {
            code
        };
        if factory {
            return Ok(format!("fn {args} ->\n  {} = %{{}}\n{code}\nend", f.heap));
        }
        Ok(format!("fn {args} ->\n{code}\nend"))
    }
}
