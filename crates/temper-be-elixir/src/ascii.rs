//! Recognize a lockstep scalar comparison that folds only ASCII a..z.
//! An ASCII target cannot match a non-ASCII scalar or malformed byte.
//! Bounding the target also bounds the temporary produced by String.upcase.
use super::{DeclId, Generator, Kids, Node, NodeId};
use temper_tmpl::{TypeId, analysis::walk};

impl Generator<'_> {
    pub(super) fn ascii_comparison(&self, decl: DeclId, params: Kids, body: NodeId) -> bool {
        if self.ascii_loop(params, body).is_none() {
            return false;
        }
        let n = &self.p.nodes;
        let bounded_ascii = |id| match n.get(id) {
            Node::StringLit { value } => {
                let text = self.p.strings.get(value);
                text.len() <= 64 && text.is_ascii()
            }
            _ => false,
        };
        let mut direct = false;
        let mut safe = true;
        for root in self.p.modules[0].roots() {
            walk(self.p, root, &mut |id| match n.get(id) {
                Node::FunctionRef { target } if target == decl => safe = false,
                Node::CallFunction { callee, args, .. } if callee == decl => {
                    direct = true;
                    safe &= matches!(n.list(args), [_, pattern] if bounded_ascii(*pattern));
                }
                _ => {}
            });
        }
        direct && safe
    }

    fn ascii_loop(&self, params: Kids, body: NodeId) -> Option<()> {
        use Node::*;
        let n = &self.p.nodes;
        let [a, b] = n.list(params) else { return None };
        let param = |id| match n.get(id) {
            Param { decl } if self.p.decls.get(decl).ty == TypeId::STRING => Some(decl),
            _ => None,
        };
        let (text, target) = (param(*a)?, param(*b)?);
        let [i, j, flag, loop_id, result] = n.kids(body) else {
            return None;
        };
        let binding = |id| match n.get(id) {
            Let {
                local,
                init: Some(value),
            } => Some((local, value)),
            _ => None,
        };
        let start = |id| {
            let (index, init) = binding(id)?;
            matches!(n.get(init), GetStatic { target } if self.qname(target) == "core.type String.begin").then_some(index)
        };
        let (i, j) = (start(*i)?, start(*j)?);
        let (flag, init) = binding(*flag)?;
        let BoolLit { value: true } = n.get(init) else {
            return None;
        };
        let While { cond, body, .. } = n.get(*loop_id) else {
            return None;
        };
        let local = |id, decl| matches!(n.get(id), Local {local} if local == decl);
        let call = |id, name: &str, s, index| {
            matches!(n.get(id), CallMethod {receiver, method, args, ..}
                if self.qname(method) == name && local(receiver, s)
                && matches!(n.list(args), [arg] if local(*arg, index)))
        };
        let has = |id, s, index| call(id, "core.type String.hasIndex()", s, index);
        let and = |id| match n.get(id) {
            And { left, right } => Some((left, right)),
            _ => None,
        };
        let (active, bounds) = and(cond)?;
        let (limit, available) = and(bounds)?;
        if !local(active, flag) || !has(limit, target, j) || !has(available, text, i) {
            return None;
        }
        let [read, fold, compare, advance_i, advance_j] = n.kids(body) else {
            return None;
        };
        let (code, get) = binding(*read)?;
        let (upper, conversion) = binding(*fold)?;
        let IfValue { cond, then, els } = n.get(conversion) else {
            return None;
        };
        let binary = |id, name: &str| {
            let Op { op, args, .. } = n.get(id) else {
                return None;
            };
            let [left, right] = n.list(args) else {
                return None;
            };
            (op.info()?.name == name).then_some((*left, *right))
        };
        let check = |id, op, k| {
            matches!(binary(id, op), Some((left, right))
            if local(left, code) && matches!(n.get(right), Int32Lit {value} if value == k))
        };
        let (lower, higher) = and(cond)?;
        if !call(get, "core.type String.get()", text, i)
            || !check(lower, "Int32.ge", 97)
            || !check(higher, "Int32.le", 122)
            || !check(then, "Int32.sub", 32)
            || !local(els, code)
        {
            return None;
        }
        let assignment = |id, expected| match n.get(id) {
            Assign { local, value } if local == expected => Some(value),
            _ => None,
        };
        let (left, right) = binary(assignment(*compare, flag)?, "Int32.eq")?;
        if !local(left, upper)
            || !call(right, "core.type String.get()", target, j)
            || !call(
                assignment(*advance_i, i)?,
                "core.type String.next()",
                text,
                i,
            )
            || !call(
                assignment(*advance_j, j)?,
                "core.type String.next()",
                target,
                j,
            )
        {
            return None;
        }

        // Both strings must end together, and a mismatch must stay false.
        let single = |block| match n.kids(block) {
            [stmt] => Some(*stmt),
            _ => None,
        };
        let returned = |stmt| match n.get(stmt) {
            Return { value } => value,
            _ => None,
        };
        let guard = |stmt| {
            let If {
                cond,
                then,
                els: Some(other),
            } = n.get(stmt)
            else {
                return None;
            };
            matches!(n.get(returned(single(other)?)?), BoolLit { value: false })
                .then_some((cond, single(then)?))
        };
        let exhausted = |id, s, index| {
            matches!(n.get(id), Op { op, args, .. }
            if op.info().is_some_and(|info| info.name == "Boolean.not")
            && matches!(n.list(args), [test] if has(*test, s, index)))
        };
        let (ok, next) = guard(*result)?;
        let (end_target, last) = guard(next)?;
        (local(ok, flag) && exhausted(end_target, target, j) && exhausted(returned(last)?, text, i))
            .then_some(())
    }
}
