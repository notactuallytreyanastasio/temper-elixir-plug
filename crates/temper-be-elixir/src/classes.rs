//! Class modules. A fresh reference distinguishes equal-looking instances.
//! Immutable fields live in the struct. Only mutable fields need indirection.
use super::{Code, Generator, indent};
use temper_tmpl::{DeclId, DeclKind, Facts, Kids, Node, NodeId, analysis::walk};

impl Generator<'_> {
    pub(super) fn class_type(&self, id: NodeId, ty: temper_tmpl::TypeId) -> Code {
        let Some(d) = temper_tmpl::analysis::nominal_decl(self.p, ty) else {
            return Err(self.unsupported(id, "non-class type check"));
        };
        if !self.local_class(d) || !self.p.decls.type_params(d).is_empty() {
            return Err(self.unsupported(id, "external or generic type check"));
        }
        Ok(format!("{}.{}", self.root, self.names.get(d)))
    }

    pub(super) fn local_member(&self, member: DeclId) -> bool {
        self.local_class(self.p.decls.get(member).owner)
    }

    fn local_class(&self, owner: DeclId) -> bool {
        self.p.modules[0]
            .items
            .iter()
            .any(|&id| matches!(self.p.nodes.get(id), Node::Class { decl, .. } if decl == owner))
    }

    // Calls within the defining class must be local to reach defp.
    fn member_name(&self, member: DeclId) -> String {
        let d = self.p.decls.get(member);
        let name = if d.kind == DeclKind::Constructor {
            "new"
        } else {
            self.names.get(member)
        };
        if self.class == Some(d.owner) {
            name.to_string()
        } else {
            format!("{}.{}.{name}", self.root, self.names.get(d.owner))
        }
    }

    pub(super) fn call_member(&self, member: DeclId, receiver: Option<NodeId>, args: Kids) -> Code {
        let mut values = vec![];
        if let Some(receiver) = receiver {
            values.push(self.expr(receiver)?)
        }
        values.extend(self.args(args)?);
        Ok(format!(
            "{}({})",
            self.member_name(member),
            values.join(", ")
        ))
    }

    fn mutable(&self, d: DeclId) -> bool {
        self.p.decls.get(d).facts.contains(Facts::VAR)
    }

    pub(super) fn read_field(&self, field: DeclId, object: NodeId) -> Code {
        let recv = self.expr(object)?;
        if self.mutable(field) {
            Ok(format!("{}({recv})", self.member_name(field)))
        } else {
            let name = self.names.get(field);
            match self.p.nodes.get(object) {
                Node::This {} | Node::Local { .. } | Node::GetModuleLet { .. } => {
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
    ) -> Code {
        if !self.local_member(field) || !self.mutable(field) {
            return Err(self.unsupported(id, "field assignment outside a supported constructor"));
        }
        Ok(format!(
            "{}({}, {})",
            self.member_name(field),
            self.expr(object)?,
            self.expr(value)?
        ))
    }

    pub(super) fn class_def(&self, id: NodeId, decl: DeclId, members: Kids) -> Code {
        // A marker interface has no dispatch table. Only a concrete class
        // can be the target of a runtime type test in this subset.
        if !self.p.decls.supers(decl).iter().all(|&ty| {
            let Some(parent) = temper_tmpl::analysis::nominal_decl(self.p, ty) else {
                return false;
            };
            self.p.modules[0].items.iter().any(|&item| {
                matches!(self.p.nodes.get(item),
                Node::Interface { decl, members } if decl == parent && members.is_empty())
            })
        }) {
            return Err(self.unsupported(id, "class supertypes"));
        }
        let name = self.names.get(decl);
        if !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Err(self.unsupported(id, format!("class name {name}")));
        }
        let class = Generator {
            class: Some(decl),
            needs_wrap: Default::default(),
            ..*self
        };
        let members = self.p.nodes.list(members);
        let mut keys = vec![":temper_id".to_owned()];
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
        let mut defs = vec![format!("defstruct [{}]", keys.join(", "))];
        if !vars.is_empty() {
            defs.push(MUTABLE.into());
            for &field in &vars {
                let vis = self.member_visibility(field);
                let key = self.names.get(field);
                defs.push(format!(
                    r#"{vis} {key}(%__MODULE__{{}} = object), do: Map.fetch!(temper_fields(object), :{key})

{vis} {key}(%__MODULE__{{}} = object, value) do
  fields = Map.put(temper_fields(object), :{key}, value)
  Process.put({{__MODULE__, object.temper_id}}, fields)
  nil
end"#
                ));
            }
        }
        for &member in members {
            match self.p.nodes.get(member) {
                Node::Field { .. } => continue,
                Node::Function { decl, params, body } => {
                    defs.push(format!(
                        "{} {}({}) do\n{}\nend",
                        self.member_visibility(decl),
                        class.member_name(decl),
                        self.parameters(params)?.join(", "),
                        class.body(body)?
                    ));
                }
                Node::Method { decl, params, body } => {
                    let mut args = self.parameters(params)?;
                    let body = if self.p.decls.get(decl).kind == DeclKind::Constructor {
                        class.constructor(body, !vars.is_empty())?
                    } else {
                        let mut used = false;
                        walk(self.p, body, &mut |n| {
                            used |= matches!(self.p.nodes.get(n), Node::This {})
                        });
                        args.insert(
                            0,
                            if used {
                                "%__MODULE__{} = temper_this".into()
                            } else {
                                "%__MODULE__{}".into()
                            },
                        );
                        class.body(body)?
                    };
                    defs.push(format!(
                        "{} {}({}) do\n{body}\nend",
                        self.member_visibility(decl),
                        class.member_name(decl),
                        args.join(", ")
                    ));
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

    fn constructor(&self, body: NodeId, mutable: bool) -> Code {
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
            let mut fields = vec!["temper_id: make_ref()".to_owned()];
            for &id in nodes.kids(body) {
                if let Node::SetField { field, value, .. } = nodes.get(id) {
                    fields.push(format!("{}: {}", self.names.get(field), self.expr(value)?));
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
                    lines.push(format!(
                        "temper_this = %{{temper_this | {}: {}}}",
                        self.names.get(field),
                        self.expr(value)?
                    ))
                }
                Node::Return { value: None } => break,
                _ => lines.push(self.stmt(id, None)?),
            }
        }
        lines.push("temper_this".into());
        let mut code = "temper_this = %__MODULE__{temper_id: make_ref()}\n".to_owned();
        let init = lines.join("\n");
        if mutable {
            // Drop partial state when a constructor bubbles or panics.
            code.push_str(&format!(
                r#"Process.put({{__MODULE__, temper_this.temper_id}}, %{{}})
try do
{}
catch
  kind, reason ->
    temper_release(temper_this)
    :erlang.raise(kind, reason, __STACKTRACE__)
end"#,
                indent(&init)
            ));
        } else {
            code.push_str(&init)
        }
        Ok(indent(&code))
    }
}

// The owning BEAM process is the isolation boundary. No process per
// object, global ETS table, or synchronous message to self on re-entry.
const MUTABLE: &str = r#"defp temper_fields(%__MODULE__{temper_id: id}) do
  Process.get({__MODULE__, id}) || raise ArgumentError, "foreign or released Temper object"
end

def temper_release(%__MODULE__{temper_id: id}) do
  Process.delete({__MODULE__, id})
  nil
end"#;
