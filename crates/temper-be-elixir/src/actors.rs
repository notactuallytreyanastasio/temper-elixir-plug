//! Experimental local OTP adapter. Only an explicit marker opts a class in.
//! Keep the public message domain visible to Elixir's type checker. The
//! untyped GenServer mailbox must independently check even raw OTP requests.
use super::{Code, Generator, indent};
use temper_tmpl::{
    DeclId, DeclKind, Facts, Kids, Module, Node, NodeId, TypeId, analysis::nominal_decl,
};

struct Shape {
    pattern: String,
    guard: String,
    text_checks: Vec<String>,
}

impl Shape {
    // is_binary/1 narrows the type in guards. String.valid?/1 is only
    // available in the body and must run before any mailbox side effects.
    fn validated(&self, body: String, failure: &str) -> String {
        if self.text_checks.is_empty() {
            return indent(&body);
        }
        let valid = self.text_checks.join(" and ");
        indent(&format!(
            "if {valid} do\n{}\nelse\n{}\nend",
            indent(&body),
            indent(failure)
        ))
    }
}

const INVALID_TEXT: &str = r#"raise Elixir.ArgumentError, "invalid UTF-8 in actor payload""#;

impl Generator<'_> {
    pub(super) fn actors(&self, m: &Module) -> Result<Vec<String>, String> {
        let Some(tag) = m
            .items
            .iter()
            .find_map(|&item| match self.p.nodes.get(item) {
                Node::Interface { decl, .. } if self.p.name(decl) == "ElixirActor" => Some(decl),
                _ => None,
            })
        else {
            return Ok(vec![]);
        };
        let mut system = "ActorSystem".to_owned();
        while self.names.has_name(&system) {
            system.push_str("Runtime");
        }
        let mut adapters = vec![];
        for &item in &m.items {
            if let Node::Class { decl, members } = self.p.nodes.get(item)
                && self.implements(decl, tag)
            {
                if adapters.is_empty() {
                    // Keep the shared OTP infrastructure in ordinary Elixir.
                    let runtime = include_str!("actor_system.ex").trim_end().replacen(
                        "ActorSystem",
                        &system,
                        1,
                    );
                    adapters.push(runtime);
                }
                adapters.push(self.actor(item, decl, members, m, &system)?);
            }
        }
        Ok(adapters)
    }

    fn shape(
        &self,
        id: NodeId,
        class: DeclId,
        members: Kids,
        binding: &str,
    ) -> Result<Shape, String> {
        if self.effects.needs_identity(class) || !self.p.decls.type_params(class).is_empty() {
            return Err(self.unsupported(id, "actor payload requiring identity or type arguments"));
        }
        let mut fields = vec![];
        let mut guards = vec![];
        let mut text_checks = vec![];
        for &item in self.p.nodes.list(members) {
            let Node::Field { decl } = self.p.nodes.get(item) else {
                continue;
            };
            // Keep source names unless they collide with adapter bindings.
            let mut var = self.names.get(decl).to_owned();
            if matches!(
                var.as_str(),
                "pid"
                    | "token"
                    | "initial"
                    | "sender"
                    | "owner"
                    | "key"
                    | "controls"
                    | "message"
                    | "state"
                    | "next"
            ) || var.starts_with("field_")
            {
                var.insert_str(0, "field_");
            }
            fields.push(format!("{}: {var}", self.names.get(decl)));
            let ty = self.p.decls.get(decl).ty;
            let (scalar, nullable) = match self.p.types.get(ty) {
                temper_tmpl::TypeData::Nullable(inner) => (inner, true),
                _ => (ty, false),
            };
            let validate = |check: String| {
                if nullable {
                    format!("(is_nil({var}) or ({check}))")
                } else {
                    check
                }
            };
            guards.push(validate(match scalar {
                TypeId::INT32 => format!("is_integer({var}) and {var} in -2147483648..2147483647"),
                TypeId::INT64 => format!(
                    "is_integer({var}) and {var} in -9223372036854775808..9223372036854775807"
                ),
                TypeId::BOOLEAN => format!("is_boolean({var})"),
                TypeId::STRING => {
                    text_checks.push(validate(format!("Elixir.String.valid?({var})")));
                    format!("is_binary({var})")
                }
                _ => {
                    return Err(self.unsupported(
                        item,
                        "actor field outside Int, Int64, Boolean, String or their nullable forms",
                    ));
                }
            }));
        }
        // Struct patterns accept additional keys. Count the struct tag and
        // declared fields so opaque host terms cannot ride along in updates.
        guards.push(format!("map_size({binding}) == {}", fields.len() + 1));
        Ok(Shape {
            text_checks,
            pattern: format!("%{}{{{}}}", self.names.get(class), fields.join(", ")),
            guard: format!(" when {}", guards.join(" and ")),
        })
    }

    fn actor(&self, id: NodeId, state: DeclId, members: Kids, m: &Module, system: &str) -> Code {
        let invalid = || {
            self.unsupported(
                id,
                "actor requires public handle(Message): Self with a local marker interface and immutable state",
            )
        };
        let method = self
            .p
            .nodes
            .list(members)
            .iter()
            .find_map(|&item| match self.p.nodes.get(item) {
                Node::Method { decl, .. } if self.p.name(decl) == "handle" => Some(decl),
                _ => None,
            })
            .ok_or_else(invalid)?;
        let d = self.p.decls.get(method);
        let sig = self.p.types.signature(d.ty).ok_or_else(invalid)?;
        let [arg] = sig.params else {
            return Err(invalid());
        };
        let tag = nominal_decl(self.p, *arg).ok_or_else(invalid)?;
        if self.p.decls.get(tag).kind != DeclKind::Interface
            || d.kind != DeclKind::Method
            || d.facts.contains(Facts::PRIVATE)
            || d.facts.contains(Facts::PROTECTED)
            || sig.optional[0]
            || sig.bubbles
            || nominal_decl(self.p, sig.result) != Some(state)
            || self.effects.needs(method)
        {
            return Err(invalid());
        }
        let initial = self.shape(id, state, members, "initial")?;
        let Shape { pattern, guard, .. } = &initial;
        let name = self.names.get(state);
        let handle = self.names.get(method);
        let server = format!("{}GenServer", self.module_prefix("GenServer"));
        let process = format!("{}Process", self.module_prefix("Process"));
        let mut requests = vec![];
        let mut handlers = vec![];
        for &item in &m.items {
            let Node::Class { decl, members } = self.p.nodes.get(item) else {
                continue;
            };
            if !self.implements(decl, tag) {
                continue;
            }
            let message = self.shape(item, decl, members, "message")?;
            let Shape { pattern, guard, .. } = &message;
            let checks = guard.replacen(" when ", " and ", 1);
            requests.push(format!(
                r#"def request({{pid, token}}, {pattern} = message)
    when is_pid(pid) and is_reference(token){checks} do
{enqueue}
end"#,
                enqueue = message.validated("enqueue(pid, {token, message})".into(), INVALID_TEXT),
            ));
            handlers.push(format!(
                r#"defp dispatch({{{{owner, sender, _}} = controls, %{name}{{}} = state}}, {{token, {pattern} = message}})
    when (token == owner or token == sender){checks} do
{dispatch}
end"#,
                dispatch = message.validated(
                    format!("next = {name}.{handle}(state, message)\n{{:reply, next, {{controls, next}}}}"),
                    "{:reply, {:error, :rejected}, {controls, state}}",
                ),
            ));
        }
        if requests.is_empty() {
            return Err(self.unsupported(id, "actor without local message variants"));
        }
        let requests = requests.join("\n\n");
        let handlers = handlers.join("\n\n");
        let start = initial.validated(
            format!(
                r#"token = make_ref()
{{:ok, pid}} = {server}.start(__MODULE__, {{nil, token, initial}})
{{pid, token}}"#
            ),
            INVALID_TEXT,
        );
        let named = initial.validated(
            format!("{system}.start_child(__MODULE__, key, initial)"),
            INVALID_TEXT,
        );
        let init = initial.validated(
            format!(
                r#"sender = make_ref()
registration = if is_nil(key), do: :ok, else: {system}.register(__MODULE__, key, sender)

case registration do
  :ok -> {{:ok, {{{{owner, sender, key}}, initial}}}}
  {{:stop, reason}} -> {{:stop, reason}}
end"#
            ),
            "{:stop, :invalid_utf8}",
        );
        let body = format!(
            r#"use {server}, restart: :temporary

def start({pattern} = initial){guard} do
{start}
end

def start_named(key, {pattern} = initial) when is_binary(key){extra} do
{named}
end

@doc false
def start_link({{key, owner, initial}}) when is_binary(key) and is_reference(owner),
  do: {server}.start_link(__MODULE__, {{key, owner, initial}})

def lookup(key) when is_binary(key), do: {system}.lookup(__MODULE__, key)

def sender({{pid, owner}}) when is_pid(pid) and is_reference(owner),
  do: await(enqueue(pid, {{owner, :sender}}))

{requests}

def close({{pid, token}}) when is_pid(pid) and is_reference(token),
  do: enqueue(pid, {{token, :close}})

def cancel({{pid, token}}) when is_pid(pid) and is_reference(token),
  do: enqueue(pid, {{token, :cancel}})

defp enqueue(pid, request) do
  ref = {process}.monitor(pid, alias: :reply_demonitor)
  {server}.cast(pid, {{ref, request}})
  ref
end

def await(ref, timeout \\ 2000) when is_reference(ref) do
  receive do
    {{^ref, reply}} -> reply
    {{:DOWN, ^ref, :process, _, reason}} -> {{:error, reason}}
  after
    timeout ->
      {process}.demonitor(ref, [:flush])
      # A reply may have arrived just before the alias was deactivated.
      receive do
        {{^ref, reply}} -> reply
      after
        0 -> {{:error, :timeout}}
      end
  end
end

@impl true
def init({{key, owner, {pattern} = initial}}) when (is_nil(key) or is_binary(key)) and is_reference(owner){extra} do
{init}
end

def init(_), do: {{:stop, :invalid_payload}}

@impl true
def handle_cast({{ref, request}}, state) when is_reference(ref) do
  case dispatch(state, request) do
    {{:reply, reply, next}} ->
      send(ref, {{ref, reply}})
      {{:noreply, next}}

    {{:stop, reason, reply, next}} ->
      send(ref, {{ref, reply}})
      {{:stop, reason, next}}
  end
end

def handle_cast(_, state), do: {{:noreply, state}}

@impl true
def handle_call(request, _from, state), do: dispatch(state, request)

defp dispatch({{{{owner, sender, _}}, _}} = state, {{owner, :sender}}),
  do: {{:reply, {{:ok, {{self(), sender}}}}, state}}

{handlers}

defp dispatch({{{{owner, _, key}}, _}} = state, {{owner, control}})
    when control in [:close, :cancel] do
  unless is_nil(key), do: {system}.unregister(__MODULE__, key)
  case control do
    :close -> {{:stop, :normal, :closed, state}}
    :cancel -> {{:stop, {{:shutdown, :cancelled}}, :cancelled, state}}
  end
end

defp dispatch(state, _), do: {{:reply, {{:error, :rejected}}, state}}"#,
            extra = guard.replacen(" when ", " and ", 1)
        );
        Ok(format!("defmodule {name}.Actor do\n{}\nend", indent(&body)))
    }
}
