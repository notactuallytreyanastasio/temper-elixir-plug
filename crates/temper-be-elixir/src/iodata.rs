//! Specialize the host's four iodata callbacks to disjoint BEAM patterns.
//! Never translate the binary tail to a Temper string or demand a proper list.
use super::ChunkPolicy;
use crate::translate::Generator;
use temper_tmpl::{DeclId, Module, Node::*, NodeId, Nodes, TypeData, TypeId};

fn branch(n: &Nodes, body: NodeId) -> Option<(NodeId, NodeId, NodeId)> {
    let [stmt] = n.kids(body) else { return None };
    let If {
        cond,
        then,
        els: Some(other),
    } = n.get(*stmt)
    else {
        return None;
    };
    Some((cond, then, other))
}

fn result(n: &Nodes, body: NodeId) -> Option<NodeId> {
    let [stmt] = n.kids(body) else { return None };
    let Return { value } = n.get(*stmt) else {
        return None;
    };
    value
}

fn reads(n: &Nodes, id: NodeId, decl: DeclId) -> bool {
    matches!(n.get(id), Local { local } if local == decl)
}

fn applies(n: &Nodes, id: NodeId, callback: DeclId, data: DeclId) -> bool {
    let CallValue {
        callee,
        args,
        may_bubble: false,
    } = n.get(id)
    else {
        return false;
    };
    reads(n, callee, callback) && matches!(n.list(args), [arg] if reads(n, *arg, data))
}

// Only substitute the native write when it consumes the original data
// exactly once on the nonempty path. The empty path must return unchanged.
fn lazy_write(n: &Nodes, params: &[DeclId], body: NodeId) -> Option<()> {
    let [data, empty, unchanged, write] = *params else {
        return None;
    };
    let (flag, yes, no) = branch(n, body)?;
    (reads(n, flag, empty)
        && reads(n, result(n, yes)?, unchanged)
        && applies(n, result(n, no)?, write, data))
    .then_some(())
}

const EMPTY: &str = "defp empty_iodata?([]), do: true\ndefp empty_iodata?(\"\"), do: true";
const CONS: &str =
    "defp empty_iodata?([head | rest]), do: empty_iodata?(head) and empty_iodata?(rest)";
const OTHER: &str = "defp empty_iodata?(_), do: false";

fn traversal(n: &Nodes, decl: DeclId, params: &[DeclId], body: NodeId) -> Option<String> {
    let [data, empty, cons, first, rest] = *params else {
        return None;
    };
    // Each recursive call must forward all four capabilities unchanged.
    let child = |id, projection| {
        let CallFunction {
            callee,
            args,
            may_bubble: false,
            ..
        } = n.get(id)
        else {
            return false;
        };
        let [item, callbacks @ ..] = n.list(args) else {
            return false;
        };
        callee == decl
            && applies(n, *item, projection, data)
            && callbacks.len() == 4
            && callbacks
                .iter()
                .zip(&params[1..])
                .all(|(&arg, &param)| reads(n, arg, param))
    };
    let (a, hit, next) = branch(n, body)?;
    let (b, other, miss) = branch(n, next)?;
    let (base, pair, clauses) = if applies(n, a, empty, data) && applies(n, b, cons, data) {
        (hit, other, [EMPTY, CONS, OTHER])
    } else if applies(n, a, cons, data) && applies(n, b, empty, data) {
        (other, hit, [CONS, EMPTY, OTHER])
    } else {
        return None;
    };
    if !matches!(n.get(result(n, base)?), BoolLit { value: true })
        || !matches!(n.get(result(n, miss)?), BoolLit { value: false })
    {
        return None;
    }
    // The frontend lowers tail-position && to a branch returning false
    // when the first recursive call fails.
    let (left, pass, fail) = branch(n, pair)?;
    (child(left, first)
        && child(result(n, pass)?, rest)
        && matches!(n.get(result(n, fail)?), BoolLit { value: false }))
    .then(|| clauses.join("\n"))
}

impl Generator<'_> {
    // Preserve the original reply term on failure and decode only the
    // three shapes in the adapter contract. No catch-all for malformed replies.
    pub(super) fn chunk_replies(
        &self,
        m: &Module,
        reply: Option<&super::ChunkReply>,
    ) -> Result<String, String> {
        const KEEP: &str = ":ok -> {:ok, conn}";
        const UPDATE: &str =
            "{:ok, body, next} -> {:ok, %{conn | adapter: {adapter, next}, resp_body: body}}";
        const FAIL: &str = "{:error, _} = error -> error";
        let Some(reply) = reply else {
            return Ok([KEEP, FAIL, UPDATE].join("\n      "));
        };
        let (decl, params, body, sig) = self.exported_binding(m, &reply.function)?;
        if !matches!((self.p.decls.type_params(decl), sig.params),
            ([r], [_, keep, advance, fail])
            if self.p.decls.supers(*r).is_empty()
            && matches!(self.p.types.get(sig.result), TypeData::TypeParam { decl } if decl == *r)
            && [*keep, *advance, *fail].iter().all(|&ty| self.matches_callback(ty, &[], sig.result)))
        {
            return Err("expected a generic chunk reply with three lazy actions".into());
        }
        let cases = self
            .sealed_actions(params, body)
            .ok_or("expected a sealed chunk reply invoking one action per variant")?;
        let names = [&reply.accepted, &reply.updated, &reply.failed];
        let mut used = [false; 3];
        let mut clauses = Vec::new();
        for (variant, action) in cases {
            if self.p.name(variant) != names[action] || used[action] {
                return Err("chunk reply variant does not match its adapter action".into());
            }
            used[action] = true;
            clauses.push([KEEP, UPDATE, FAIL][action]);
        }
        if !used.iter().all(|&seen| seen) {
            return Err("expected all three chunk reply variants".into());
        }
        Ok(clauses.join("\n      "))
    }

    pub(super) fn chunk_traversal(
        &self,
        m: &Module,
        policy: Option<&ChunkPolicy>,
    ) -> Result<String, String> {
        let Some(policy) = policy else {
            // Legacy manifests use the original traversal and dispatch.
            return Ok([EMPTY, CONS, OTHER].join("\n"));
        };
        let opaque = |ty, param| {
            self.p.decls.supers(param).is_empty()
                && matches!(self.p.types.get(ty), TypeData::TypeParam { decl } if decl == param)
        };
        let (send, params, body, sig) = self.exported_binding(m, &policy.send)?;
        if !matches!((self.p.decls.type_params(send), sig.params),
            ([d,r], [data, TypeId::BOOLEAN, unchanged, write])
            if opaque(*data,*d) && opaque(sig.result,*r) && *unchanged == sig.result
            && self.matches_callback(*write, &[*data], sig.result))
        {
            return Err("expected a generic chunk sender with opaque data and reply".into());
        }
        self.required_params(params)
            .and_then(|args| lazy_write(&self.p.nodes, &args, body))
            .ok_or("expected a lazy chunk write forwarding the original data")?;

        let (walk, params, body, sig) = self.exported_binding(m, &policy.empty)?;
        if !matches!((self.p.decls.type_params(walk), sig.params),
            ([d], [data, empty, cons, first, rest])
            if opaque(*data,*d) && sig.result == TypeId::BOOLEAN
            && [*empty,*cons].iter().all(|&ty| self.matches_callback(ty, &[*data], TypeId::BOOLEAN))
            && [*first,*rest].iter().all(|&ty| self.matches_callback(ty, &[*data], *data)))
        {
            return Err(
                "expected a generic iodata predicate with two tests and two projections".into(),
            );
        }
        self.required_params(params)
            .and_then(|args| traversal(&self.p.nodes, walk, &args, body))
            .ok_or_else(|| "expected head-first short-circuit iodata traversal".into())
    }
}
