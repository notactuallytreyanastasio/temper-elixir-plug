//! Class modules. Only mutable handles and identity comparisons need references.
//! Immutable fields live in the struct. Only mutable fields need indirection.
use super::{Code, Generator, indent};
use std::collections::HashSet;
use temper_tmpl::{DeclId, DeclKind, Facts, Kids, Node, NodeId, analysis::walk};

impl Generator<'_> {
    pub(super) fn implements(&self, class: DeclId, tag: DeclId) -> bool {
        temper_tmpl::analysis::ancestors(self.p, class).contains(&tag)
    }

    pub(super) fn class_type(&self, id: NodeId, ty: temper_tmpl::TypeId) -> Code {
        let Some(d) = temper_tmpl::analysis::nominal_decl(self.p, ty) else {
            return Err(self.unsupported(id, "non-class type check"));
        };
        if !self.local_class(d) || !self.p.decls.type_params(d).is_empty() {
            return Err(self.unsupported(id, "external or generic type check"));
        }
        Ok(self.module_name(d))
    }

    pub(super) fn module_name(&self, decl: DeclId) -> String {
        if self.class == Some(decl) {
            return "__MODULE__".into();
        }
        let name = self.names.get(decl);
        let mut modules = self.modules.borrow_mut();
        if !modules.defined.contains(&decl) {
            modules.forward.insert(name.into(), decl);
        }
        name.into()
    }

    pub(super) fn local_member(&self, member: DeclId) -> bool {
        let owner = self.p.decls.get(member).owner;
        self.local_class(owner)
            || (self.p.is_virtual(member)
                && !self.p.decls.get(owner).facts.contains(Facts::FUN)
                && self.p.modules[0].all_items().any(
                    |id| matches!(self.p.nodes.get(id),Node::Interface{decl,..} if decl == owner),
                ))
    }

    fn local_class(&self, owner: DeclId) -> bool {
        self.p.modules[0]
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
        if !self.local_member(field) || !self.mutable(field) {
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
        let module = &self.p.modules[0];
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
    fn static_fields(&self, value: NodeId) -> Option<Vec<(DeclId, NodeId)>> {
        let nodes = &self.p.nodes;
        let Node::New { ctor, args, .. } = nodes.get(value) else {
            return None;
        };
        let fields = self.layouts.get(&ctor)?;
        let args = nodes.list(args);
        if self.class != Some(self.p.decls.get(ctor).owner)
            || args.len() != fields.len()
            || !args.iter().all(|&id| self.scalar_literal(id))
        {
            return None;
        }
        Some(fields.iter().copied().zip(args.iter().copied()).collect())
    }

    fn static_value(&self, member: NodeId, decl: DeclId) -> Code {
        let unsupported = || self.unsupported(member, "nonconstant static property");
        let (init, value) = self.static_initializer(decl).ok_or_else(unsupported)?;
        if self.scalar_literal(value) {
            return self.render(value, &mut vec![]);
        }
        if let Some(fields) = self.static_fields(value) {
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
            && let Some(fields) = self.static_fields(constructor)
            && let Some((_, arg)) = fields.into_iter().find(|(key, _)| *key == field)
        {
            let module = &self.p.modules[0];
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

    pub(super) fn class_def(&self, id: NodeId, decl: DeclId, members: Kids) -> Code {
        let name = self.names.get(decl);
        if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(self.unsupported(id, format!("class name {name}")));
        }
        let class = Generator {
            class: Some(decl),
            helpers: &Default::default(),
            needs_wrap: &std::cell::Cell::new(false),
            ..*self
        };
        let members = self.p.nodes.list(members);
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
                        class.static_value(member, decl)?
                    ));
                }
                Node::Function { decl, params, body } | Node::Method { decl, params, body } => {
                    let receiver = self.receiver_name(name, member);
                    let locals = std::cell::RefCell::default();
                    let method = Generator {
                        receiver: &receiver,
                        ..class
                    };
                    let function = method.function(decl, member, &locals);
                    let mut args = self.parameters(params, true)?;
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

    fn member_visibility(&self, decl: DeclId) -> &'static str {
        let facts = self.p.decls.get(decl).facts;
        if facts.contains(Facts::PRIVATE) || facts.contains(Facts::PROTECTED) {
            "defp"
        } else {
            "def"
        }
    }

    fn constructor(&self, body: NodeId, mutable: bool, identity: bool) -> Code {
        let receiver = self.receiver;
        let mut fields = vec![];
        if identity {
            fields.push("temper_id: make_ref()".to_owned());
        }
        // Primary constructors commonly copy their parameters directly.
        // No intermediate instance is observable in this case.
        let nodes = &self.p.nodes;
        if !mutable
            && nodes.kids(body).iter().all(|&id| {
                let Node::SetField { object, value, .. } = nodes.get(id) else {
                    return false;
                };
                matches!(nodes.get(object), Node::This {})
                    && matches!(nodes.get(value), Node::Local { .. })
            })
        {
            for &id in nodes.kids(body) {
                if let Node::SetField { field, value, .. } = nodes.get(id) {
                    fields.push(format!(
                        "{}: {}",
                        self.names.get(field),
                        self.render(value, &mut vec![])?
                    ));
                }
            }
            return Ok(indent(&format!("%__MODULE__{{{}}}", fields.join(", "))));
        }
        let mut lines = vec![];
        for &id in self.p.nodes.kids(body) {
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
                Node::Return { value: None } => break,
                _ => lines.push(self.stmt(id, None)?),
            }
        }
        lines.push(self.result(receiver));
        let mut code = format!("{receiver} = %__MODULE__{{{}}}\n", fields.join(", "));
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
