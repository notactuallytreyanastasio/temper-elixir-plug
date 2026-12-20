//! A Temper deque is a shared handle. Store the persistent OTP queue in
//! the same state as other mutable collections, including nullable elements.
use super::{Generator, NodeId, expressions::Value};

const NEW: &str = r#"defp temper_deque_new(state) do
  deque = {:temper_deque, make_ref()}
  {deque, Elixir.Map.put(state, deque, :queue.new())}
end"#;

const ADD: &str = r#"defp temper_deque_add(state, deque, value) do
  Elixir.Map.update!(state, deque, &:queue.in(value, &1))
end"#;

const REMOVE: &str = r#"defp temper_deque_remove(state, deque) do
  case :queue.out(Elixir.Map.fetch!(state, deque)) do
    {{:value, value}, rest} -> {value, Elixir.Map.replace!(state, deque, rest)}
    {:empty, _} -> raise "removeFirst on an empty Deque"
  end
end"#;

impl Generator<'_> {
    pub(super) fn new_deque(&self) -> String {
        self.helpers.borrow_mut().insert(NEW);
        format!("temper_deque_new({})", self.heap)
    }

    pub(super) fn deque_method(
        &self,
        id: NodeId,
        method: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let state = self.heap;
        let deque = self.eval(receiver, lines)?;
        match (method, args) {
            ("get isEmpty()", []) => Ok(Value::Ordered(format!(
                ":queue.is_empty(Elixir.Map.fetch!({state}, {deque}))"
            ))),
            ("add()", [item]) => {
                self.helpers.borrow_mut().insert(ADD);
                let value = self.eval(*item, lines)?;
                Ok(Value::State(format!(
                    "temper_deque_add({state}, {deque}, {value})"
                )))
            }
            ("removeFirst()", []) => {
                self.helpers.borrow_mut().insert(REMOVE);
                Ok(Value::Pair(format!(
                    "temper_deque_remove({state}, {deque})"
                )))
            }
            _ => Err(self.unsupported(id, method)),
        }
    }
}
