//! Temper interface implementations become Elixir protocols. The
//! protocol receiver always comes first, even when a method threads state.
use super::{Code, Generator, indent};
use temper_tmpl::{
    DeclId, DeclKind, Facts, Kids, Node, NodeId,
    analysis::{ancestors, fun_apply, nominal_decl},
};

impl Generator<'_> {
    // Lookup by declaration, including aliases of exported interfaces.
    // @fun values use native functions and have no dispatch table.
    pub(super) fn interface_members(&self, target: DeclId) -> Option<Kids> {
        if self.p.decls.get(target).facts.contains(Facts::FUN) {
            return None;
        }
        self.imports.interfaces.get(&target).copied().or_else(|| {
            self.current
                .all_items()
                .find_map(|item| match self.p.nodes.get(item) {
                    Node::Interface { decl, members } if decl == target => Some(members),
                    _ => None,
                })
        })
    }

    // Marker interfaces and static namespaces have no impl_for/1.
    pub(super) fn dispatch_protocol(&self, ty: temper_tmpl::TypeId) -> Option<String> {
        let target = nominal_decl(self.p, ty)?;
        let members = self.interface_members(target)?;
        (!self.static_only(members)).then(|| self.module_name(target))
    }

    // Static functions and constants never take a dispatch receiver.
    // A purely static interface needs a module but no protocol or impl.
    pub(super) fn static_only(&self, members: Kids) -> bool {
        self.p.nodes.list(members).iter().all(|&id| {
            matches!(
                self.p.nodes.get(id),
                Node::StaticField { .. } | Node::Function { .. }
            )
        })
    }

    // Mix consolidates library protocols before loading test/*.exs. Only
    // implementations added by those scripts need late dispatch.
    pub(crate) fn extends_protocol_in_tests(&self) -> bool {
        let p = self.p;
        let module = self.current;
        module.test_items.iter().any(|&item| {
            let Node::Class { decl, .. } = p.nodes.get(item) else {
                return false;
            };
            ancestors(p, decl).into_iter().any(|parent| {
                let in_library = self.imports.interfaces.contains_key(&parent)
                    || module.items.iter().any(|&id| {
                        matches!(p.nodes.get(id), Node::Interface {decl, ..} if decl == parent)
                    });
                in_library
                    && self
                        .interface_members(parent)
                        .is_some_and(|m| !self.static_only(m))
            })
        })
    }

    // ancestors skips non-nominal bounds. Validate each direct edge first
    // so an unknown parent cannot silently disappear from dispatch.
    pub(super) fn check_parents(&self, id: NodeId, decl: DeclId) -> Result<(), String> {
        let p = self.p;
        for &ty in p.decls.supers(decl) {
            if self.core_type(ty, "std/json.type JsonAdapter") {
                continue;
            }
            if nominal_decl(p, ty)
                .and_then(|d| self.interface_members(d))
                .is_none()
            {
                return Err(self.unsupported(id, "class supertypes"));
            }
        }
        Ok(())
    }

    // @fun values are BEAM functions. The typed IR carries the substituted
    // argument types and uses CallValue for invocation.
    pub(super) fn check_function_interface(
        &self,
        id: NodeId,
        decl: DeclId,
        members: Kids,
    ) -> Result<(), String> {
        let p = self.p;
        if p.decls.supers(decl).is_empty()
            && let [member] = p.nodes.list(members)
            && let Node::AbstractMethod { decl: method, .. } = p.nodes.get(*member)
            && fun_apply(p, decl) == Some(method)
            && let Some(sig) = p.signature(method)
            && !sig.bubbles
            && !sig.optional.contains(&true)
        {
            return Ok(());
        }
        Err(self.unsupported(
            id,
            "functional interface with inheritance, optional arguments or bubbles",
        ))
    }

    // Only an explicit host binding may give unrelated BEAM terms a fallback.
    pub(crate) fn render_protocol(name: &str, methods: &str, fallback: Option<&str>) -> String {
        let Some(body) = fallback else {
            return format!("defprotocol {name} do\n{}\nend", indent(methods));
        };
        format!(
            "defprotocol {name} do\n  @fallback_to_any true\n{}\nend\n\ndefimpl {name}, for: Any do\n{}\nend",
            indent(methods),
            indent(body)
        )
    }

    pub(super) fn protocol(&self, id: NodeId, decl: DeclId, members: Kids) -> Code {
        let p = self.p;
        let name = self.names.get(decl);
        let mut methods = Vec::new();
        let mut defaults = Vec::new();
        let scope = Generator {
            class: Some(decl),
            helpers: &Default::default(),
            loop_defs: &Default::default(),
            needs_wrap: &std::cell::Cell::new(false),
            ..*self
        };
        for &item in p.nodes.list(members) {
            // Static functions share the companion module with default
            // bodies. They have no protocol receiver or per-class override.
            if let Node::Function {
                decl: method,
                params,
                body,
            } = p.nodes.get(item)
            {
                let locals = std::cell::RefCell::default();
                let function = scope.function(method, item, &locals);
                let mut args = self.parameters(params, true)?;
                if function.threaded {
                    args.insert(0, function.heap.into());
                }
                let head = format!(
                    "{} {}",
                    self.member_visibility(method),
                    self.names.get(method)
                );
                defaults.push(function.definition(&head, params, &args, body)?);
                continue;
            }
            let (Node::AbstractMethod {
                decl: method,
                params,
            }
            | Node::Method {
                decl: method,
                params,
                ..
            }) = p.nodes.get(item)
            else {
                return Err(self.unsupported(id, "Interface"));
            };
            let d = p.decls.get(method);
            if d.facts.contains(Facts::PRIVATE)
                || d.facts.contains(Facts::PROTECTED)
                || !name.starts_with(|c: char| c.is_ascii_uppercase())
                || p.signature(method)
                    .is_none_or(|sig| sig.optional.iter().any(|&opt| opt))
            {
                return Err(self.unsupported(id, "Interface"));
            }
            let args = self.protocol_args(method, p.nodes.list(params).len());
            methods.push(format!(
                "def {}({})",
                self.names.get(method),
                args.join(", ")
            ));
            if let Node::Method { body, .. } = p.nodes.get(item) {
                let receiver = self.receiver_name(name, item);
                let default = Generator {
                    receiver: &receiver,
                    ..scope
                };
                let locals = std::cell::RefCell::default();
                let function = default.function(method, item, &locals);
                let mut used = false;
                temper_tmpl::analysis::walk(p, body, &mut |n| {
                    used |= matches!(p.nodes.get(n), Node::This {})
                });
                let mut args = self.parameters(params, false)?;
                args.insert(
                    0,
                    if used {
                        receiver.clone()
                    } else {
                        "_receiver".into()
                    },
                );
                if function.threaded {
                    args.insert(0, function.heap.into());
                }
                let head = format!("def {}", self.names.get(method));
                defaults.push(function.definition(&head, params, &args, body)?);
            }
        }
        let mut code = Self::render_protocol(name, &methods.join("\n"), None);
        if !defaults.is_empty() {
            code.push_str("\n\n");
            code.push_str(
                scope
                    .finish_module(&format!("{name}.Defaults"), defaults)?
                    .trim_end(),
            );
        }
        Ok(code)
    }

    fn protocol_args(&self, method: DeclId, count: usize) -> Vec<String> {
        let mut args = vec!["receiver".to_owned()];
        if self.effects.needs(method) {
            args.push("state".into());
        }
        args.extend((1..=count).map(|n| format!("arg{n}")));
        args
    }

    pub(super) fn implementations(
        &self,
        id: NodeId,
        class: DeclId,
        members: Kids,
    ) -> Result<Vec<String>, String> {
        let p = self.p;
        let mut defs = Vec::new();
        let concrete = self.names.get(class);
        self.check_parents(id, class)?;
        for parent in ancestors(p, class) {
            if self.qname(parent) == "std/json.type JsonAdapter" {
                // External adapters dispatch on the struct module. Reject
                // implementations that do not use the expected state ABI.
                for (name, threaded) in [("encode_to_json", true), ("decode_from_json", false)] {
                    if !p.nodes.list(members).iter().any(|&item| matches!(p.nodes.get(item),
                        Node::Method {decl,..} if self.names.get(decl)==name && self.effects.needs(decl)==threaded)) {
                        return Err(self.unsupported(id, "JSON adapter method calling convention"));
                    }
                }
                continue;
            }
            let abstract_members = self
                .interface_members(parent)
                .ok_or_else(|| self.unsupported(id, "class supertypes"))?;
            if self.static_only(abstract_members) {
                continue;
            }
            let mut methods = Vec::new();
            for &item in p.nodes.list(abstract_members) {
                if matches!(p.nodes.get(item), Node::Function { .. }) {
                    continue;
                }
                let (Node::AbstractMethod {
                    decl: method,
                    params,
                }
                | Node::Method {
                    decl: method,
                    params,
                    ..
                }) = p.nodes.get(item)
                else {
                    return Err(self.unsupported(item, "Interface"));
                };
                let target = crate::state::implementation(p, class, members, method)
                    .ok_or_else(|| self.unsupported(item, "unresolved interface override"))?;
                // A dependency already emitted its protocol without a heap argument.
                if self.imports.interfaces.contains_key(&parent) && self.effects.needs(target) {
                    return Err(self.unsupported(item, "stateful imported protocol implementation"));
                }
                let args = self.protocol_args(method, p.nodes.list(params).len());
                let head = format!("def {}({})", self.names.get(method), args.join(", "));
                let mut actual = vec!["receiver".to_owned()];
                if self.effects.needs(target) {
                    actual.insert(0, "state".into());
                }
                actual.extend(
                    args.iter()
                        .skip(1 + usize::from(self.effects.needs(method)))
                        .cloned(),
                );
                let name = self.names.get(target);
                let call =
                    if p.decls.get(target).kind == DeclKind::Field && !self.effects.needs(target) {
                        format!("receiver.{name}")
                    } else if p.is_virtual(target) {
                        let owner = self.module_name(p.decls.get(target).owner);
                        format!("{owner}.Defaults.{name}({})", actual.join(", "))
                    } else {
                        format!("{concrete}.{name}({})", actual.join(", "))
                    };
                let result = if self.effects.needs(method) && !self.effects.needs(target) {
                    let call = if p.signature(target).is_some_and(|s| s.bubbles) {
                        format!(
                            "(try do {call} catch :temper_bubble -> throw({{:temper_bubble, state}}) end)"
                        )
                    } else {
                        call
                    };
                    format!("{{{call}, state}}")
                } else {
                    call
                };
                methods.push(format!("{head}, do: {result}"));
            }
            let protocol = self.module_name(parent);
            defs.push(format!(
                "defimpl {protocol}, for: {concrete} do\n{}\nend",
                indent(&methods.join("\n\n"))
            ));
        }
        Ok(defs)
    }
}
