//! Mutable string builders use the same explicit state as class handles.
//! Keep the byte offset beside reversed chunks. Snapshots flatten only
//! the current chunks, and later mutations cannot change an earlier result.
use super::expressions::Value;
use super::{Generator, NodeId};

const NEW: &str = r#"defp temper_builder_new(state) do
  builder = {:temper_string_builder, make_ref()}
  {builder, Elixir.Map.put(state, builder, {0, []})}
end"#;

const APPEND: &str = r#"defp temper_builder_append(state, builder, text) do
  {size, chunks} = Elixir.Map.fetch!(state, builder)
  {nil, Elixir.Map.replace!(state, builder, {size + byte_size(text), [text | chunks]})}
end"#;

const SCALAR: &str = r#"defp temper_builder_scalar(state, builder, code) do
  temper_builder_append(state, builder, temper_scalar(code))
catch
  :temper_bubble -> throw({:temper_bubble, state})
end"#;

const SNAPSHOT: &str = r#"defp temper_builder_snapshot(state, builder) do
  {_, chunks} = Elixir.Map.fetch!(state, builder)
  Elixir.IO.iodata_to_binary(:lists.reverse(chunks))
end"#;

impl Generator<'_> {
    pub(super) fn new_builder(&self) -> String {
        self.helpers.borrow_mut().insert(NEW);
        format!("temper_builder_new({})", self.heap)
    }

    pub(super) fn builder_method(
        &self,
        id: NodeId,
        method: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let state = self.heap;
        let builder = self.eval(receiver, lines)?;
        match (method, args) {
            ("append()", [text]) => {
                self.helpers.borrow_mut().insert(APPEND);
                let text = self.eval(*text, lines)?;
                Ok(format!("temper_builder_append({state}, {builder}, {text})"))
            }
            ("appendBetween()", [source, begin, end]) => {
                self.helpers.borrow_mut().insert(APPEND);
                self.string_helper(include_str!("string_slice.ex"));
                let text = self.eval(*source, lines)?;
                let first = self.eval(*begin, lines)?;
                let last = self.eval(*end, lines)?;
                Ok(format!(
                    "temper_builder_append({state}, {builder}, temper_slice({text}, {first}, {last}))"
                ))
            }
            ("appendCodePoint()", [code]) => {
                self.helpers.borrow_mut().extend([
                    APPEND,
                    SCALAR,
                    include_str!("string_scalar.ex").trim_end(),
                ]);
                let code = self.eval(*code, lines)?;
                Ok(format!("temper_builder_scalar({state}, {builder}, {code})"))
            }
            ("get end()", []) => return Ok(Value::Ordered(format!(
                "elem(Elixir.Map.fetch!({state}, {builder}), 0)"
            ))),
            ("clear()", []) => Ok(format!(
                "{{nil, Elixir.Map.replace!({state}, {builder}, {{0, []}})}}"
            )),
            ("toString()", []) => {
                self.helpers.borrow_mut().insert(SNAPSHOT);
                return Ok(Value::Ordered(format!("temper_builder_snapshot({state}, {builder})")))
            }
            _ => Err(self.unsupported(id, method)),
        }.map(Value::Pair)
    }
}
