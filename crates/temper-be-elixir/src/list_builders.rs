//! A shared builder is a reference to a length and reversed list. Appending
//! and removing the last element are constant time. Immutable snapshots
//! expose ordinary Elixir lists, including through the Listed interface.
use super::{Code, DeclId, Generator, Node, NodeId};

const NEW: &str = r#"defp temper_list_new(state, items) do
  builder = {:temper_list_builder, make_ref()}
  {builder, Elixir.Map.put(state, builder, {length(items), :lists.reverse(items)})}
end"#;

const SNAPSHOT: &str = r#"defp temper_items(_, items) when is_list(items), do: items

defp temper_items(state, {:temper_list_builder, _} = builder) do
  {_, reversed} = Elixir.Map.fetch!(state, builder)
  :lists.reverse(reversed)
end"#;

const SIZE: &str = r#"defp temper_list_size(_, items) when is_list(items), do: length(items)
defp temper_list_size(state, builder), do: elem(Elixir.Map.fetch!(state, builder), 0)"#;

const INSERT: &str = r#"defp temper_list_insert(state, builder, items, at) do
  {size, reversed} = Elixir.Map.fetch!(state, builder)
  index = if is_nil(at), do: size, else: at
  if index < 0 or index > size, do: raise(Elixir.ArgumentError, "list insertion out of bounds")
  {tail, head} = Elixir.Enum.split(reversed, size - index)
  updated = tail ++ :lists.reverse(items, head)
  {nil, Elixir.Map.replace!(state, builder, {size + length(items), updated})}
end"#;

const SPLICE: &str = r#"defp temper_list_splice(state, builder, at, count, values) do
  {size, reversed} = Elixir.Map.fetch!(state, builder)
  index = min(max(at || 0, 0), size)
  n = min(max(count || size, 0), size - index)
  {tail, rest} = Elixir.Enum.split(reversed, size - index - n)
  {removed, head} = Elixir.Enum.split(rest, n)
  items = if is_nil(values), do: [], else: temper_items(state, values)
  updated = tail ++ :lists.reverse(items, head)
  {:lists.reverse(removed), Elixir.Map.replace!(state, builder, {size - n + length(items), updated})}
end"#;

const SET: &str = r#"defp temper_list_set(state, builder, index, item) do
  {size, reversed} = Elixir.Map.fetch!(state, builder)
  if index < 0 or index >= size, do: raise(Elixir.ArgumentError, "list index out of bounds")
  updated = Elixir.List.replace_at(reversed, size - index - 1, item)
  {nil, Elixir.Map.replace!(state, builder, {size, updated})}
end"#;

const POP: &str = r#"defp temper_list_pop(state, builder) do
  {size, [last | rest]} = Elixir.Map.fetch!(state, builder)
  {last, Elixir.Map.replace!(state, builder, {size - 1, rest})}
end"#;

const SORT: &str = r#"defp temper_list_sort(state, builder, compare) do
  {size, reversed} = Elixir.Map.fetch!(state, builder)
  sorted = temper_sorted(:lists.reverse(reversed), compare)
  {nil, Elixir.Map.replace!(state, builder, {size, :lists.reverse(sorted)})}
end"#;

const REVERSE: &str = r#"defp temper_list_reverse(state, builder) do
  {size, reversed} = Elixir.Map.fetch!(state, builder)
  {nil, Elixir.Map.replace!(state, builder, {size, :lists.reverse(reversed)})}
end"#;

impl Generator<'_> {
    pub(super) fn known_list(&self, receiver: NodeId) -> bool {
        let n = &self.p.nodes;
        let value = match n.get(receiver) {
            Node::Upcast { value } => value,
            _ => receiver,
        };
        self.core_type(n.ty(value), "core.type List")
    }

    pub(crate) fn list_state_call(&self, id: NodeId, target: DeclId) -> bool {
        match self.p.nodes.get(id) {
            Node::New { .. } => self.qname(target) == "core.type ListBuilder.constructor()",
            Node::CallMethod { receiver, .. } => {
                let name = self.qname(target);
                name.starts_with("core.type ListBuilder.")
                    || name == "core.type List.toListBuilder()"
                    || (name.starts_with("core.type Listed.")
                        && (name.ends_with(".toListBuilder()") || !self.known_list(receiver)))
            }
            _ => false,
        }
    }

    pub(super) fn new_list_builder(&self, items: &str) -> String {
        self.helpers.borrow_mut().insert(NEW);
        format!("temper_list_new({}, {items})", self.heap)
    }

    pub(super) fn list_snapshot(&self, receiver: NodeId, value: String) -> String {
        if self.known_list(receiver) {
            return value;
        }
        self.helpers.borrow_mut().insert(SNAPSHOT);
        format!("temper_items({}, {value})", self.heap)
    }

    pub(super) fn list_get_or(&self, items: &str, index: &str, fallback: &str) -> String {
        self.helpers.borrow_mut().insert(
            "defp temper_list_get_or(_, index, fallback) when index < 0, do: fallback\ndefp temper_list_get_or(items, index, fallback), do: Elixir.Enum.at(items, index, fallback)",
        );
        format!("temper_list_get_or({items}, {index}, {fallback})")
    }

    pub(super) fn list_method(
        &self,
        id: NodeId,
        q: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Code {
        let state = self.heap;
        let method = q.rsplit('.').next().unwrap();
        let enumeration = match (method, args) {
            ("join()", [sep, f]) => Some(("map_join", Some(*sep), *f)),
            ("map()", [f]) => Some(("map", None, *f)),
            ("filter()", [f]) => Some(("filter", None, *f)),
            ("reduce()", [f]) => Some(("reduce", None, *f)),
            ("reduceFrom()", [seed, f]) => Some(("reduce", Some(*seed), *f)),
            _ => None,
        };
        if let Some((op, seed, callback)) = enumeration {
            let result = self.enumerate(receiver, callback, op, seed, lines)?;
            return Ok(format!("{{{result}, {state}}}"));
        }
        let builder = self.eval(receiver, lines)?;
        let snapshot = || self.list_snapshot(receiver, builder.clone());
        let result = match (method, args) {
            ("sort()" | "sorted()", [compare]) => {
                let compare = self.eval(*compare, lines)?;
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("stable_sort.ex").trim_end());
                if method == "sort()" {
                    self.helpers.borrow_mut().insert(SORT);
                    return Ok(format!("temper_list_sort({state}, {builder}, {compare})"));
                }
                format!("temper_sorted({}, {compare})", snapshot())
            }
            ("toListBuilder()", []) => return Ok(self.new_list_builder(&snapshot())),
            ("toList()", []) => snapshot(),
            ("get length()" | "get isEmpty()", []) => {
                self.helpers.borrow_mut().insert(SIZE);
                let size = format!("temper_list_size({state}, {builder})");
                if method == "get length()" {
                    size
                } else {
                    format!("({size} == 0)")
                }
            }
            ("get()", [index]) => {
                let index = self.eval(*index, lines)?;
                format!(":lists.nth({index} + 1, {})", snapshot())
            }
            ("getOr()", [index, fallback]) => {
                let index = self.eval(*index, lines)?;
                let fallback = self.eval(*fallback, lines)?;
                self.list_get_or(&snapshot(), &index, &fallback)
            }
            ("slice()", [first, last]) => {
                let first = self.eval(*first, lines)?;
                let last = self.eval(*last, lines)?;
                format!(
                    "Elixir.Enum.slice({}, max({first}, 0), max({last} - max({first}, 0), 0))",
                    snapshot()
                )
            }
            ("add()" | "addAll()", [items] | [items, _]) => {
                self.helpers.borrow_mut().insert(INSERT);
                let value = self.eval(*items, lines)?;
                let index = match args.get(1) {
                    Some(index) => self.eval(*index, lines)?,
                    None => "nil".into(),
                };
                let values = if method == "add()" {
                    format!("[{value}]")
                } else {
                    self.list_snapshot(*items, value)
                };
                return Ok(format!(
                    "temper_list_insert({state}, {builder}, {values}, {index})"
                ));
            }
            ("splice()", _) if args.len() <= 3 => {
                self.helpers.borrow_mut().extend([SPLICE, SNAPSHOT]);
                let mut values = vec![String::from("nil"); 3];
                for (slot, &arg) in values.iter_mut().zip(args) {
                    *slot = self.eval(arg, lines)?;
                }
                return Ok(format!(
                    "temper_list_splice({state}, {builder}, {})",
                    values.join(", ")
                ));
            }
            ("set()", [index, item]) => {
                self.helpers.borrow_mut().insert(SET);
                let index = self.eval(*index, lines)?;
                let item = self.eval(*item, lines)?;
                return Ok(format!(
                    "temper_list_set({state}, {builder}, {index}, {item})"
                ));
            }
            ("removeLast()", []) => {
                self.helpers.borrow_mut().insert(POP);
                return Ok(format!("temper_list_pop({state}, {builder})"));
            }
            ("clear()", []) => {
                return Ok(format!(
                    "{{nil, Elixir.Map.replace!({state}, {builder}, {{0, []}})}}"
                ));
            }
            ("reverse()", []) => {
                self.helpers.borrow_mut().insert(REVERSE);
                return Ok(format!("temper_list_reverse({state}, {builder})"));
            }
            _ => return Err(self.unsupported(id, q)),
        };
        Ok(format!("{{{result}, {state}}}"))
    }
}
