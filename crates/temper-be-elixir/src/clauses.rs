//! Split leading sealed type and Boolean decisions into function heads.
//! No test is moved past work, and no branch-local binding escapes a clause.
use super::{Code, Generator, indent};
use temper_tmpl::{
    DeclId, DeclKind, Facts, Kids, Node, NodeId,
    analysis::{nominal_decl, walk},
};

#[derive(Clone, Copy)]
enum Arm<'a> {
    Body(&'a [NodeId]),
    Predicate(bool),
}

struct SealedDispatch<'a> {
    subject: DeclId,
    params: Vec<DeclId>,
    arms: Vec<(DeclId, Arm<'a>)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ListGuard {
    Empty,
    Singleton,
}

pub(super) struct GuardedHead {
    pub subject: NodeId,
    pub guard: ListGuard,
    pub usage: HeadUse,
    pub hit: NodeId,
    pub miss: NodeId,
}

pub(super) enum HeadUse {
    Return,
    Invoke(NodeId),
    Bind(DeclId, NodeId),
}

impl Generator<'_> {
    // A pure string switch can select host actions without evaluating them.
    // The first parameter is the discriminant. Every leaf must return one
    // of the remaining parameters directly, including the final fallback.
    pub(crate) fn literal_actions(
        &self,
        params: Kids,
        mut block: NodeId,
    ) -> Option<Vec<(Option<&str>, usize)>> {
        use Node::*;
        let n = &self.p.nodes;
        let (subject, actions) = n.list(params).split_first()?;
        let Param { decl } = n.get(*subject) else {
            return None;
        };
        let action = |stmt| {
            let Return { value: Some(value) } = n.get(stmt) else {
                return None;
            };
            let Local { local } = n.get(value) else {
                return None;
            };
            actions
                .iter()
                .position(|&a| matches!(n.get(a), Param { decl } if decl == local))
        };
        let mut cases = vec![];
        loop {
            let [stmt] = n.kids(block) else { return None };
            if let Some(index) = action(*stmt) {
                cases.push((None, index));
                return Some(cases);
            }
            let If {
                cond,
                then,
                els: Some(rest),
            } = n.get(*stmt)
            else {
                return None;
            };
            let Op { op, args, .. } = n.get(cond) else {
                return None;
            };
            let [left, right] = n.list(args) else {
                return None;
            };
            if op.info()?.name != "String.eq"
                || !matches!(n.get(*left), Local { local } if local == decl)
            {
                return None;
            }
            let StringLit { value } = n.get(*right) else {
                return None;
            };
            let [hit] = n.kids(then) else { return None };
            cases.push((Some(self.p.strings.get(value)), action(*hit)?));
            block = rest;
        }
    }

    // A literal switch returning arguments can use function heads. No
    // branch-local work moves, and all arguments are still evaluated once
    // by the caller. Avoid unreachable clauses for repeated literals.
    pub(super) fn action_heads(
        &self,
        head: &str,
        params: Kids,
        args: &[String],
        body: NodeId,
    ) -> Option<String> {
        let cases = self.literal_actions(params, body)?;
        if cases.len() < 3 || self.p.nodes.list(params).iter().any(|&id| {
            matches!(self.p.nodes.get(id), Node::Param { decl } if self.p.decls.get(decl).facts.contains(Facts::OPTIONAL))
        }) {
            return None;
        }
        let mut seen = std::collections::HashSet::new();
        let mut clauses = vec![];
        for (literal, index) in cases {
            let mut patterns = vec!["_"; args.len()];
            // OTP 27 compiles binary patterns as a binary matcher. A
            // guard keeps the compact exact comparison for whole strings.
            let guard = if let Some(value) = literal {
                if !seen.insert(value) {
                    return None;
                }
                patterns[0] = &args[0];
                format!(" when {} === {}", args[0], super::string(value))
            } else {
                String::new()
            };
            let selected = &args[index + 1];
            patterns[index + 1] = selected;
            clauses.push(format!(
                "{head}({}){guard}, do: {selected}",
                patterns.join(", ")
            ));
        }
        Some(clauses.join("\n"))
    }

    // The nonempty branch can return the head, call a callback on it,
    // or bind it as the first operation and continue with the branch.
    // Do not move any intervening work or repeat an effectful receiver.
    pub(super) fn guarded_head(
        &self,
        cond: NodeId,
        then: NodeId,
        other: NodeId,
    ) -> Option<GuardedHead> {
        use Node::*;
        let n = &self.p.nodes;
        // Normalize only this pattern candidate. The generic branch
        // emitter must still see the original condition and arm order.
        let (cond, then, other) = match n.get(cond) {
            Op { op, args, .. } if op.info()?.name == "Boolean.not" => {
                let [inner] = n.list(args) else { return None };
                (*inner, other, then)
            }
            _ => (cond, then, other),
        };
        let zero = |id| matches!(n.get(id), Int32Lit { value: 0 });
        let count = |id| match n.get(id) {
            Int32Lit { value: 0 } => Some(ListGuard::Empty),
            Int32Lit { value: 1 } => Some(ListGuard::Singleton),
            _ => None,
        };
        let (test, length) = match n.get(cond) {
            Op { op, args, .. } if op.info()?.name == "Int32.eq" => match n.list(args) {
                [a, b] if count(*b).is_some() => (*a, count(*b)),
                [a, b] if count(*a).is_some() => (*b, count(*a)),
                _ => return None,
            },
            _ => (cond, None),
        };
        let CallMethod {
            method,
            receiver,
            args,
            ..
        } = n.get(test)
        else {
            return None;
        };
        let valid = match self.qname(method).as_str() {
            "core.type List.get length()" | "core.type Listed.get length()" => length.is_some(),
            "core.type Listed.get isEmpty()" => length.is_none(),
            _ => false,
        };
        let Local { local: list } = n.get(receiver) else {
            return None;
        };
        if !valid || !n.list(args).is_empty() || !self.core_type(n.ty(receiver), "core.type List") {
            return None;
        }
        let guard = length.unwrap_or(ListGuard::Empty);
        let (hit, miss) = if guard == ListGuard::Singleton {
            (then, other)
        } else {
            (other, then)
        };
        let (stmt, rest) = n.kids(hit).split_first()?;
        let (access, usage) = match n.get(*stmt) {
            Let {
                local,
                init: Some(value),
            } if !rest.is_empty() => (value, HeadUse::Bind(local, value)),
            Return { value: Some(value) } if rest.is_empty() => match n.get(value) {
                CallValue {
                    callee,
                    args,
                    may_bubble: false,
                } if matches!(n.get(callee), Local { .. }) => {
                    let [arg] = n.list(args) else { return None };
                    (*arg, HeadUse::Invoke(callee))
                }
                _ => (value, HeadUse::Return),
            },
            _ => return None,
        };
        let CallMethod {
            method,
            receiver: source,
            args,
            ..
        } = n.get(access)
        else {
            return None;
        };
        (matches!(
            self.qname(method).as_str(),
            "core.type List.get()" | "core.type Listed.get()"
        ) && matches!(n.get(source), Local {local} if local == list)
            && matches!(n.list(args), [index] if zero(*index)))
        .then_some(GuardedHead {
            subject: receiver,
            guard,
            usage,
            hit,
            miss,
        })
    }

    fn test(&self, stmt: NodeId) -> Option<(DeclId, DeclId)> {
        let nodes = &self.p.nodes;
        let value = match nodes.get(stmt) {
            Node::If { cond, .. } | Node::Return { value: Some(cond) } => cond,
            _ => return None,
        };
        let Node::Is { value, ty } = nodes.get(value) else {
            return None;
        };
        let Node::Local { local } = nodes.get(value) else {
            return None;
        };
        let target = nominal_decl(self.p, ty)?;
        (self.p.decls.get(target).kind == DeclKind::Class).then_some((local, target))
    }

    // A matching arm must finish the function. Otherwise the following
    // statements would also run on the matched path.
    fn select<'a>(&'a self, mut stmts: &'a [NodeId], param: DeclId, variant: DeclId) -> Arm<'a> {
        let nodes = &self.p.nodes;
        while let Some((&stmt, rest)) = stmts.split_first() {
            let Some((subject, target)) = self.test(stmt) else {
                break;
            };
            if subject != param {
                break;
            }
            let Node::If { then, els, .. } = nodes.get(stmt) else {
                return Arm::Predicate(variant == target);
            };
            let yes = nodes.kids(then);
            if !rest.is_empty()
                && (els.is_some()
                    || !yes
                        .last()
                        .is_some_and(|&n| matches!(nodes.get(n), Node::Return { .. })))
            {
                break;
            }
            stmts = if variant == target {
                yes
            } else if let Some(no) = els {
                nodes.kids(no)
            } else {
                rest
            };
        }
        Arm::Body(stmts)
    }

    pub(super) fn definition(
        &self,
        head: &str,
        params: Kids,
        args: &[String],
        body: NodeId,
    ) -> Code {
        if let Some(clauses) = self
            .clauses(head, params, args, body)
            .or_else(|| self.boolean_clauses(head, params, args, body))
        {
            return clauses;
        }
        Ok(format!(
            "{head}({}) do\n{}\nend",
            args.join(", "),
            self.body(body)?
        ))
    }

    pub(crate) fn required_params(&self, params: Kids) -> Option<Vec<DeclId>> {
        let p = self.p;
        let nodes = &p.nodes;
        nodes
            .list(params)
            .iter()
            .map(|&n| match nodes.get(n) {
                Node::Param { decl } if !p.decls.get(decl).facts.contains(Facts::OPTIONAL) => {
                    Some(decl)
                }
                _ => None,
            })
            .collect()
    }

    // Split only whole decisions. Each interior node tests a new, required
    // Boolean parameter, and each leaf returns without any shared suffix.
    // Callback calls stay inside the selected leaf.
    fn boolean_clauses(
        &self,
        head: &str,
        params: Kids,
        args: &[String],
        body: NodeId,
    ) -> Option<Code> {
        let p = self.p;
        let n = &p.nodes;
        if self.threaded || args.len() != n.list(params).len() {
            return None;
        }
        let [first] = n.kids(body) else { return None };
        if !matches!(n.get(*first), Node::If { .. }) {
            return None;
        }
        let params = self.required_params(params)?;
        let mut pending = vec![(body, vec![None; params.len()])];
        let mut leaves = vec![];
        while let Some((block, mut flags)) = pending.pop() {
            let [stmt] = n.kids(block) else { return None };
            match n.get(*stmt) {
                Node::If {
                    cond,
                    then,
                    els: Some(other),
                } => {
                    let (test, positive) = match n.get(cond) {
                        Node::Op { op, args, .. } if op.info()?.name == "Boolean.not" => {
                            let [arg] = n.list(args) else { return None };
                            (*arg, false)
                        }
                        _ => (cond, true),
                    };
                    let Node::Local { local } = n.get(test) else {
                        return None;
                    };
                    let index = params.iter().position(|&param| param == local)?;
                    if n.ty(test) != temper_tmpl::TypeId::BOOLEAN || flags[index].is_some() {
                        return None;
                    }
                    flags[index] = Some(!positive);
                    pending.push((other, flags.clone()));
                    flags[index] = Some(positive);
                    pending.push((then, flags));
                }
                Node::Return { value: Some(_) } => leaves.push((*stmt, flags)),
                _ => return None,
            }
        }
        // Keep a single if expression for a two-way choice.
        if leaves.len() < 3 {
            return None;
        }
        let definitions = leaves
            .into_iter()
            .map(|(stmt, flags)| {
                let mut used = std::collections::HashSet::new();
                walk(p, stmt, &mut |id| {
                    if let Node::Local { local } = n.get(id) {
                        used.insert(local);
                    }
                });
                let inputs = params
                    .iter()
                    .zip(args)
                    .zip(flags)
                    .map(|((param, name), flag)| match (flag, used.contains(param)) {
                        (Some(value), true) => format!("{value} = {name}"),
                        (Some(value), false) => value.to_string(),
                        (None, true) => name.clone(),
                        (None, false) => "_".to_owned(),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let code = self.statements(&[stmt], false)?;
                Ok(format!("{head}({inputs}) do\n{code}\nend"))
            })
            .collect::<Result<Vec<_>, String>>();
        Some(definitions.map(|defs| defs.join("\n\n")))
    }

    fn sealed_dispatch(&self, params: Kids, body: NodeId) -> Option<SealedDispatch<'_>> {
        let p = self.p;
        let nodes = &p.nodes;
        let mut stmts = nodes.kids(body);
        // A tail 'when' can introduce a single enclosing block.
        while let [one] = stmts
            && matches!(nodes.get(*one), Node::Block { .. })
        {
            stmts = nodes.kids(*one);
        }
        let (param, target) = self.test(*stmts.first()?)?;
        let tag = nominal_decl(p, p.decls.get(param).ty)?;
        if !p.decls.get(tag).facts.contains(Facts::SEALED) || !p.decls.type_params(tag).is_empty() {
            return None;
        }
        let params = self.required_params(params)?;
        if !params.contains(&param) {
            return None;
        }
        let variants = self
            .current
            .items
            .iter()
            .filter_map(|&n| match nodes.get(n) {
                Node::Class { decl, .. } if self.implements(decl, tag) => Some(decl),
                _ => None,
            })
            .collect::<Vec<_>>();
        if !variants.contains(&target) {
            return None;
        }
        let arms = variants
            .iter()
            .map(|&variant| self.select(stmts, param, variant))
            .collect::<Vec<_>>();
        if arms
            .iter()
            .any(|arm| matches!(arm, Arm::Body(body) if *body == stmts))
        {
            return None;
        }
        Some(SealedDispatch {
            subject: param,
            params,
            arms: variants.into_iter().zip(arms).collect(),
        })
    }

    // At a native boundary the variant already exists as a host pattern.
    // Erase it only when each leaf consists of a single nullary action call.
    pub(crate) fn sealed_actions(
        &self,
        params: Kids,
        body: NodeId,
    ) -> Option<Vec<(DeclId, usize)>> {
        let dispatch = self.sealed_dispatch(params, body)?;
        let (&first, actions) = dispatch.params.split_first()?;
        if dispatch.subject != first {
            return None;
        }
        let n = &self.p.nodes;
        dispatch
            .arms
            .into_iter()
            .map(|(variant, arm)| {
                let Arm::Body([stmt]) = arm else { return None };
                let Node::Return { value: Some(call) } = n.get(*stmt) else {
                    return None;
                };
                let Node::CallValue {
                    callee,
                    args,
                    may_bubble: false,
                } = n.get(call)
                else {
                    return None;
                };
                let Node::Local { local } = n.get(callee) else {
                    return None;
                };
                if !n.list(args).is_empty() {
                    return None;
                }
                Some((variant, actions.iter().position(|&action| action == local)?))
            })
            .collect()
    }

    fn clauses(&self, head: &str, params: Kids, args: &[String], body: NodeId) -> Option<Code> {
        let p = self.p;
        let nodes = &p.nodes;
        let SealedDispatch {
            subject: param,
            params,
            arms,
        } = self.sealed_dispatch(params, body)?;
        let defs = arms
            .into_iter()
            .map(|(variant, arm)| {
                let mut inputs = args.to_vec();
                let offset = inputs.len() - params.len();
                let mut receiver = false;
                let mut used = std::collections::HashSet::new();
                let code = match arm {
                    Arm::Predicate(value) => indent(&self.result(&value.to_string())),
                    Arm::Body(stmts) => {
                        for &stmt in stmts {
                            walk(p, stmt, &mut |n| match nodes.get(n) {
                                Node::Local { local } => {
                                    used.insert(local);
                                }
                                Node::This {} => receiver = true,
                                _ => {}
                            });
                        }
                        self.statements(stmts, false)?
                    }
                };
                // The optional heap and receiver precede source parameters.
                if offset > usize::from(self.threaded) && !receiver {
                    inputs[offset - 1] = "%__MODULE__{}".into();
                }
                for (arg, &decl) in inputs[offset..].iter_mut().zip(&params) {
                    if decl == param {
                        let name = self.module_name(variant);
                        // Struct expansion requires a previously compiled module.
                        let mut pattern = if self.modules.borrow().defined.contains(&variant) {
                            format!("%{name}{{}}")
                        } else {
                            format!("%{{__struct__: {name}}}")
                        };
                        if used.contains(&decl) {
                            pattern.push_str(&format!(" = {arg}"));
                        }
                        *arg = pattern;
                    } else if !used.contains(&decl) {
                        *arg = "_".into();
                    }
                }
                Ok(format!("{head}({}) do\n{code}\nend", inputs.join(", ")))
            })
            .collect::<Result<Vec<_>, String>>();
        Some(defs.map(|defs| defs.join("\n\n")))
    }
}

impl Generator<'_> {
    // Match an entire two-key dispatch. The callback must be invoked
    // once on a hit, and neither path may perform additional work.
    pub(crate) fn literal_dispatch(&self, params: Kids, body: NodeId) -> Option<(&str, &str)> {
        use Node::*;
        let n = &self.p.nodes;
        let ([first, second, callback, fallback], [stmt]) = (n.list(params), n.kids(body)) else {
            return None;
        };
        let If {
            cond,
            then,
            els: Some(other),
        } = n.get(*stmt)
        else {
            return None;
        };
        let And { left, right } = n.get(cond) else {
            return None;
        };
        let param = |id| match n.get(id) {
            Param { decl } if !self.p.decls.get(decl).facts.contains(Facts::OPTIONAL) => Some(decl),
            _ => None,
        };
        let literal = |test, expected| {
            let Op { op, args, .. } = n.get(test) else {
                return None;
            };
            let [receiver, value] = n.list(args) else {
                return None;
            };
            let (Local { local }, StringLit { value }) = (n.get(*receiver), n.get(*value)) else {
                return None;
            };
            (op.info()?.name == "String.eq" && local == param(expected)?)
                .then(|| self.p.strings.get(value))
        };
        let returned = |block| {
            let [stmt] = n.kids(block) else { return None };
            match n.get(*stmt) {
                Return { value } => value,
                _ => None,
            }
        };
        let CallValue {
            callee,
            args,
            may_bubble: false,
        } = n.get(returned(then)?)
        else {
            return None;
        };
        let (Local { local: on_match }, Local { local: miss }) =
            (n.get(callee), n.get(returned(other)?))
        else {
            return None;
        };
        if on_match != param(*callback)? || !n.list(args).is_empty() || miss != param(*fallback)? {
            return None;
        }
        Some((literal(left, *first)?, literal(right, *second)?))
    }

    // A sequence of single-return guards can share a lazy cond with
    // the final if/else. Never move work out of a test or a branch.
    pub(super) fn predicate_chain<'a>(&'a self, mut stmts: &'a [NodeId]) -> Option<String> {
        use Node::*;
        let n = &self.p.nodes;
        let guards = stmts.len() > 1;
        let simple = |id| matches!(n.get(id), Local { .. }) || self.scalar_literal(id);
        let returned = |id| match n.get(id) {
            // Widening a local or literal to nullable changes only its type.
            // Keep calls and other work subject to their usual branch checks.
            Return {
                value: Some(result),
            } if simple(result)
                || matches!(n.get(result), AsNullable { value } if simple(value)) =>
            {
                self.render(result, &mut vec![]).ok()
            }
            // An ordinary callback can stay in the selected arm. Isolate
            // speculative bindings from later arms and the fallback path.
            Return {
                value: Some(result),
            } if matches!(n.get(result),
                CallValue { callee, may_bubble: false, .. } if matches!(n.get(callee), Local {..})) =>
            {
                let scope = Generator {
                    cse: &Default::default(),
                    ..*self
                };
                let mut lines = vec![];
                let value = scope.render(result, &mut lines).ok()?;
                lines.is_empty().then_some(value)
            }
            _ => None,
        };
        let mut clauses = vec![];
        while let [stmt, rest @ ..] = stmts {
            let If { cond, then, els } = n.get(*stmt) else {
                break;
            };
            let [yes] = n.kids(then) else { return None };
            stmts = match els {
                Some(other) if rest.is_empty() => n.kids(other),
                Some(other) if !n.kids(other).is_empty() => return None,
                _ => rest,
            };
            match n.get(cond) {
                CallValue {
                    callee,
                    args,
                    may_bubble: false,
                } if matches!(n.get(callee), Local { .. })
                    && n.list(args).iter().all(|&id| simple(id)) => {}
                // Nested tests on flags also preserve order under cond.
                // Leave equality chains for the membership optimization.
                _ if self.flag_condition(cond) || (guards && self.simple_condition(cond)) => {}
                _ => return None,
            }
            let mut lines = vec![];
            let test = self.render(cond, &mut lines).ok()?;
            if !lines.is_empty() {
                return None;
            }
            clauses.push(format!("{test} -> {}", returned(*yes)?));
        }
        let [fallback] = stmts else { return None };
        if clauses.len() < 2 {
            return None;
        }
        clauses.push(format!("true -> {}", returned(*fallback)?));
        Some(format!("cond do\n{}\nend", indent(&clauses.join("\n"))))
    }

    // Match only the equality forms rendered by strict_equality. A prefix
    // test can read either operand from the loop, but neither may run code.
    fn local_prefix_test(&self, id: NodeId) -> bool {
        use Node::*;
        let n = &self.p.nodes;
        let (left, right) = match n.get(id) {
            Identical { left, right } | EqNullable { left, right, .. } => (left, right),
            CallMethod {
                method,
                receiver,
                args,
                ..
            } if self.qname(method) == "core.type StringIndexOption.eq()" => {
                let [other] = n.list(args) else { return false };
                (receiver, *other)
            }
            _ => return false,
        };
        let Some((text, needle)) = self.prefix_search(left, right) else {
            return false;
        };
        [text, needle]
            .iter()
            .all(|&value| matches!(n.get(value), Local { .. } | StringLit { .. }))
    }

    fn flag_condition(&self, id: NodeId) -> bool {
        match self.p.nodes.get(id) {
            Node::Local { .. } => self.p.nodes.ty(id) == temper_tmpl::TypeId::BOOLEAN,
            Node::Or { left, right } | Node::And { left, right } => {
                self.flag_condition(left) && self.flag_condition(right)
            }
            _ => false,
        }
    }

    pub(super) fn simple_condition(&self, id: NodeId) -> bool {
        use Node::*;
        let n = &self.p.nodes;
        match n.get(id) {
            Local { .. } => true,
            Or { left, right } | And { left, right } => {
                self.simple_condition(left) && self.simple_condition(right)
            }
            Op { args, .. } => n.list(args).iter().all(|&arg| self.simple_condition(arg)),
            _ => self.scalar_literal(id) || self.local_prefix_test(id),
        }
    }

    // Temper lowers a tail-position disjunction to a chain of returning
    // branches. Elixir's in/2 uses strict equality. Only a local read may
    // be collapsed, and the alternatives must be side-effect-free literals.
    pub(super) fn membership(&self, stmt: NodeId) -> Option<String> {
        if let Some((subject, needles)) = self.search_literals(stmt) {
            let patterns = needles
                .into_iter()
                .map(super::string)
                .collect::<Vec<_>>()
                .join(", ");
            return Some(self.result(&format!(
                "(:binary.match({}, [{patterns}]) != :nomatch)",
                self.names.get(subject)
            )));
        }
        let (subject, literals) = self.membership_literals(stmt)?;
        let choices = literals
            .into_iter()
            .map(|id| self.render(id, &mut vec![]).ok())
            .collect::<Option<Vec<_>>>()?;
        Some(self.result(&format!(
            "{} in [{}]",
            self.names.get(subject),
            choices.join(", ")
        )))
    }

    pub(crate) fn membership_literals(&self, stmt: NodeId) -> Option<(DeclId, Vec<NodeId>)> {
        self.local_disjunction(stmt, |test| {
            let Node::Op { op, args, .. } = self.p.nodes.get(test) else {
                return None;
            };
            let [left, right] = self.p.nodes.list(args) else {
                return None;
            };
            (matches!(op.info()?.name, "Int32.eq" | "Int64.eq" | "String.eq")
                && self.scalar_literal(*right))
            .then_some((*left, *right))
        })
    }

    pub(crate) fn search_literals(&self, stmt: NodeId) -> Option<(DeclId, Vec<&str>)> {
        self.local_disjunction(stmt, |test| self.literal_search(test))
    }

    // Only combine tests on the same local. Every true arm must
    // immediately return true, with no skipped statements or calls.
    fn local_disjunction<T>(
        &self,
        mut stmt: NodeId,
        extract: impl Fn(NodeId) -> Option<(NodeId, T)>,
    ) -> Option<(DeclId, Vec<T>)> {
        use Node::*;
        let nodes = &self.p.nodes;
        let single = |block| match nodes.kids(block) {
            [one] => Some(*one),
            _ => None,
        };
        let mut subject = None;
        let mut choices = vec![];
        loop {
            let (test, next) = match nodes.get(stmt) {
                If {
                    cond,
                    then,
                    els: Some(other),
                } => {
                    let Return { value: Some(yes) } = nodes.get(single(then)?) else {
                        return None;
                    };
                    if !matches!(nodes.get(yes), BoolLit { value: true }) {
                        return None;
                    }
                    (cond, Some(single(other)?))
                }
                Return { value: Some(test) } => (test, None),
                _ => return None,
            };
            let (receiver, choice) = extract(test)?;
            let Local { local } = nodes.get(receiver) else {
                return None;
            };
            if subject.is_some_and(|d| d != local) {
                return None;
            }
            subject = Some(local);
            choices.push(choice);
            let Some(rest) = next else { break };
            stmt = rest;
        }
        Some((subject?, choices))
    }
}
