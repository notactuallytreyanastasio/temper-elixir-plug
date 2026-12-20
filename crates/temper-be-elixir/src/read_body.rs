//! Specialize single adapter calls. For body reads the adapter chooses
//! whether to resume, so no connection update occurs on the error path.
use crate::translate::Generator;
use temper_tmpl::{DeclId, Kids, Node, NodeId, Signature, TypeData, TypeId};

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
            && self.p.types.signature(*query).is_some_and(|q| {
                !q.bubbles
                    && !q.optional.iter().any(|&opt| opt)
                    && q.params == [*state]
                    && q.result == sig.result
            })
            && matches!(n.get(callee), Local{local} if local == function)
            && matches!(n.list(args), [arg] if matches!(n.get(*arg), Local{local} if local == payload))
    }

    pub(super) fn reader_signature(&self, params: &[DeclId], sig: &Signature<'_>) -> bool {
        let ([c, s, o, r], [conn, state, opts, read, advance]) = (params, sig.params) else {
            return false;
        };
        let types = &self.p.types;
        let opaque = |ty, p| matches!(types.get(ty), TypeData::TypeParam {decl} if decl == p);
        let required = |f: &Signature<'_>| !f.bubbles && !f.optional.iter().any(|&opt| opt);
        let callback = |ty, args: &[TypeId], result| {
            types
                .signature(ty)
                .is_some_and(|f| required(&f) && f.params == args && f.result == result)
        };
        let Some(reader) = types.signature(*read) else {
            return false;
        };
        params.iter().all(|&p| self.p.decls.supers(p).is_empty())
            && opaque(*conn, *c)
            && opaque(*state, *s)
            && opaque(*opts, *o)
            && opaque(sig.result, *r)
            && callback(*advance, &[*conn, *state], *conn)
            && required(&reader)
            && reader.result == sig.result
            && matches!(reader.params, [input, options, update] if input == state && options == opts
                && callback(*update,&[*state],*conn))
    }

    // Match the complete pair of calls, not just their signatures. Only
    // the reader receives the closure and the new state must come from it.
    pub(super) fn forwards_read_state(&self, params: Kids, body: NodeId) -> Option<()> {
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
        let ([conn, state, options, read, advance], [init, ret]) = (n.list(params), n.kids(body))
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
        (call(*resume, param(*advance)?, &[param(*conn)?, param(*next)?])
            && call(
                *ret,
                param(*read)?,
                &[param(*state)?, param(*options)?, update],
            ))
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
