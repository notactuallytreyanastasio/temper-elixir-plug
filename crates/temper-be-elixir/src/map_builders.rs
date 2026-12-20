//! Builders are handles into the same explicit state as classes and lists.
//! Store keys in reverse insertion order so new keys are constant-time
//! prepends. Only materialize forward order for traversal and snapshots.
use super::expressions::Value;
use super::{Code, DeclId, Generator, Node, NodeId, maps::Projection};

const NEW: &str = r#"defp temper_map_new(state, {keys, values}) do
  builder = {:temper_map_builder, make_ref()}
  {builder, Elixir.Map.put(state, builder, {:lists.reverse(keys), values})}
end"#;

const SET: &str = r#"defp temper_map_set(state, builder, key, value) do
  {keys, values} = Elixir.Map.fetch!(state, builder)
  keys = if Elixir.Map.has_key?(values, key), do: keys, else: [key | keys]
  Elixir.Map.replace!(state, builder, {keys, Elixir.Map.put(values, key, value)})
end"#;

const REMOVE: &str = r#"defp temper_map_remove(state, builder, key) do
  {keys, values} = Elixir.Map.fetch!(state, builder)
  case Elixir.Map.fetch(values, key) do
    :error -> throw({:temper_bubble, state})
    {:ok, value} ->
      next = {Elixir.List.delete(keys, key), Elixir.Map.delete(values, key)}
      {value, Elixir.Map.replace!(state, builder, next)}
  end
end"#;

const VIEW: &str = r#"defp temper_map_view(_, {keys, _} = snapshot) when is_list(keys), do: snapshot
defp temper_map_view(state, {:temper_map_builder, _} = builder) do
  {keys, values} = Elixir.Map.fetch!(state, builder)
  {:lists.reverse(keys), values}
end"#;

const TABLE: &str = r#"defp temper_map_table(_, {keys, values}) when is_list(keys), do: values
defp temper_map_table(state, {:temper_map_builder, _} = builder),
  do: elem(Elixir.Map.fetch!(state, builder), 1)"#;

impl Generator<'_> {
    pub(crate) fn map_state_call(&self, id: NodeId, target: DeclId) -> bool {
        match self.p.nodes.get(id) {
            Node::New { .. } => self.qname(target) == "core.type MapBuilder.constructor()",
            Node::CallMethod { receiver, .. } => {
                let name = self.qname(target);
                name.starts_with("core.type MapBuilder.")
                    || name == "core.type Mapped.toMapBuilder()"
                    || (name.starts_with("core.type Mapped.")
                        && !self.core_type(self.p.nodes.ty(receiver), "core.type Map"))
            }
            _ => false,
        }
    }

    pub(super) fn new_map_builder(&self, ordered: &str) -> String {
        self.helpers.borrow_mut().insert(NEW);
        format!("temper_map_new({}, {ordered})", self.heap)
    }

    pub(super) fn map_view(&self, receiver: NodeId, lines: &mut Vec<String>) -> Code {
        let value = self.eval(receiver, lines)?;
        self.helpers.borrow_mut().insert(VIEW);
        Ok(format!("temper_map_view({}, {value})", self.heap))
    }

    pub(super) fn map_method(
        &self,
        id: NodeId,
        name: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let state = self.heap;
        if name == "core.type Mapped.toMapBuilder()" {
            let snapshot = self.ordered_receiver(id, receiver, name, lines)?;
            return Ok(Value::Pair(self.new_map_builder(&snapshot)));
        }
        if let Some(projection) = Projection::of(name) {
            if let [callback] = args
                && let Node::FunctionLiteral { decl, .. } = self.p.nodes.get(*callback)
                && self.effects.needs(decl)
            {
                let snapshot = self.ordered_receiver(id, receiver, name, lines)?;
                let visit = self.inline_callback(*callback)?;
                let (helper, code, result): (_, _, fn(String) -> Value) = match projection {
                    Projection::Each => (
                        "temper_map_visit",
                        include_str!("map_visit.ex"),
                        Value::State,
                    ),
                    Projection::Collect => (
                        "temper_map_transform",
                        include_str!("map_transform.ex"),
                        Value::Pair,
                    ),
                    _ => return Err(self.unsupported(id, name)),
                };
                self.helpers.borrow_mut().insert(code.trim_end());
                return Ok(result(format!("{helper}({snapshot}, {state}, {visit})")));
            }
            let result = self.map_projection(id, receiver, name, projection, args, lines)?;
            return Ok(Value::Ordered(result));
        }
        let object = self.eval(receiver, lines)?;
        let table = || {
            self.helpers.borrow_mut().insert(TABLE);
            format!("temper_map_table({state}, {object})")
        };
        let result = match (name, args) {
            ("core.type MapBuilder.set()", [key, value]) => {
                self.helpers.borrow_mut().insert(SET);
                let key = self.eval(*key, lines)?;
                let value = self.eval(*value, lines)?;
                return Ok(Value::State(format!(
                    "temper_map_set({state}, {object}, {key}, {value})"
                )));
            }
            ("core.type MapBuilder.remove()", [key]) => {
                self.helpers.borrow_mut().insert(REMOVE);
                let key = self.eval(*key, lines)?;
                return Ok(Value::Pair(format!(
                    "temper_map_remove({state}, {object}, {key})"
                )));
            }
            ("core.type MapBuilder.clear()", []) => {
                return Ok(Value::State(format!(
                    "Elixir.Map.replace!({state}, {object}, {{[], %{{}}}})"
                )));
            }
            ("core.type Mapped.toMap()", []) => table(),
            ("core.type Mapped.get length()", []) => format!("map_size({})", table()),
            ("core.type Mapped.has()", [key]) => format!(
                "Elixir.Map.has_key?({}, {})",
                table(),
                self.eval(*key, lines)?
            ),
            ("core.type Mapped.getOr()", [key, fallback]) => format!(
                "Elixir.Map.get({}, {}, {})",
                table(),
                self.eval(*key, lines)?,
                self.eval(*fallback, lines)?
            ),
            ("core.type Mapped.get()", [key]) => {
                let key = self.eval(*key, lines)?;
                format!(
                    "(case Elixir.Map.fetch({}, {key}) do {{:ok, value}} -> value; :error -> throw({{:temper_bubble, {state}}}) end)",
                    table()
                )
            }
            _ => return Err(self.unsupported(id, name)),
        };
        Ok(Value::Ordered(result))
    }
}
