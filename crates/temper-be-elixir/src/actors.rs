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
}

impl Generator<'_> {
    fn implements(&self, class: DeclId, tag: DeclId) -> bool {
        self.p
            .decls
            .supers(class)
            .iter()
            .any(|&t| nominal_decl(self.p, t) == Some(tag))
    }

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
        let mut adapters = vec![];
        for &item in &m.items {
            if let Node::Class { decl, members } = self.p.nodes.get(item)
                && self.implements(decl, tag)
            {
                adapters.push(self.actor(item, decl, members, m)?);
            }
        }
        Ok(adapters)
    }

    fn shape(&self, id: NodeId, class: DeclId, members: Kids) -> Result<Shape, String> {
        if self.effects.needs_identity(class) || !self.p.decls.type_params(class).is_empty() {
            return Err(self.unsupported(id, "actor payload requiring identity or type arguments"));
        }
        let mut fields = vec![];
        let mut guards = vec![];
        for &item in self.p.nodes.list(members) {
            let Node::Field { decl } = self.p.nodes.get(item) else {
                continue;
            };
            // Keep source names unless they collide with adapter bindings.
            let mut var = self.names.get(decl).to_owned();
            if matches!(
                var.as_str(),
                "pid" | "token" | "initial" | "message" | "state" | "next"
            ) || var.starts_with("field_")
            {
                var.insert_str(0, "field_");
            }
            fields.push(format!("{}: {var}", self.names.get(decl)));
            guards.push(match self.p.decls.get(decl).ty {
                TypeId::INT32 => format!("is_integer({var}) and {var} in -2147483648..2147483647"),
                TypeId::INT64 => format!(
                    "is_integer({var}) and {var} in -9223372036854775808..9223372036854775807"
                ),
                TypeId::BOOLEAN => format!("is_boolean({var})"),
                _ => {
                    return Err(self.unsupported(item, "actor field outside Int, Int64 or Boolean"));
                }
            });
        }
        Ok(Shape {
            pattern: format!("%{}{{{}}}", self.names.get(class), fields.join(", ")),
            guard: if guards.is_empty() {
                String::new()
            } else {
                format!(" when {}", guards.join(" and "))
            },
        })
    }

    fn actor(&self, id: NodeId, state: DeclId, members: Kids, m: &Module) -> Code {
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
        let Shape { pattern, guard } = self.shape(id, state, members)?;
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
            let Shape { pattern, guard } = self.shape(item, decl, members)?;
            let checks = guard.replacen(" when ", " and ", 1);
            requests.push(format!(
                r#"def request({{pid, token}}, {pattern} = message)
    when is_pid(pid) and is_reference(token){checks},
    do: enqueue(pid, {{token, message}})"#
            ));
            handlers.push(format!(
                r#"defp dispatch({{token, {pattern} = message}}, {{token, %{name}{{}} = state}}){guard} do
  next = {name}.{handle}(state, message)
  {{:reply, next, {{token, next}}}}
end"#
            ));
        }
        if requests.is_empty() {
            return Err(self.unsupported(id, "actor without local message variants"));
        }
        let requests = requests.join("\n\n");
        let handlers = handlers.join("\n\n");
        let body = format!(
            r#"use {server}

def start({pattern} = initial){guard} do
  token = make_ref()
  {{:ok, pid}} = {server}.start(__MODULE__, {{token, initial}})
  {{pid, token}}
end

{requests}

def close({{pid, token}}) when is_pid(pid) and is_reference(token),
  do: enqueue(pid, {{token, :close}})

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
def init({{token, {pattern}}} = initial) when is_reference(token){extra}, do: {{:ok, initial}}

@impl true
def handle_cast({{ref, request}}, state) when is_reference(ref) do
  case dispatch(request, state) do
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
def handle_call(request, _from, state), do: dispatch(request, state)

{handlers}

defp dispatch({{token, :close}}, {{token, _}} = state),
  do: {{:stop, :normal, :closed, state}}

defp dispatch(_, state), do: {{:reply, {{:error, :rejected}}, state}}"#,
            extra = guard.replacen(" when ", " and ", 1)
        );
        Ok(format!("defmodule {name}.Actor do\n{}\nend", indent(&body)))
    }
}
