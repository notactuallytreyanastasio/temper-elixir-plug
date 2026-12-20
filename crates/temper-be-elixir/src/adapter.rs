//! Specialize single adapter calls. For body reads the adapter chooses
//! whether to resume, so no connection update occurs on the error path.
use crate::translate::Generator;
use temper_tmpl::{DeclId, Kids, Module, Node, NodeId, Signature, TypeData};

pub(super) enum Operation {
    Read,
    Upgrade,
}

impl Generator<'_> {
    pub(super) fn forwards_query(
        &self,
        types: &[DeclId],
        sig: &Signature<'_>,
        params: Kids,
        body: NodeId,
    ) -> bool {
        use Node::*;
        let n = &self.p.nodes;
        let ([s, r], [state, query], [input, callback], [ret]) =
            (types, sig.params, n.list(params), n.kids(body))
        else {
            return false;
        };
        let opaque =
            |ty, p| matches!(self.p.types.get(ty), TypeData::TypeParam {decl} if decl == p);
        let (Param { decl: payload }, Param { decl: function }, Return { value: Some(expr) }) =
            (n.get(*input), n.get(*callback), n.get(*ret))
        else {
            return false;
        };
        let CallValue {
            callee,
            args,
            may_bubble: false,
        } = n.get(expr)
        else {
            return false;
        };
        types.iter().all(|&p| self.p.decls.supers(p).is_empty())
            && opaque(*state, *s)
            && opaque(sig.result, *r)
            && self.matches_callback(*query, &[*state], sig.result)
            && matches!(n.get(callee), Local{local} if local == function)
            && matches!(n.list(args), [arg] if matches!(n.get(*arg), Local{local} if local == payload))
    }

    // The operation decides how many inputs are forwarded after the
    // payload and whether its result is opaque or the updated connection.
    pub(super) fn adapter_signature(
        &self,
        params: &[DeclId],
        sig: &Signature<'_>,
        operation: Operation,
    ) -> bool {
        let ([c, s, rest @ ..], [conn, state, inputs @ .., invoke, advance]) = (params, sig.params)
        else {
            return false;
        };
        let types = &self.p.types;
        let opaque = |ty, p| matches!(types.get(ty), TypeData::TypeParam {decl} if decl == p);
        let input_types = match (operation, rest) {
            (Operation::Read, [opts, result]) if opaque(sig.result, *result) => {
                std::slice::from_ref(opts)
            }
            (Operation::Upgrade, [_, _]) if sig.result == *conn => rest,
            _ => return false,
        };
        let Some(adapter) = self.host_callback(*invoke) else {
            return false;
        };
        params.iter().all(|&p| self.p.decls.supers(p).is_empty())
            && opaque(*conn, *c)
            && opaque(*state, *s)
            && inputs.len() == input_types.len()
            && inputs
                .iter()
                .zip(input_types)
                .all(|(&ty, &decl)| opaque(ty, decl))
            && self.matches_callback(*advance, &[*conn, *state], *conn)
            && adapter.result == sig.result
            && matches!(adapter.params, [input, args @ .., update] if input == state && args == inputs
                && self.matches_callback(*update,&[*state],*conn))
    }

    // Match the complete pair of calls, not just their signatures. Only
    // the adapter receives the closure and the new state must come from it.
    pub(super) fn forwards_adapter_state(&self, params: Kids, body: NodeId) -> Option<()> {
        use Node::*;
        let n = &self.p.nodes;
        let param = |id| match n.get(id) {
            Param { decl } => Some(decl),
            _ => None,
        };
        let local = |id, expected| matches!(n.get(id),Local{local} if local == expected);
        let call = |id, function, args: &[DeclId]| {
            let Return { value: Some(expr) } = n.get(id) else {
                return false;
            };
            let CallValue {
                callee,
                args: actual,
                may_bubble: false,
            } = n.get(expr)
            else {
                return false;
            };
            local(callee, function)
                && n.list(actual).len() == args.len()
                && n.list(actual)
                    .iter()
                    .zip(args)
                    .all(|(&id, &decl)| local(id, decl))
        };
        let ([conn, inputs @ .., invoke, advance], [init, ret]) = (n.list(params), n.kids(body))
        else {
            return None;
        };
        let Let {
            local: update,
            init: Some(closure),
        } = n.get(*init)
        else {
            return None;
        };
        let FunctionLiteral { params, body, .. } = n.get(closure) else {
            return None;
        };
        let ([next], [resume]) = (n.list(params), n.kids(body)) else {
            return None;
        };
        let mut forwarded = inputs
            .iter()
            .map(|&id| param(id))
            .collect::<Option<Vec<_>>>()?;
        forwarded.push(update);
        (call(*resume, param(*advance)?, &[param(*conn)?, param(*next)?])
            && call(*ret, param(*invoke)?, &forwarded))
        .then_some(())
    }
}

impl Generator<'_> {
    // The manifest names the variants. Only the host supplies executable
    // patterns, with one distinct lazy action for each native reply shape.
    pub(super) fn reply_clauses<'a, const N: usize>(
        &self,
        m: &Module,
        kind: &str,
        function: &str,
        actions: [(&str, &'a str); N],
    ) -> Result<Vec<&'a str>, String> {
        let (decl, params, body, sig) = self.exported_binding(m, function)?;
        if !matches!((self.p.decls.type_params(decl), sig.params),
            ([r], [_, callbacks @ ..])
            if callbacks.len() == N && self.p.decls.supers(*r).is_empty()
            && matches!(self.p.types.get(sig.result), TypeData::TypeParam { decl } if decl == *r)
            && callbacks.iter().all(|&ty| self.matches_callback(ty, &[], sig.result)))
        {
            return Err(format!(
                "expected a generic {kind} reply with {N} lazy actions"
            ));
        }
        let cases = self.sealed_actions(params, body).ok_or_else(|| {
            format!("expected a sealed {kind} reply invoking one action per variant")
        })?;
        let mut used = [false; N];
        let mut clauses = Vec::with_capacity(N);
        for (variant, action) in cases {
            let (name, clause) = actions[action];
            if self.p.name(variant) != name || used[action] {
                return Err(format!(
                    "{kind} reply variant does not match its adapter action"
                ));
            }
            used[action] = true;
            clauses.push(clause);
        }
        if clauses.len() != N {
            return Err(format!("expected all {N} {kind} reply variants"));
        }
        Ok(clauses)
    }

    pub(super) fn adapter_code(
        &self,
        m: &Module,
        op: Operation,
        reply: Option<&super::AdapterReply>,
    ) -> Result<String, String> {
        let (template, advanced, rejected) = match op {
            Operation::Read => (
                READER,
                "{tag, data, next} when tag in [:ok, :more] ->\n      {tag, data, %{conn | adapter: {adapter, next}}}",
                "{:error, _} = error ->\n      error",
            ),
            Operation::Upgrade => (
                UPGRADE,
                "{:ok, next} ->\n      %{conn | adapter: {adapter, next}, state: :upgraded}",
                r#"{:error, :not_supported} ->
      raise ArgumentError, "upgrade to #{protocol} not supported by #{inspect(adapter)}""#,
            ),
        };
        let clauses = if let Some(reply) = reply {
            self.reply_clauses(
                m,
                "adapter",
                &reply.function,
                [(&reply.advanced, advanced), (&reply.rejected, rejected)],
            )?
        } else {
            vec![advanced, rejected]
        };
        Ok(template.replace("REPLY_CLAUSES", &clauses.join("\n\n    ")))
    }
}

const READER: &str = r#"@spec read_body(Plug.Conn.t(), Keyword.t()) ::
        {:ok, binary(), Plug.Conn.t()} | {:more, binary(), Plug.Conn.t()} | {:error, term()}
def read_body(%Plug.Conn{adapter: {adapter, state}} = conn, opts \\ []) do
  case adapter.read_req_body(state, opts) do
    REPLY_CLAUSES
  end
end"#;

const UPGRADE: &str = r#"@spec upgrade_adapter(Plug.Conn.t(), atom(), term()) :: Plug.Conn.t()
def upgrade_adapter(%Plug.Conn{adapter: {adapter, payload}, state: state} = conn, protocol, args)
    when state in @unsent do
  case adapter.upgrade(payload, protocol, args) do
    REPLY_CLAUSES
  end
end

def upgrade_adapter(_, _, _), do: raise(Plug.Conn.AlreadySentError)"#;
