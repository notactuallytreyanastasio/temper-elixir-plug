//! Specialize single adapter calls. For body reads the adapter chooses
//! whether to resume, so no connection update occurs on the error path.
use crate::translate::Generator;
use temper_tmpl::{DeclId, Kids, Node, NodeId, Signature, TypeData, TypeId};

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
        let Some(signature) = temper_tmpl::analysis::fun_signature(self.p, *query) else {
            return false;
        };
        types.iter().all(|&p| self.p.decls.supers(p).is_empty())
            && opaque(*state, *s)
            && opaque(sig.result, *r)
            && self.p.types.signature(signature).is_some_and(|q| {
                !q.bubbles
                    && !q.optional.iter().any(|&opt| opt)
                    && q.params == [*state]
                    && q.result == sig.result
            })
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
        let required = |f: &Signature<'_>| !f.bubbles && !f.optional.iter().any(|&opt| opt);
        let callback = |ty, args: &[TypeId], result| {
            types
                .signature(ty)
                .is_some_and(|f| required(&f) && f.params == args && f.result == result)
        };
        let Some(adapter) = types.signature(*invoke) else {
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
            && callback(*advance, &[*conn, *state], *conn)
            && required(&adapter)
            && adapter.result == sig.result
            && matches!(adapter.params, [input, args @ .., update] if input == state && args == inputs
                && callback(*update,&[*state],*conn))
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

pub(super) const READER: &str = r#"def read_body(%Plug.Conn{adapter: {adapter, state}} = conn, opts \\ []) do
  case adapter.read_req_body(state, opts) do
    {tag, data, next} when tag in [:ok, :more] ->
      {tag, data, %{conn | adapter: {adapter, next}}}

    {:error, _} = error ->
      error
  end
end"#;

pub(super) const UPGRADE: &str = r#"def upgrade_adapter(%Plug.Conn{adapter: {adapter, payload}, state: state} = conn, protocol, args)
    when state in @unsent do
  case adapter.upgrade(payload, protocol, args) do
    {:ok, next} ->
      %{conn | adapter: {adapter, next}, state: :upgraded}

    {:error, :not_supported} ->
      raise ArgumentError, "upgrade to #{protocol} not supported by #{inspect(adapter)}"
  end
end

def upgrade_adapter(_, _, _), do: raise(Plug.Conn.AlreadySentError)"#;
