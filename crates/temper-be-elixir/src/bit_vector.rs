//! Keep 32 bits per word. Missing words read as zero, so a distant set
//! allocates one word and clearing the last set bit releases that word.
use super::{Generator, NodeId, expressions::Value};

const NEW: &str = r#"defp temper_bits_new(state, capacity) do
  bits = {:temper_bits, make_ref()}
  {bits, Elixir.Map.put(state, bits, {max(capacity, 0), %{}})}
end"#;

const GET: &str = r#"defp temper_bits_get(_, _, index) when index < 0, do: false
defp temper_bits_get(state, bits, index) do
  {_, words} = Elixir.Map.fetch!(state, bits)
  word = Elixir.Map.get(words, div(index, 32), 0)
  :erlang.band(word, :erlang.bsl(1, rem(index, 32))) != 0
end"#;

const SET: &str = r#"defp temper_bits_set(state, bits, index, value) do
  {size, words} = Elixir.Map.fetch!(state, bits)
  if index < 0, do: raise("index #{index} out of bounds for length #{size}")
  key = div(index, 32)
  mask = :erlang.bsl(1, rem(index, 32))
  word = Elixir.Map.get(words, key, 0)
  next = if value, do: :erlang.bor(word, mask), else: :erlang.band(word, :erlang.bnot(mask))
  updated = if next == 0, do: Elixir.Map.delete(words, key), else: Elixir.Map.put(words, key, next)
  length = if value, do: max(size, index + 1), else: size
  Elixir.Map.replace!(state, bits, {length, updated})
end"#;

impl Generator<'_> {
    pub(super) fn new_bits(
        &self,
        capacity: NodeId,
        lines: &mut Vec<String>,
    ) -> Result<String, String> {
        self.helpers.borrow_mut().insert(NEW);
        let capacity = self.eval(capacity, lines)?;
        Ok(format!("temper_bits_new({}, {capacity})", self.heap))
    }

    pub(super) fn bits_method(
        &self,
        id: NodeId,
        method: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let state = self.heap;
        let bits = self.eval(receiver, lines)?;
        match (method, args) {
            ("get()", [index]) => {
                self.helpers.borrow_mut().insert(GET);
                let index = self.eval(*index, lines)?;
                Ok(Value::Ordered(format!(
                    "temper_bits_get({state}, {bits}, {index})"
                )))
            }
            ("set()", [index, value]) => {
                self.helpers.borrow_mut().insert(SET);
                let index = self.eval(*index, lines)?;
                let value = self.eval(*value, lines)?;
                Ok(Value::State(format!(
                    "temper_bits_set({state}, {bits}, {index}, {value})"
                )))
            }
            _ => Err(self.unsupported(id, method)),
        }
    }
}
