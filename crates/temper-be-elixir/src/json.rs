//! std/json.JsonTextProducer shares the explicit heap used by StringBuilder.
//! Its stack tracks separators and completion independently of emitted text.
use super::{Generator, NodeId, expressions::Value};

const NEW: &str = r#"defp temper_json_new(state) do
  key = {:temper_json, make_ref()}
  {key, Elixir.Map.put(state, key, {[:root], []})}
end"#;

const FINISH: &str = r#"defp temper_json_finish(state, key) do
  case Elixir.Map.fetch!(state, key) do
    {[:done], parts} -> Elixir.IO.iodata_to_binary(:lists.reverse(parts))
    _ -> throw({:temper_bubble, state})
  end
end"#;

impl Generator<'_> {
    pub(super) fn json_default_context(&self, args: &[NodeId]) -> bool {
        match args {
            [] => true,
            [arg] => {
                matches!(self.p.nodes.get(self.json_concrete(*arg)), super::Node::GetStatic {target} if self.qname(target) == "std/json.type NullInterchangeContext.instance")
            }
            _ => false,
        }
    }

    pub(super) fn json_concrete(&self, arg: NodeId) -> NodeId {
        match self.p.nodes.get(arg) {
            super::Node::Upcast { value } | super::Node::AsNullable { value } => {
                self.json_concrete(value)
            }
            _ => arg,
        }
    }

    pub(super) fn new_json(&self) -> String {
        self.helpers.borrow_mut().insert(NEW);
        format!("temper_json_new({})", self.heap)
    }

    pub(super) fn json_events(&self) {
        self.helpers.borrow_mut().extend([
            include_str!("json_event.ex").trim_end(),
            include_str!("json_emit.ex").trim_end(),
            include_str!("json_quote.ex").trim_end(),
            include_str!("float_string.ex").trim_end(),
        ]);
    }

    pub(super) fn json_event(
        &self,
        id: NodeId,
        method: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let key = self.eval(receiver, lines)?;
        let event = match (method, args) {
            ("startObject()", []) => ":object".into(),
            ("endObject()", []) => ":end_object".into(),
            ("startArray()", []) => ":array".into(),
            ("endArray()", []) => ":end_array".into(),
            ("nullValue()", []) => "{:json_null, nil}".into(),
            (_, [arg]) => {
                let tag = match method {
                    "objectKey()" => "key",
                    "stringValue()" => "json_string",
                    "booleanValue()" => "json_boolean",
                    "int32Value()" => "json_int",
                    "int64Value()" => "json_long",
                    "float64Value()" => "json_float",
                    "numericTokenValue()" => "json_token",
                    _ => return Err(self.unsupported(id, method)),
                };
                format!("{{:{tag}, {}}}", self.eval(*arg, lines)?)
            }
            _ => return Err(self.unsupported(id, method)),
        };
        self.json_events();
        Ok(Value::State(format!(
            "temper_json_event({}, {key}, {event})",
            self.heap
        )))
    }

    pub(super) fn json_method(
        &self,
        id: NodeId,
        method: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let state = self.heap;
        let key = self.eval(receiver, lines)?;
        let event = match (method, args) {
            ("toJsonString()", []) => {
                self.helpers.borrow_mut().insert(FINISH);
                return Ok(Value::Ordered(format!(
                    "temper_json_finish({state}, {key})"
                )));
            }
            ("startObject()", []) => ":object".into(),
            ("endObject()", []) => ":end_object".into(),
            ("startArray()", []) => ":array".into(),
            ("endArray()", []) => ":end_array".into(),
            ("nullValue()", []) => r#"{:value, "null"}"#.into(),
            ("objectKey()" | "stringValue()", [arg]) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("json_quote.ex").trim_end());
                let tag = if method == "objectKey()" {
                    ":key"
                } else {
                    ":value"
                };
                format!("{{{tag}, temper_json_quote({})}}", self.eval(*arg, lines)?)
            }
            ("numericTokenValue()", [arg]) => format!("{{:value, {}}}", self.eval(*arg, lines)?),
            ("int32Value()" | "int64Value()" | "booleanValue()", [arg]) => format!(
                "{{:value, Elixir.Kernel.to_string({})}}",
                self.eval(*arg, lines)?
            ),
            ("float64Value()", [arg]) => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("float_string.ex").trim_end());
                format!(
                    "{{:value, temper_float_string({})}}",
                    self.eval(*arg, lines)?
                )
            }
            _ => return Err(self.unsupported(id, method)),
        };
        self.helpers
            .borrow_mut()
            .insert(include_str!("json_emit.ex").trim_end());
        Ok(Value::State(format!(
            "temper_json_emit({state}, {key}, {event})"
        )))
    }
}

impl Generator<'_> {
    pub(super) fn json_pattern(&self, ty: temper_tmpl::TypeId) -> Option<&'static str> {
        let d = temper_tmpl::analysis::nominal_decl(self.p, ty)?;
        Some(match self.qname(d).as_str() {
            "std/json.type JsonArray" => "{:json_array, _, _}",
            "std/json.type JsonObject" => "{:json_object, _, _}",
            "std/json.type JsonString" => "{:json_string, _, _}",
            "std/json.type JsonNull" => "{:json_null, _, _}",
            "std/json.type JsonBoolean" => "{:json_boolean, _, _}",
            "std/json.type JsonInt32" => "{:json_int, _, _}",
            "std/json.type JsonInt64" => "{:json_long, _, _}",
            "std/json.type JsonFloat64" => "{:json_float, _, _}",
            "std/json.type JsonNumericToken" => "{:json_token, _, _}",
            "std/json.type JsonNumeric" => {
                "{tag, _, _} when tag in [:json_int, :json_long, :json_float, :json_token]"
            }
            "std/json.type JsonSyntaxTree" => {
                "{tag, _, _} when tag in [:json_array, :json_object, :json_string, :json_null, :json_boolean, :json_int, :json_long, :json_float, :json_token]"
            }
            _ => return None,
        })
    }
}

impl Generator<'_> {
    pub(super) fn json_projection(&self, q: &str) -> Option<&'static str> {
        let (owner, method) = q.strip_prefix("std/json.type ")?.split_once('.')?;
        if !matches!(
            owner,
            "JsonNumeric" | "JsonInt32" | "JsonInt64" | "JsonFloat64" | "JsonNumericToken"
        ) {
            return None;
        }
        match method {
            "asInt32()" | "asInt32Safe()" | "asInt64()" | "asInt64Safe()" => {
                self.helpers.borrow_mut().extend([
                    include_str!("float_checked.ex").trim_end(),
                    include_str!("json_integer.ex").trim_end(),
                ]);
                Some(if method.starts_with("asInt32") {
                    "temper_json_as_integer({}, 32)"
                } else {
                    "temper_json_as_integer({}, 64)"
                })
            }
            "asFloat64()" | "asFloat64Safe()" => {
                self.integer_float_helper();
                self.helpers.borrow_mut().extend([
                    include_str!("parse_float.ex").trim_end(),
                    include_str!("json_float.ex").trim_end(),
                ]);
                Some("temper_json_as_float({})")
            }
            "asJsonNumericToken()" => {
                self.helpers.borrow_mut().extend([
                    include_str!("float_string.ex").trim_end(),
                    include_str!("json_number_text.ex").trim_end(),
                ]);
                Some("temper_json_number_text({})")
            }
            _ => None,
        }
    }
}

const TREE_NEW: &str = r#"defp temper_json_tree_new(state) do
  key = {:temper_json_tree, make_ref()}
  {key, Elixir.Map.put(state, key, {[[]], nil})}
end"#;

const TREE_FINISH: &str = r#"defp temper_json_tree_finish(state, key) do
  case Elixir.Map.fetch!(state, key) do
    {[[tree]], nil} -> tree
    _ -> throw({:temper_bubble, state})
  end
end"#;

impl Generator<'_> {
    pub(super) fn new_json_tree(&self) -> String {
        self.helpers.borrow_mut().insert(TREE_NEW);
        format!("temper_json_tree_new({})", self.heap)
    }

    pub(super) fn json_tree_method(
        &self,
        id: NodeId,
        method: &str,
        receiver: NodeId,
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let key = self.eval(receiver, lines)?;
        let state = self.heap;
        match method {
            "toJsonSyntaxTree()" => {
                self.helpers.borrow_mut().insert(TREE_FINISH);
                Ok(Value::Ordered(format!(
                    "temper_json_tree_finish({state}, {key})"
                )))
            }
            "get jsonError()" => Ok(Value::Ordered(format!(
                "elem(Elixir.Map.fetch!({state}, {key}), 1)"
            ))),
            _ => Err(self.unsupported(id, method)),
        }
    }

    pub(super) fn json_read(
        &self,
        id: NodeId,
        source: NodeId,
        target: NodeId,
        lines: &mut Vec<String>,
    ) -> Result<Value, String> {
        let receiver = self.json_concrete(target);
        let ty = self.p.nodes.ty(receiver);
        if self.core_type(ty, "std/json.type JsonTextProducer") {
            let text = self.eval(source, lines)?;
            let key = self.eval(receiver, lines)?;
            self.helpers.borrow_mut().extend([
                include_str!("json_parse.ex").trim_end(),
                include_str!("json_normalize.ex").trim_end(),
                include_str!("json_emit.ex").trim_end(),
                include_str!("json_quote.ex").trim_end(),
                include_str!("float_string.ex").trim_end(),
                include_str!("json_number_text.ex").trim_end(),
            ]);
            return Ok(Value::State(format!(
                "temper_json_normalize({}, {text}, {key})",
                self.heap
            )));
        }
        if !self.core_type(ty, "std/json.type JsonSyntaxTreeProducer") {
            return Err(self.unsupported(id, "parseJsonToProducer target"));
        }
        let text = self.eval(source, lines)?;
        let key = self.eval(receiver, lines)?;
        self.helpers.borrow_mut().extend([
            include_str!("json_parse.ex").trim_end(),
            include_str!("json_diagnostic.ex").trim_end(),
            include_str!("json_tree.ex").trim_end(),
        ]);
        Ok(Value::State(format!(
            "temper_json_read({}, {text}, {key})",
            self.heap
        )))
    }
}
