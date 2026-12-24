//! Class modules. Only mutable handles and identity comparisons need references.
//! Immutable fields live in the struct. Only mutable fields need indirection.
use super::{Code, Generator, indent};
use std::collections::{HashMap, HashSet};
use temper_tmpl::{DeclId, DeclKind, Facts, Kids, Node, NodeId, analysis::walk};

impl Generator<'_> {
    pub(super) fn implements(&self, class: DeclId, tag: DeclId) -> bool {
        temper_tmpl::analysis::ancestors(self.p, class).contains(&tag)
    }

    pub(super) fn class_type(&self, id: NodeId, ty: temper_tmpl::TypeId) -> Code {
        let Some(d) = temper_tmpl::analysis::nominal_decl(self.p, ty) else {
            return Err(self.unsupported(id, "non-class type check"));
        };
        // The frontend rejects checks that introduce type arguments.
        // Like the interpreter, compare the class declaration at runtime.
        // All instantiations share the same Elixir struct module.
        if !self.available_class(d) {
            return Err(self.unsupported(id, "external or interface type check"));
        }
        Ok(self.module_name(d))
    }

    // For (local as Class).field orelse fallback, the cast is the only
    // possible bubble. A computed receiver or a getter can fail separately.
    pub(super) fn cast_field_or(
        &self,
        body: NodeId,
        fallback: NodeId,
        lines: &mut Vec<String>,
    ) -> Option<Code> {
        let n = &self.p.nodes;
        let Node::GetField { object, field } = n.get(body) else {
            return None;
        };
        let Node::As { value, .. } = n.get(object) else {
            return None;
        };
        let class = temper_tmpl::analysis::nominal_decl(self.p, n.ty(object))?;
        if self.threaded
            || !matches!(n.get(value), Node::Local { .. })
            || self.p.decls.get(field).owner != class
            || self.mutable(field)
            || !self.available_member(field)
        {
            return None;
        }
        let name = self.module_name(class);
        let key = self.names.get(field);
        let pattern = if self.modules.borrow().defined.contains(&class) && self.class != Some(class)
        {
            format!("%{name}{{{key}: {key}}}")
        } else {
            format!("%{{__struct__: {name}, {key}: {key}}}")
        };
        Some((|| {
            let receiver = self.eval(value, lines)?;
            let fallback = self.lazy(fallback)?;
            Ok(format!(
                "case {receiver} do\n  {pattern} -> {key}\n  _ -> {fallback}\nend"
            ))
        })())
    }

    pub(super) fn module_name(&self, decl: DeclId) -> String {
        if self.class == Some(decl) {
            return "__MODULE__".into();
        }
        if let Some(name) = self.imports.types.get(&decl) {
            return format!("{}{name}", self.module_prefix("Temper"));
        }
        let name = self.names.get(decl);
        let mut modules = self.modules.borrow_mut();
        if !modules.defined.contains(&decl) {
            modules.forward.insert(name.into(), decl);
        }
        name.into()
    }

    pub(super) fn available_member(&self, member: DeclId) -> bool {
        let owner = self.p.decls.get(member).owner;
        if self.imports.types.contains_key(&owner) {
            let facts = self.p.decls.get(member).facts;
            return !facts.contains(Facts::PRIVATE) && !facts.contains(Facts::PROTECTED);
        }
        self.available_class(owner)
            || (self.p.decls.get(member).kind == DeclKind::Function
                && self.interface_members(owner).is_some())
            || (self.p.is_virtual(member)
                && !self.p.decls.get(owner).facts.contains(Facts::FUN)
                && self.current.all_items().any(
                    |id| matches!(self.p.nodes.get(id),Node::Interface{decl,..} if decl == owner),
                ))
    }

    fn available_class(&self, owner: DeclId) -> bool {
        (self.imports.types.contains_key(&owner) && !self.imports.interfaces.contains_key(&owner))
            || self
                .current
                .all_items()
                .any(|id| matches!(self.p.nodes.get(id), Node::Class { decl, .. } if decl == owner))
    }

    // Calls within the defining class must be local to reach defp.
    pub(super) fn member_name(&self, member: DeclId) -> String {
        let d = self.p.decls.get(member);
        let name = if d.kind == DeclKind::Constructor {
            "new"
        } else {
            self.names.get(member)
        };
        if self.class == Some(d.owner)
            && self.p.is_virtual(member)
            && !matches!(d.kind, DeclKind::StaticField | DeclKind::Function)
        {
            // A call from a default body still goes through the protocol.
            format!("{}.{name}", self.names.get(d.owner))
        } else if self.class == Some(d.owner) {
            name.to_string()
        } else if d.kind == DeclKind::Function
            && self
                .interface_members(d.owner)
                .is_some_and(|m| !self.static_only(m))
        {
            format!("{}.Defaults.{name}", self.module_name(d.owner))
        } else {
            format!("{}.{name}", self.module_name(d.owner))
        }
    }

    pub(super) fn call_member(
        &self,
        member: DeclId,
        receiver: Option<NodeId>,
        args: Kids,
        lines: &mut Vec<String>,
    ) -> Code {
        let mut values = vec![];
        if let Some(receiver) = receiver {
            values.push(self.eval(receiver, lines)?)
        }
        if self.effects.needs(member) {
            values.insert(
                usize::from(receiver.is_some() && self.p.is_virtual(member)),
                self.heap.into(),
            );
        }
        values.extend(self.args(args, lines)?);
        Ok(format!(
            "{}({})",
            self.member_name(member),
            values.join(", ")
        ))
    }

    fn mutable(&self, d: DeclId) -> bool {
        self.p.decls.get(d).facts.contains(Facts::VAR)
    }

    pub(super) fn read_field(
        &self,
        field: DeclId,
        object: NodeId,
        lines: &mut Vec<String>,
    ) -> Code {
        let recv = self.eval(object, lines)?;
        if self.mutable(field) {
            Ok(format!(
                "{}({}, {recv})",
                self.member_name(field),
                self.heap
            ))
        } else {
            let name = self.names.get(field);
            match self.p.nodes.get(object) {
                Node::This {} | Node::Local { .. } | Node::GetModuleLet { .. } => {
                    Ok(format!("{recv}.{name}"))
                }
                Node::GetField { .. } => Ok(format!("{recv}.{name}")),
                Node::Downcast { value }
                    if matches!(self.p.nodes.get(value), Node::Local { .. }) =>
                {
                    Ok(format!("{recv}.{name}"))
                }
                _ => Ok(format!("({recv}).{name}")),
            }
        }
    }

    pub(super) fn write_field(
        &self,
        id: NodeId,
        field: DeclId,
        object: NodeId,
        value: NodeId,
        lines: &mut Vec<String>,
    ) -> Code {
        if !self.available_member(field) || !self.mutable(field) {
            return Err(self.unsupported(id, "field assignment outside a supported constructor"));
        }
        Ok(format!(
            "{}({}, {}, {})",
            self.member_name(field),
            self.heap,
            self.eval(object, lines)?,
            self.eval(value, lines)?
        ))
    }

    // Keep the receiver local to one method. A parameter of another
    // function (or an unrelated field) should not force a suffix here.
    pub(super) fn receiver_name(&self, class: &str, member: NodeId) -> String {
        let full = temper_tmpl::naming::snake_case(class);
        let mut name = full.strip_suffix("_state").unwrap_or(&full).to_owned();
        let mut bound = HashSet::new();
        walk(self.p, member, &mut |id| match self.p.nodes.get(id) {
            Node::Param { decl } | Node::Let { local: decl, .. } | Node::Local { local: decl } => {
                bound.insert(self.names.get(decl));
            }
            _ => {}
        });
        if name.starts_with("temper_value_") || name.starts_with('_') {
            name = "receiver".into();
        }
        while crate::names::RESERVED.contains(&name.as_str()) || bound.contains(name.as_str()) {
            name.push('_');
        }
        name
    }

    // Partitioning can move an initializer into the ExUnit module.
    pub(super) fn static_initializer(&self, decl: DeclId) -> Option<(NodeId, NodeId)> {
        let nodes = &self.p.nodes;
        let module = self.current;
        let mut values = std::iter::once(module.init)
            .chain(module.test_init)
            .flat_map(|id| nodes.kids(id))
            .filter_map(|&id| match nodes.get(id) {
                Node::InitStatic { target, value } if target == decl => Some((id, value)),
                _ => None,
            });
        let init = values.next()?;
        (values.next().is_none() && !self.mutable(decl)).then_some(init)
    }

    // A layout proves the constructor only copies parameters, needs no
    // heap and has no observable identity. Only build the owning struct,
    // which is already defined here even with forward module references.
    fn static_fields(&self, value: NodeId, members: &[NodeId]) -> Option<Vec<(DeclId, NodeId)>> {
        let nodes = &self.p.nodes;
        let mut substitutions = HashMap::new();
        let mut construction = value;
        // Inline only the exact shape "return new Owner(...)". Every
        // argument is a literal, so reordering or repeating one is safe.
        if let Node::CallFunction { callee, args, .. } = nodes.get(value) {
            let factory = self.p.decls.get(callee);
            let actuals = nodes.list(args);
            if Some(factory.owner) != self.class
                || !factory.facts.contains(Facts::PRIVATE)
                || !self.p.decls.type_params(callee).is_empty()
                || self.effects.needs(callee)
                || !actuals.iter().all(|&arg| self.scalar_literal(arg))
            {
                return None;
            }
            let (params, body) = members.iter().find_map(|&member| match nodes.get(member) {
                Node::Function { decl, params, body } if decl == callee => Some((params, body)),
                _ => None,
            })?;
            let params = nodes.list(params);
            if actuals.len() != params.len() {
                return None;
            }
            for (&param, &actual) in params.iter().zip(actuals) {
                let Node::Param { decl } = nodes.get(param) else {
                    return None;
                };
                if self.p.decls.get(decl).facts.contains(Facts::OPTIONAL) {
                    return None;
                }
                substitutions.insert(decl, actual);
            }
            let [stmt] = nodes.kids(body) else {
                return None;
            };
            let Node::Return {
                value: Some(result),
            } = nodes.get(*stmt)
            else {
                return None;
            };
            construction = result;
        }
        let Node::New { ctor, args, .. } = nodes.get(construction) else {
            return None;
        };
        let fields = self.layouts.get(&ctor)?;
        let args = nodes.list(args);
        if self.class != Some(self.p.decls.get(ctor).owner) || args.len() != fields.len() {
            return None;
        }
        fields
            .iter()
            .zip(args)
            .map(|(&field, &arg)| {
                let literal = match nodes.get(arg) {
                    Node::Local { local } => *substitutions.get(&local)?,
                    _ if self.scalar_literal(arg) => arg,
                    _ => return None,
                };
                Some((field, literal))
            })
            .collect()
    }

    fn static_value(&self, member: NodeId, decl: DeclId, members: &[NodeId]) -> Code {
        let unsupported = || self.unsupported(member, "nonconstant static property");
        let (init, value) = self.static_initializer(decl).ok_or_else(unsupported)?;
        if self.scalar_literal(value) {
            return self.render(value, &mut vec![]);
        }
        if let Some(fields) = self.static_fields(value, members) {
            let mut entries = vec![];
            for (field, arg) in fields {
                entries.push(format!(
                    "{}: {}",
                    self.names.get(field),
                    self.render(arg, &mut vec![])?
                ));
            }
            return Ok(format!("%__MODULE__{{{}}}", entries.join(", ")));
        }
        // Fold a direct read from an earlier constant in the same class.
        // Do not follow arbitrary references, cycles or user getters.
        let nodes = &self.p.nodes;
        if let Node::GetField { field, object } = nodes.get(value)
            && let Node::GetStatic { target } = nodes.get(object)
            && self.class == Some(self.p.decls.get(target).owner)
            && let Some((source, constructor)) = self.static_initializer(target)
            && let Some(fields) = self.static_fields(constructor, members)
            && let Some((_, arg)) = fields.into_iter().find(|(key, _)| *key == field)
        {
            let module = self.current;
            if std::iter::once(module.init)
                .chain(module.test_init)
                .flat_map(|block| nodes.kids(block))
                .take_while(|&&stmt| stmt != init)
                .any(|&stmt| stmt == source)
            {
                return self.render(arg, &mut vec![]);
            }
        }
        Err(unsupported())
    }

    // Static initializers disappear after folding. Elide only their private
    // factories and constructors, preserving calls and captures in live code.
    fn initializer_only_members(&self, members: &[NodeId]) -> HashSet<DeclId> {
        let nodes = &self.p.nodes;
        let mut candidates = HashSet::new();
        for &member in members {
            if let Node::StaticField { decl } = nodes.get(member)
                && let Some((_, value)) = self.static_initializer(decl)
            {
                match nodes.get(value) {
                    Node::CallFunction { callee, .. } => {
                        candidates.insert(callee);
                    }
                    Node::New { ctor, .. } => {
                        candidates.insert(ctor);
                    }
                    _ => {}
                }
            }
        }
        if candidates.is_empty() {
            return candidates;
        }
        let mut live = HashSet::new();
        let mut factories = Vec::new();
        for &member in members {
            if let Node::Function { decl, body, .. } = nodes.get(member)
                && candidates.contains(&decl)
                && self.p.decls.get(decl).facts.contains(Facts::PRIVATE)
            {
                factories.push((decl, body));
            } else {
                temper_tmpl::analysis::named(self.p, member, &mut |d| {
                    live.insert(d);
                });
            }
        }
        // A validated factory can only name its constructor.
        for (factory, body) in factories {
            temper_tmpl::analysis::named(self.p, body, &mut |d| {
                if self.p.decls.get(d).kind == DeclKind::Constructor {
                    if live.contains(&factory) {
                        live.insert(d);
                    } else {
                        candidates.insert(d);
                    }
                }
            });
        }
        candidates
            .retain(|&d| !live.contains(&d) && self.p.decls.get(d).facts.contains(Facts::PRIVATE));
        candidates
    }

    pub(crate) fn has_mutable_field(&self, members: &[NodeId]) -> bool {
        let p = self.p;
        members.iter().any(|&id| {
            matches!(p.nodes.get(id),
            Node::Field { decl } if self.mutable(decl))
        })
    }

    // The host owns one opaque value. Keep references and the shared heap
    // in the wrapper so a host method can only replace its own value.
    fn connected_class(&self, class: DeclId, members: &[NodeId]) -> Result<Vec<String>, String> {
        let p = self.p;
        let mutable = self.has_mutable_field(members);
        let identity = self.effects.needs_identity(class);
        let keys = match (mutable, identity) {
            (true, _) => ":temper_id",
            (false, true) => ":temper_id, :value",
            (false, false) => ":value",
        };
        let mut defs = vec![format!("defstruct [{keys}]")];
        let wrapper = self.connected_wrapper(self.current, class, mutable, members)?;
        if let Some((_, target)) = &wrapper {
            let id = if identity {
                "temper_id: reference(), "
            } else {
                ""
            };
            defs.push(format!("@type t :: %__MODULE__{{{id}value: {target}}}"));
        }
        let mut paths = HashSet::new();
        let map = self.module_prefix("Map");
        for &id in members {
            let (decl, params) = match p.nodes.get(id) {
                Node::Field { decl } if p.decls.get(decl).facts.contains(Facts::PRIVATE) => {
                    continue;
                }
                Node::Method { decl, params, .. } | Node::AbstractMethod { decl, params } => {
                    (decl, params)
                }
                _ => {
                    return Err(self.unsupported(
                        id,
                        "connected classes require private fields and instance methods",
                    ));
                }
            };
            if self.member_visibility(decl) == "defp"
                && p.decls.get(decl).kind != DeclKind::Constructor
            {
                continue;
            }
            let ctor = p.decls.get(decl).kind == DeclKind::Constructor;
            if !matches!(
                p.decls.get(decl).kind,
                DeclKind::Method | DeclKind::Constructor
            ) || !paths.insert(p.name(decl))
                || p.signature(decl).is_some_and(|s| s.bubbles)
            {
                return Err(self.unsupported(id, "connected member signature"));
            }
            let params = self
                .required_params(params)
                .ok_or_else(|| self.unsupported(id, "optional connected class parameters"))?;
            let mut args: Vec<_> = params
                .iter()
                .map(|&param| format!("input_{}", self.names.get(param)))
                .collect();
            let mut inputs = args.clone();
            if !ctor {
                inputs.insert(0, "value".into());
                args.insert(
                    0,
                    if mutable {
                        "%__MODULE__{temper_id: id}"
                    } else {
                        "%__MODULE__{value: value}"
                    }
                    .into(),
                );
            }
            if mutable {
                args.insert(0, "state".into());
            }
            let call = crate::connected::call(p, self.current, decl, &inputs, !ctor && !mutable)?;
            let body = match (ctor, mutable) {
                (true, true) => format!(
                    "value = {call}\nid = make_ref()\n{{%__MODULE__{{temper_id: id}}, {map}Map.put(state, id, value)}}"
                ),
                (true, false) => {
                    let key = if identity {
                        "temper_id: make_ref(), "
                    } else {
                        ""
                    };
                    format!("%__MODULE__{{{key}value: {call}}}")
                }
                (false, true) => format!(
                    "value = {map}Map.fetch!(state, id)\n{{result, updated}} = {call}\n{{result, {map}Map.put(state, id, updated)}}"
                ),
                (false, false) => call,
            };
            let visibility = self.member_visibility(decl);
            let name = self.member_name(decl);
            let spec = if !mutable && visibility == "def" {
                self.connected_spec(decl, &name, wrapper.as_ref())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            defs.push(format!(
                "{spec}{visibility} {name}({}) do\n{}\nend",
                args.join(", "),
                indent(&body)
            ));
        }
        Ok(defs)
    }

    pub(super) fn class_def(&self, id: NodeId, decl: DeclId, members: Kids) -> Code {
        let name = self.names.get(decl);
        if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(self.unsupported(id, format!("class name {name}")));
        }
        let class = Generator {
            class: Some(decl),
            helpers: &Default::default(),
            loop_defs: &Default::default(),
            needs_wrap: &std::cell::Cell::new(false),
            ..*self
        };
        let members = self.p.nodes.list(members);
        if temper_tmpl::host::uses_host(self.p, decl, &[crate::BACKEND.name]) {
            let defs = class.connected_class(decl, members)?;
            return class
                .finish_module(name, defs)
                .map(|s| s.trim_end().to_owned());
        }
        let initializer_only_members = class.initializer_only_members(members);
        let identity = self.effects.needs_identity(decl);
        let mut keys = vec![];
        if identity {
            keys.push(":temper_id".to_owned());
        }
        let mut vars = vec![];
        for &member in members {
            if let Node::Field { decl } = self.p.nodes.get(member) {
                if self.mutable(decl) {
                    vars.push(decl)
                } else {
                    keys.push(format!(":{}", self.names.get(decl)))
                }
            }
        }
        let mut defs = vec![];
        if self.p.decls.get(decl).kind == DeclKind::Class {
            defs.push(format!("defstruct [{}]", keys.join(", ")));
        }
        if !vars.is_empty() {
            let map = self.module_prefix("Map");
            for &field in &vars {
                let vis = self.member_visibility(field);
                let key = self.names.get(field);
                defs.push(format!(
                    r#"{vis} {key}(state, %__MODULE__{{temper_id: id}}) do
  fields = {map}Map.fetch!(state, id)
  {{{map}Map.fetch!(fields, :{key}), state}}
end

{vis} {key}(state, %__MODULE__{{temper_id: id}}, value) do
  fields = {map}Map.put({map}Map.fetch!(state, id), :{key}, value)
  {{nil, {map}Map.put(state, id, fields)}}
end"#
                ));
            }
        }
        for &member in members {
            match self.p.nodes.get(member) {
                Node::Field { .. } => continue,
                Node::StaticField { decl } => {
                    defs.push(format!(
                        "{} {}(), do: {}",
                        self.member_visibility(decl),
                        self.names.get(decl),
                        class.static_value(member, decl, members)?
                    ));
                }
                Node::Function { decl, params, body } | Node::Method { decl, params, body } => {
                    if initializer_only_members.contains(&decl) {
                        continue;
                    }
                    let receiver = self.receiver_name(name, member);
                    let locals = std::cell::RefCell::default();
                    let method = Generator {
                        receiver: &receiver,
                        ..class
                    };
                    let function = method.function(decl, member, &locals);
                    let mut args = self.parameters(params, true)?;
                    // Static decoders may not need their interchange context.
                    // Keep the public arity without binding unused parameters.
                    if matches!(self.p.nodes.get(member), Node::Function { .. })
                        && let Some(required) = self.required_params(params)
                    {
                        let mut used = HashSet::new();
                        walk(self.p, body, &mut |n| {
                            if let Node::Local { local } | Node::Assign { local, .. } =
                                self.p.nodes.get(n)
                            {
                                used.insert(local);
                            }
                        });
                        for (arg, param) in args.iter_mut().zip(required) {
                            if !used.contains(&param) {
                                *arg = "_".into();
                            }
                        }
                    }
                    let ctor = self.p.decls.get(decl).kind == DeclKind::Constructor;
                    if !ctor && matches!(self.p.nodes.get(member), Node::Method { .. }) {
                        let mut used = false;
                        walk(self.p, body, &mut |n| {
                            used |= matches!(self.p.nodes.get(n), Node::This {})
                        });
                        args.insert(
                            0,
                            if used {
                                format!("%__MODULE__{{}} = {receiver}")
                            } else {
                                "%__MODULE__{}".into()
                            },
                        );
                    }
                    if function.threaded {
                        args.insert(0, function.heap.into());
                    }
                    let head = format!(
                        "{} {}",
                        self.member_visibility(decl),
                        class.member_name(decl)
                    );
                    defs.push(if ctor {
                        let body = function.constructor(body, !vars.is_empty(), identity)?;
                        format!("{head}({}) do\n{body}\nend", args.join(", "))
                    } else {
                        function.definition(&head, params, &args, body)?
                    });
                }
                _ => return Err(self.unsupported(member, self.p.nodes.kind(member).name())),
            }
        }
        class
            .finish_module(name, defs)
            .map(|s| s.trim_end().to_owned())
    }

    pub(super) fn member_visibility(&self, decl: DeclId) -> &'static str {
        let facts = self.p.decls.get(decl).facts;
        if facts.contains(Facts::PRIVATE) || facts.contains(Facts::PROTECTED) {
            "defp"
        } else {
            "def"
        }
    }

    // A single struct update is equivalent to sequential assignments only
    // when no right-hand side can observe the new fields or write a local.
    fn constructor_fields(&self, statements: &[NodeId]) -> Result<Vec<String>, String> {
        let nodes = &self.p.nodes;
        let mut seen = HashSet::new();
        let mut fields = Vec::new();
        for &stmt in statements {
            let Node::SetField {
                field,
                object,
                value,
            } = nodes.get(stmt)
            else {
                break;
            };
            if !matches!(nodes.get(object), Node::This {})
                || self.mutable(field)
                || !seen.insert(field)
                || !(self.scalar_literal(value) || matches!(nodes.get(value), Node::Local { .. }))
            {
                break;
            }
            fields.push(format!(
                "{}: {}",
                self.names.get(field),
                self.render(value, &mut vec![])?
            ));
        }
        Ok(fields)
    }

    fn constructor_arm(&self, block: Option<NodeId>) -> Result<Option<String>, String> {
        let statements = block.map_or(&[][..], |b| self.p.nodes.kids(b));
        let fields = self.constructor_fields(statements)?;
        Ok(if fields.len() != statements.len() {
            None
        } else if fields.is_empty() {
            Some(self.receiver.into())
        } else {
            Some(format!("%{{{} | {}}}", self.receiver, fields.join(", ")))
        })
    }

    fn constructor(&self, body: NodeId, mutable: bool, identity: bool) -> Code {
        let receiver = self.receiver;
        let mut fields = vec![];
        if identity {
            fields.push("temper_id: make_ref()".to_owned());
        }
        let mut statements = self.p.nodes.kids(body);
        let mut setup = Vec::new();
        if !mutable && !self.threaded {
            // The frontend evaluates parameter defaults before assigning
            // fields. Keep those bindings in order and defer creation of
            // an unobservable receiver until its first use.
            if !identity {
                while let Some((&id, rest)) = statements.split_first() {
                    if !matches!(
                        self.p.nodes.get(id),
                        Node::Let { init: Some(_), .. } | Node::Assign { .. }
                    ) {
                        break;
                    }
                    let mut observes_receiver = false;
                    walk(self.p, id, &mut |node| {
                        observes_receiver |= matches!(self.p.nodes.get(node), Node::This {});
                    });
                    if observes_receiver {
                        break;
                    }
                    setup.push(self.stmt(id, None)?);
                    statements = rest;
                }
            }
            let initial = self.constructor_fields(statements)?;
            statements = &statements[initial.len()..];
            fields.extend(initial);
            if statements.is_empty() {
                setup.push(format!("%__MODULE__{{{}}}", fields.join(", ")));
                return Ok(indent(&setup.join("\n")));
            }
        }
        let mut lines = vec![];
        let mut result = self.result(receiver);
        for (i, &id) in statements.iter().enumerate() {
            match self.p.nodes.get(id) {
                Node::SetField {
                    field,
                    object,
                    value,
                } if !self.mutable(field) && matches!(self.p.nodes.get(object), Node::This {}) => {
                    let value = self.eval(value, &mut lines)?;
                    lines.push(format!(
                        "{receiver} = %{{{receiver} | {}: {}}}",
                        self.names.get(field),
                        value
                    ))
                }
                Node::If { cond, then, els }
                    if !mutable
                        && !self.threaded
                        && let Some(yes) = self.constructor_arm(Some(then))?
                        && let Some(no) = self.constructor_arm(els)? =>
                {
                    let test = self.eval(cond, &mut lines)?;
                    let branch =
                        format!("if {test} do\n{}\nelse\n{}\nend", indent(&yes), indent(&no));
                    if i + 1 == statements.len() {
                        result = branch;
                    } else {
                        lines.push(format!("{receiver} = {branch}"));
                    }
                }
                Node::Return { value: None } => break,
                _ => lines.push(self.stmt(id, None)?),
            }
        }
        lines.push(result);
        setup.push(format!("{receiver} = %__MODULE__{{{}}}", fields.join(", ")));
        let mut code = setup.join("\n") + "\n";
        if mutable {
            let state = self.heap;
            code.push_str(&format!(
                "{state} = {}Map.put({state}, {receiver}.temper_id, %{{}})\n",
                self.module_prefix("Map")
            ));
        }
        code.push_str(&lines.join("\n"));
        Ok(indent(&code))
    }
}
