#[path = "actors.rs"]
mod actors;
#[path = "ascii.rs"]
mod ascii;
#[path = "bit_vector.rs"]
mod bit_vector;
#[path = "bounds.rs"]
mod bounds;
#[path = "builders.rs"]
mod builders;
#[path = "classes.rs"]
mod classes;
#[path = "clauses.rs"]
mod clauses;
#[path = "collections.rs"]
mod collections;
#[path = "date.rs"]
mod date;
#[path = "deque.rs"]
mod deque;
#[path = "each.rs"]
mod each;
#[path = "expressions.rs"]
mod expressions;
#[path = "exunit.rs"]
mod exunit;
#[path = "floats.rs"]
mod floats;
#[path = "json.rs"]
mod json;
#[path = "list_builders.rs"]
mod list_builders;
#[path = "map_builders.rs"]
mod map_builders;
#[path = "maps.rs"]
mod maps;
#[path = "protocols.rs"]
mod protocols;
#[path = "regex.rs"]
mod regex;
pub(crate) use maps::MapUpdate;
#[path = "jumps.rs"]
mod jumps;
#[path = "loops.rs"]
mod loops;
#[path = "recursion.rs"]
mod recursion;
#[path = "updates.rs"]
pub(crate) mod updates;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

use temper_tmpl::analysis::walk;
use temper_tmpl::{DeclId, Facts, Kids, Module, Node, NodeId, Program, QNames, naming::NameMap};

// A nested defmodule introduces its own short name from that point on.
// Only references emitted before the definition need an explicit alias.
#[derive(Default)]
pub(crate) struct Modules {
    defined: HashSet<DeclId>,
    forward: BTreeMap<String, DeclId>,
    alias_root: bool,
}
pub struct Generator<'a> {
    pub host_types: &'a std::cell::OnceCell<crate::connected::HostTypes>,
    pub runs_type_errors: bool,
    pub ordered_maps: &'a maps::MapOrder,
    pub assigned: &'a HashSet<DeclId>,
    pub bound: Option<bounds::Bound>,
    pub binary_sizes: &'a [DeclId],
    pub joins: &'a HashSet<DeclId>,
    pub unstable: &'a HashSet<DeclId>,
    pub effects: &'a crate::state::Effects,
    pub layouts: &'a updates::Layouts,
    pub threaded: bool,
    pub p: &'a Program,
    pub current: &'a Module,
    pub imports: &'a crate::imports::Imports,
    pub names: &'a NameMap,
    pub testing: Option<(&'a str, &'a temper_tmpl::analysis::TestParts)>,
    pub root: &'a str,
    pub class: Option<DeclId>,
    pub receiver: &'a str,
    pub heap: &'static str,
    pub cse: &'a RefCell<crate::cse::Plan>,
    pub locals: &'a RefCell<HashSet<String>>,
    pub modules: &'a RefCell<Modules>,
    pub from_classes: &'a HashSet<DeclId>,
    pub from_functions: &'a HashSet<DeclId>,
    pub qnames: &'a QNames,
    pub helpers: &'a RefCell<BTreeSet<&'static str>>,
    pub loops: &'a RefCell<Vec<recursion::Frame>>,
    pub loop_defs: &'a RefCell<Vec<(String, String)>>,
    pub loop_owner: &'a str,
    pub needs_wrap: &'a std::cell::Cell<bool>,
}

type Code = Result<String, String>;

pub(crate) fn indent(text: &str) -> String {
    text.lines()
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("  {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn string_escapes_directional_controls_only() {
    for code in [0x61c, 0x200e, 0x200f]
        .into_iter()
        .chain(0x202a..=0x202e)
        .chain(0x2066..=0x2069)
    {
        let c = char::from_u32(code).unwrap();
        assert_eq!(
            string(&format!("אב{c}a")),
            format!("\"אב\\u{{{code:x}}}a\"")
        );
    }
}

pub(crate) fn string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '\\' | '#' => {
                out.push('\\');
                out.push(c)
            }
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            // Keep Unicode Bidi_Control characters out of the source while
            // preserving their UTF-8 bytes in the resulting Elixir binary.
            '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

impl Generator<'_> {
    fn unsupported(&self, id: NodeId, what: impl std::fmt::Display) -> String {
        let at = self
            .p
            .location(self.p.nodes.span(id))
            .map(|s| format!(" at {s}"))
            .unwrap_or_default();
        format!("not yet in the Elixir backend: {what}{at}")
    }

    fn initializer(&self, decl: DeclId) -> Option<NodeId> {
        let nodes = &self.p.nodes;
        let module = self.current;
        std::iter::once(module.init)
            .chain(module.test_init)
            .flat_map(|id| nodes.kids(id))
            .find_map(|&n| match nodes.get(n) {
                Node::InitLet { target, value } if target == decl => Some(value),
                _ => None,
            })
    }

    pub(crate) fn console(&self, decl: DeclId) -> bool {
        let nodes = &self.p.nodes;
        let Some(Node::CallFunction { callee, args, .. }) =
            self.initializer(decl).map(|id| nodes.get(id))
        else {
            return false;
        };
        self.qname(callee) == "core.getConsole()"
            && nodes
                .list(args)
                .iter()
                .all(|&a| matches!(nodes.get(a), Node::Omitted {}))
    }

    pub(super) fn literal_return(&self, body: NodeId) -> Option<Code> {
        let [stmt] = self.p.nodes.kids(body) else {
            return None;
        };
        let Node::Return { value: Some(value) } = self.p.nodes.get(*stmt) else {
            return None;
        };
        self.scalar_literal(value)
            .then(|| self.eval(value, &mut vec![]))
    }

    pub(crate) fn scalar_literal(&self, value: NodeId) -> bool {
        matches!(
            self.p.nodes.get(value),
            Node::Int32Lit { .. }
                | Node::Int64Lit { .. }
                | Node::Float64Lit { .. }
                | Node::StringLit { .. }
                | Node::BoolLit { .. }
                | Node::TypeValue { .. }
                | Node::Null {}
        )
    }

    // Widening a scalar to an interface or nullable type adds no work at
    // runtime. Stop at any other operation, including a checked cast.
    fn module_scalar(&self, mut value: NodeId) -> bool {
        while let Node::Upcast { value: inner } | Node::AsNullable { value: inner } =
            self.p.nodes.get(value)
        {
            value = inner;
        }
        self.scalar_literal(value)
    }

    // A known layout proves the constructor only copies its arguments
    // and has no observable identity. Never replay computed arguments.
    fn literal_list(&self, value: NodeId) -> bool {
        let n = &self.p.nodes;
        let source = match n.get(value) {
            Node::Upcast { value } => value,
            _ => value,
        };
        let Node::ListLit { items } = n.get(source) else {
            return false;
        };
        n.list(items).iter().all(|&item| match n.get(item) {
            Node::New { ctor, args, .. } => {
                let args = n.list(args);
                self.layouts
                    .get(&ctor)
                    .is_some_and(|fields| fields.len() == args.len())
                    && args.iter().all(|&arg| self.module_scalar(arg))
            }
            _ => self.module_scalar(item),
        })
    }

    // Non-literal module bindings only needed during initialization are real locals.
    // In particular, reading a top-level object twice must not construct it twice.
    pub(crate) fn main_local(&self, decl: DeclId) -> bool {
        let facts = self.p.decls.get(decl).facts;
        !facts.contains(Facts::EXPORTED)
            && !self.assigned.contains(&decl)
            && !self.from_functions.contains(&decl)
            && !self.console(decl)
            && self
                .initializer(decl)
                .is_some_and(|value| !self.scalar_literal(value))
    }

    pub(super) fn dependency_slot(&self, decl: DeclId) -> Option<String> {
        // Public library snapshots can be merged with sibling snapshots.
        // Keep private heaps and test-only locals on their existing keys.
        let qualified = !self.current.path.is_empty() && self.p.modules.len() > 1
            || self.effects.public_state && self.current.items.iter().any(|&item|
                matches!(self.p.nodes.get(item), Node::ModuleLet { decl: d } if d == decl));
        let owner = self.testing.map_or(self.root, |(library, _)| library);
        qualified.then(|| format!("{{{owner}, :{}}}", self.names.get(decl)))
    }

    // Nested modules can shadow the runtime modules used by the backend.
    fn module_prefix(&self, name: &str) -> &'static str {
        if self.names.has_name(name) {
            "Elixir."
        } else {
            ""
        }
    }

    fn available_function(&self, target: DeclId) -> bool {
        self.imports.symbols.contains_key(&target)
            || self.current.all_items().any(
                |id| matches!(self.p.nodes.get(id), Node::Function { decl, .. } | Node::BodilessFunction { decl, .. } if decl == target),
            )
    }

    fn root_name(&self, decl: DeclId) -> String {
        let name = self.names.get(decl);
        if let Some(module) = self.imports.symbols.get(&decl) {
            return format!("{}{module}.{name}", self.module_prefix("Temper"));
        }
        if let Some((library, parts)) = self.testing
            && !parts.own.contains(&decl)
        {
            return format!("{library}.{name}");
        }
        if self.class.is_none() {
            return name.to_string();
        }
        let short = self.root.rsplit('.').next().unwrap();
        if self.names.has_name(short)
            || matches!(short, "Elixir" | "Map" | "IO" | "Kernel" | "Temper")
        {
            return format!("{}{}.{name}", self.module_prefix("Temper"), self.root);
        }
        self.modules.borrow_mut().alias_root = true;
        format!("{short}.{name}")
    }

    fn visibility(&self, decl: DeclId) -> &'static str {
        if self.p.decls.get(decl).facts.contains(Facts::EXPORTED) {
            "def"
        } else if self.from_classes.contains(&decl) {
            // Elixir defp functions cannot be invoked across module boundaries.
            "@doc false\ndef"
        } else {
            "defp"
        }
    }

    fn function<'a>(
        &'a self,
        decl: DeclId,
        root: NodeId,
        locals: &'a RefCell<HashSet<String>>,
    ) -> Generator<'a> {
        // Reserve even later bindings. Elixir rebinding must never capture
        // an earlier intermediate result (or the caller's state map).
        let mut names = HashSet::new();
        walk(self.p, root, &mut |id| match self.p.nodes.get(id) {
            // A write-only capture still reads its key to update the map.
            Node::Assign { local, .. } if self.effects.cells.contains(&local) => {
                names.insert(self.names.get(local).to_owned());
            }
            Node::Param { decl }
            | Node::Let { local: decl, .. }
            | Node::Local { local: decl }
            | Node::InitLet { target: decl, .. }
            | Node::GetModuleLet { target: decl } => {
                names.insert(self.names.get(decl).to_owned());
            }
            _ => {}
        });
        let heap = if names.contains("state") || self.receiver == "state" {
            "temper_state"
        } else {
            "state"
        };
        locals.replace(names);
        self.cse
            .replace(crate::cse::Plan::analyze(self.p, self.effects, root));
        Generator {
            locals,
            heap,
            loop_owner: if decl == DeclId::NONE {
                "main"
            } else if matches!(self.p.nodes.get(root), Node::Test { .. }) {
                "test"
            } else {
                self.names.get(decl)
            },
            threaded: self.effects.needs(decl),
            bound: None,
            ..*self
        }
    }

    fn parameters(&self, params: Kids, defaults: bool) -> Result<Vec<String>, String> {
        let mut args = vec![];
        for &param in self.p.nodes.list(params) {
            let Node::Param { decl } = self.p.nodes.get(param) else {
                return Err(self.unsupported(param, "parameter"));
            };
            let name = self.names.get(decl);
            // The frontend emits a coalesce in the body to evaluate the
            // actual default lazily, in parameter order.
            args.push(
                if defaults && self.p.decls.get(decl).facts.contains(Facts::OPTIONAL) {
                    format!(r"{name} \\ nil")
                } else {
                    name.to_owned()
                },
            );
        }
        Ok(args)
    }

    fn variant_name(&self, decl: DeclId, slots: &[usize]) -> String {
        let slot = slots
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join("_");
        let mut name = format!("temper_callback_{slot}_{}", self.names.get(decl));
        while self.names.has_name(&name) {
            name.push('_');
        }
        name
    }

    fn declarations(&self, items: &[NodeId]) -> Result<Vec<String>, String> {
        let (reductions, elide) = self.reductions(items);
        let mut defs = vec![];
        // Keep local apply calls unambiguous without changing the public name.
        // A state parameter or default arguments can change the emitted arities.
        let mut except = std::collections::BTreeSet::new();
        for &id in items {
            if let Node::Function { decl, .. } | Node::BodilessFunction { decl, .. } =
                self.p.nodes.get(id)
                && !elide.contains(&decl)
                && self.names.get(decl) == "apply"
                && let Some(sig) = self.p.signature(decl)
            {
                let max = sig.params.len() + usize::from(self.effects.needs(decl));
                let defaults = if self.visibility(decl) == "defp" {
                    0
                } else {
                    sig.optional.iter().filter(|&&opt| opt).count()
                };
                for arity in [2, 3] {
                    if (max - defaults..=max).contains(&arity) {
                        except.insert(format!("apply: {arity}"));
                    }
                }
            }
        }
        if !except.is_empty() {
            let entries = except.into_iter().collect::<Vec<_>>().join(", ");
            defs.push(format!("import Elixir.Kernel, except: [{entries}]"));
        }
        for &id in items {
            match self.p.nodes.get(id) {
                Node::Interface { decl, members } => {
                    if self.p.decls.get(decl).facts.contains(Facts::FUN) {
                        self.check_function_interface(id, decl, members)?;
                        continue;
                    }
                    self.check_parents(id, decl)?;
                    // Inherited methods dispatch through the declaring interface.
                    if members.is_empty() {
                        continue;
                    }
                    self.modules.borrow_mut().defined.insert(decl);
                    defs.push(if self.static_only(members) {
                        self.class_def(id, decl, members)?
                    } else {
                        self.protocol(id, decl, members)?
                    });
                }
                Node::Class { decl, members } => {
                    self.modules.borrow_mut().defined.insert(decl);
                    defs.push(self.class_def(id, decl, members)?);
                }
                Node::ModuleLet { decl }
                    if self.effects.slots.contains(&decl)
                        && self.p.decls.get(decl).facts.contains(Facts::EXPORTED) =>
                {
                    let name = self.names.get(decl);
                    let read = self.dependency_slot(decl).map_or_else(
                        || format!("state.{name}"),
                        |key| format!("Elixir.Map.fetch!(state, {key})"),
                    );
                    defs.push(format!("def {name}(state), do: {read}"));
                }
                Node::ModuleLet { decl }
                    if self.effects.slots.contains(&decl)
                        || self.console(decl)
                        || self.main_local(decl) =>
                {
                    continue;
                }
                Node::ModuleLet { decl } => {
                    // A literal can be read repeatedly without sharing mutable
                    // state between processes or rerunning an initializer.
                    let value = self
                        .initializer(decl)
                        .ok_or_else(|| self.unsupported(id, "uninitialized module binding"))?;
                    let literal = if self.p.decls.get(decl).facts.contains(Facts::VAR) {
                        None
                    } else if self.regex_literal(value) || self.literal_list(value) {
                        Some(self.lazy(value)?)
                    } else if self.module_scalar(value) {
                        Some(self.render(value, &mut vec![])?)
                    } else if self.testing.is_some()
                        && let Some(i) =
                            crate::constants::test_int(self.p, self.current, self.qnames, decl)
                    {
                        Some(i.to_string())
                    } else {
                        self.constant_map(value).map(|(_, table)| table)
                    }
                    .ok_or_else(|| self.unsupported(id, "non-literal or mutable module binding"))?;
                    defs.push(format!(
                        "{} {}(), do: {}",
                        self.visibility(decl),
                        self.names.get(decl),
                        literal
                    ));
                }
                Node::BodilessFunction { decl, params }
                    if temper_tmpl::host::is_user_connected(self.p, decl) =>
                {
                    let visibility = self.visibility(decl);
                    let args = self.parameters(params, visibility != "defp")?.join(", ");
                    let values = self.parameters(params, false)?;
                    let name = self.names.get(decl);
                    let call = crate::connected::call(self.p, self.current, decl, &values, false)?;
                    let spec = if visibility == "def" {
                        self.connected_function_spec(decl, name)?
                    } else {
                        String::new()
                    };
                    defs.push(format!(
                        "{spec}{visibility} {name}({args}) do\n{}\nend",
                        indent(&call)
                    ));
                }
                Node::Function { decl, params, body } => {
                    if elide.contains(&decl) {
                        continue;
                    }
                    let visibility = self.visibility(decl);
                    let locals = RefCell::default();
                    let function = self.function(decl, id, &locals);
                    let mut args = self.parameters(params, visibility != "defp")?;
                    if function.threaded {
                        args.insert(0, function.heap.into());
                    }
                    if !function.threaded
                        && visibility == "def"
                        && let Some(spec) = self.connected_caller_spec(decl)
                    {
                        defs.push(spec.trim_end().to_owned());
                    }
                    let head = format!("{visibility} {}", self.names.get(decl));
                    if let Some(plan) = reductions.get(&decl) {
                        let body = function.emit_reduction(plan)?;
                        defs.push(format!(
                            "{head}({}) do\n{}\nend",
                            args.join(", "),
                            indent(&body)
                        ));
                    } else if !function.threaded
                        && visibility == "defp"
                        && let [text, pattern] = args.as_slice()
                        && self.ascii_comparison(decl, params, body)
                    {
                        let name = self.names.get(decl);
                        defs.push(format!(
                            "@compile {{:inline, [{name}: 2]}}\n{head}({text}, {pattern}) do\n  byte_size({text}) == byte_size({pattern}) and {}String.upcase({text}, :ascii) === {pattern}\nend",
                            self.module_prefix("String")
                        ));
                    } else if !function.threaded
                        && let Some(clauses) = self.action_heads(&head, params, &args, body)
                    {
                        defs.push(clauses);
                    } else if !function.threaded
                        && let Some((first, second)) = self.literal_dispatch(params, body)
                    {
                        defs.push(format!(
                            "{head}({}, {}, {}, _), do: {}.()\n{head}(_, _, _, {}), do: {}",
                            string(first),
                            string(second),
                            args[2],
                            args[2],
                            args[3],
                            args[3]
                        ));
                    } else if !function.threaded && self.pair_store(params, body) {
                        defs.push(format!(
                            "{head}({}), do: {}List.keystore({}, {}, 0, {{{}, {}}})",
                            args.join(", "),
                            self.module_prefix("List"),
                            args[0],
                            args[1],
                            args[1],
                            args[2]
                        ));
                    } else if !function.threaded
                        && let Some(update) = self.map_update(params, body)
                    {
                        let expr = match update {
                            MapUpdate::Put => {
                                format!("{}Map.put({})", self.module_prefix("Map"), args.join(", "))
                            }
                            MapUpdate::PutNew => format!(
                                "{}Map.put_new({})",
                                self.module_prefix("Map"),
                                args.join(", ")
                            ),
                            MapUpdate::Delete => format!(
                                "{}Map.delete({})",
                                self.module_prefix("Map"),
                                args.join(", ")
                            ),
                            MapUpdate::Overlay => format!(
                                "{}Map.merge({})",
                                self.module_prefix("Map"),
                                args.join(", ")
                            ),
                            MapUpdate::Merge => format!(
                                "{}Enum.into({}, {})",
                                self.module_prefix("Enum"),
                                args[1],
                                args[0]
                            ),
                        };
                        defs.push(format!("{head}({}), do: {expr}", args.join(", ")));
                    } else if !function.threaded && function.callback_while(params, body) {
                        let name = self.names.get(decl);
                        defs.push(format!(
                            r#"{head}(current, pending, advance) do
  if pending.(current) do
    {name}(advance.(current), pending, advance)
  else
    current
  end
end"#
                        ));
                    } else if !function.threaded
                        && let Some(fold) = function.callback_fold(params, body)
                    {
                        defs.push(fold.emit(
                            visibility,
                            self.names.get(decl),
                            &["halted", "invoke"],
                            "halted.(current)",
                            "invoke.(current, step)",
                        ));
                    } else {
                        // Let BEAM inline a private cons helper at its call sites.
                        // Keep evaluation order and captures in the target compiler.
                        let definition = function.definition(&head, params, &args, body)?;
                        if !function.threaded
                            && visibility == "defp"
                            && args.len() == 2
                            && self.single_cons(body)
                        {
                            let name = self.names.get(decl);
                            defs.push(format!("@compile {{:inline, [{name}: 2]}}\n{definition}"));
                        } else {
                            defs.push(definition);
                        }
                    }
                }
                _ => return Err(self.unsupported(id, self.p.nodes.kind(id).name())),
            }
        }
        for &id in items {
            if let Node::Class { decl, members } = self.p.nodes.get(id) {
                defs.extend(self.implementations(id, decl, members)?);
            }
        }
        for variant in &self.effects.variants {
            if variant.test != self.testing.is_some() {
                continue;
            }
            let Node::Function { decl, params, body } = self.p.nodes.get(variant.item) else {
                unreachable!()
            };
            let mut effects = self.effects.clone();
            effects.handler_calls.extend(&variant.calls);
            effects
                .handler_calls
                .extend(variant.forwards.iter().map(|(call, _)| *call));
            effects.specialized.extend(variant.forwards.iter().cloned());
            let scope = Generator {
                effects: &effects,
                ..*self
            };
            let locals = RefCell::default();
            let mut function = scope.function(decl, variant.item, &locals);
            function.threaded = true;
            let mut args = self.parameters(params, false)?;
            for &(slot, default) in &variant.supplied {
                args[slot] = self.names.get(default.local).to_owned();
            }
            args.insert(0, function.heap.into());
            let head = format!("defp {}", self.variant_name(decl, &variant.slots));
            if variant.supplied.is_empty() {
                defs.push(function.definition(&head, params, &args, body)?);
            } else {
                let stmts = variant.statements(self.p, body).collect::<Vec<_>>();
                defs.push(format!(
                    "{head}({}) do\n{}\nend",
                    args.join(", "),
                    function.statements(&stmts, false)?
                ));
            }
        }
        Ok(defs)
    }

    pub fn dependency(&self, m: &Module, layout: Option<String>) -> Code {
        let mut defs = self.declarations(&m.items)?;
        defs.splice(..0, layout);
        self.finish_scope(defs)
    }

    pub fn module(
        &self,
        m: &Module,
        startup: &[String],
        clients: &[String],
        layout: Option<String>,
    ) -> Code {
        let mut defs = self.declarations(&m.items)?;
        defs.splice(..0, layout);
        // Struct patterns require all local message modules to be defined.
        defs.extend(self.actors(m)?);
        let locals = RefCell::default();
        let function = self.function(DeclId::NONE, m.init, &locals);
        let mut calls = Vec::new();
        let heap = function.heap;
        let inherited = m.path.is_empty() && !self.imports.sibling_keys.is_empty();
        if inherited {
            let keys = self
                .imports
                .sibling_keys
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            calls.push(format!("  {heap} = Elixir.Map.take({heap}, [{keys}])"));
        } else if m.path.is_empty() && !self.imports.state_modules.is_empty() {
            calls.push(format!("  {heap} = %{{}}"));
        }
        for name in startup {
            calls.push(if self.imports.state_initializers.contains(name) {
                format!("  {heap} = {name}.temper_main({heap})")
            } else if self.imports.state_modules.contains(name) {
                format!("  {heap} = Elixir.Map.merge({heap}, {name}.temper_main())")
            } else {
                format!("  {name}.temper_main()")
            });
        }
        let main = function.body(m.init)?;
        calls.push(main);
        calls.extend(clients.iter().map(|name| format!("  {name}.temper_main()")));
        let main = calls.join("\n");
        if !self.imports.libraries.is_empty() && (m.path.is_empty() || self.p.modules.len() == 1) {
            let roots = self
                .imports
                .libraries
                .iter()
                .map(|lib| lib.root.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let input = if inherited { heap } else { "" };
            defs.push(
                include_str!("library_start.ex")
                    .trim_end()
                    .replace("DEPENDENCIES", &roots)
                    .replace("BODY_INPUT", if inherited { "seen" } else { "" }),
            );
            defs.push(format!("defp temper_body({input}) do\n{main}\nend"));
        } else {
            let input = if self.effects.imports_at_startup {
                heap
            } else {
                ""
            };
            defs.push(format!("def temper_main({input}) do\n{main}\nend"));
        }
        self.finish_scope(defs)
    }

    fn finish_scope(&self, mut defs: Vec<String>) -> Code {
        let modules = self.modules.borrow();
        if modules.alias_root || !modules.forward.is_empty() {
            let mut aliases = modules
                .forward
                .iter()
                .map(|(name, decl)| {
                    if let Some((library, parts)) = self.testing
                        && !parts.own.contains(decl)
                    {
                        return format!("alias {library}.{name}");
                    }
                    format!("alias __MODULE__.{name}")
                })
                .collect::<Vec<_>>();
            if modules.alias_root {
                aliases.insert(0, "alias __MODULE__".into());
            }
            defs.insert(0, aliases.join("\n"));
        }
        self.finish_module(self.root, defs)
    }

    fn string_helper(&self, helper: &'static str) {
        self.helpers.borrow_mut().extend([
            include_str!("string_boundary.ex").trim_end(),
            helper.trim_end(),
        ]);
    }

    fn finish_module(&self, alias: &str, mut defs: Vec<String>) -> Code {
        defs.extend(self.loop_defs.borrow().iter().map(|(_, body)| body.clone()));
        defs.extend(self.helpers.borrow().iter().map(|s| s.to_string()));
        if self.needs_wrap.get() {
            defs.push("defp temper_wrap(value, bits) do\n  <<signed::signed-size(bits)>> = <<value::size(bits)>>\n  signed\nend".into());
        }
        Ok(format!(
            "defmodule {alias} do\n{}\nend\n",
            indent(&defs.join("\n\n"))
        ))
    }

    fn body(&self, block: NodeId) -> Code {
        self.statements(self.p.nodes.kids(block), block == self.current.init)
    }

    fn statements(&self, stmts: &[NodeId], main: bool) -> Code {
        let mut early_return = false;
        let code = self.tail_statements(stmts, main, &mut early_return)?;
        // Returns inside a branch leave the enclosing Temper function.
        if early_return {
            Ok(format!(
                "{code}\ncatch\n  {{:temper_return, temper_result}} -> temper_result"
            ))
        } else {
            Ok(code)
        }
    }

    fn contains_return(&self, id: NodeId) -> bool {
        match self.p.nodes.get(id) {
            Node::Return { .. } => true,
            Node::FunctionLiteral { .. } => false,
            _ => self
                .p
                .nodes
                .kids(id)
                .iter()
                .any(|&n| self.contains_return(n)),
        }
    }

    fn tail_block(&self, block: NodeId, early_return: &mut bool) -> Code {
        self.tail_statements(self.p.nodes.kids(block), false, early_return)
    }

    fn tail_statements(&self, stmts: &[NodeId], main: bool, early_return: &mut bool) -> Code {
        // Limit extra nesting introduced for a flat sequence of guards.
        // Longer sequences retain the normal early-return implementation.
        self.tail_sequence(stmts, main, early_return, 6)
    }

    fn tail_sequence(
        &self,
        stmts: &[NodeId],
        main: bool,
        early_return: &mut bool,
        guards_left: usize,
    ) -> Code {
        if !main
            && !self.threaded
            && let Some(fold) = self
                .stopping_fold(stmts)
                .or_else(|| self.list_fold(stmts))
                .or_else(|| self.list_find(stmts))
        {
            return fold.map(|code| indent(&code));
        }
        if !main
            && !self.threaded
            && stmts.len() > 1
            && let Some(chain) = self.predicate_chain(stmts)
        {
            return Ok(indent(&chain));
        }
        if !main
            && let Some(value) = self
                .pair_delete(stmts)
                .or_else(|| self.private_list_snapshot(stmts))
        {
            return Ok(indent(&self.result(&value)));
        }
        let mut lines = vec![];
        if main
            && self.threaded
            && !self.effects.imports_at_startup
            && (!self.current.path.is_empty()
                || self.imports.state_modules.is_empty() && self.imports.sibling_keys.is_empty())
        {
            lines.push(format!("{} = %{{}}", self.heap));
        }
        // Keep effects of unused module initializers without introducing
        // an unread variable or caching a value under a discarded name.
        let mut reads = HashSet::new();
        if main {
            walk(
                self.p,
                self.current.init,
                &mut |id| match self.p.nodes.get(id) {
                    Node::GetModuleLet { target }
                    | Node::Local { local: target }
                    | Node::Assign { local: target, .. } => {
                        reads.insert(target);
                    }
                    _ => {}
                },
            );
        }
        let mut tail = self.result("nil");
        for (i, &id) in stmts.iter().enumerate() {
            if let Node::Return { value } = self.p.nodes.get(id) {
                tail = self.returned(value, &mut lines)?;
                break;
            }
            if main
                && let Node::InitStatic { target, value } = self.p.nodes.get(id)
                && self.static_initializer(target) == Some((id, value))
            {
                continue;
            }
            if let Node::InitLet { target, .. } = self.p.nodes.get(id)
                && self.effects.slots.contains(&target)
            {
                lines.push(self.stmt(id, Some(&stmts[i + 1..]))?);
                continue;
            }
            if let Node::InitLet { target, .. } = self.p.nodes.get(id)
                && !self.main_local(target)
            {
                continue;
            }
            if main
                && let Node::InitLet { target, value }
                | Node::Let {
                    local: target,
                    init: Some(value),
                } = self.p.nodes.get(id)
                && !reads.contains(&target)
            {
                let ignored = self.expression(value, &mut lines)?;
                lines.push(ignored.bind("_", self.heap));
                continue;
            }
            if let Node::InitLet { target, value } = self.p.nodes.get(id) {
                let binding = self.bind_local(target, value, &mut lines)?;
                lines.push(binding);
                continue;
            }
            let rest = &stmts[i + 1..];
            if !main
                && guards_left > 0
                && matches!(self.p.nodes.get(id), Node::If { .. })
                && let Some(code) = self.guard_tail(&stmts[i..], early_return, guards_left)?
            {
                tail = code;
                break;
            }
            // A single loop output already has the function return shape,
            // including the heap when present. Ordered maps need projection.
            if !main
                && let [last] = rest
                && let Some(loop_id) = self.single_loop(id)
                && let Node::Return { value: Some(value) } = self.p.nodes.get(*last)
                && let Node::Local { local } = self.p.nodes.get(value)
                && !self.ordered_maps.locals.contains(&local)
                && self.state(loop_id, None, None).2 == [local]
            {
                *early_return |= self.contains_return(id);
                let (prefix, _, call) = self.loop_parts(loop_id, Some(rest), None)?;
                tail = format!("{prefix}{call}");
                break;
            }
            // A final conditional returns its selected branch directly,
            // even when neither arm needs an explicit state map.
            if !main
                && (self.threaded || matches!(self.p.nodes.get(id), Node::If { .. }))
                && let Some(code) = self.tail_statement(id, rest, &mut lines, early_return)?
            {
                tail = code;
                break;
            }
            *early_return |= self.contains_return(id);
            let line = self.stmt(id, Some(rest))?;
            if !line.is_empty() {
                lines.push(line);
            }
        }
        if main
            && self.threaded
            && self
                .helpers
                .borrow()
                .contains(include_str!("async.ex").trim_end())
        {
            lines.push(format!("{0} = temper_drain({0})", self.heap));
        }
        if main && self.threaded && self.effects.public_state {
            tail = self.heap.into();
        } else if main && self.threaded {
            lines.push(format!("_ = {}", self.heap));
            tail = "nil".into();
        }
        lines.push(tail);
        Ok(indent(&lines.join("\n")))
    }

    // The hit cannot rejoin the continuation. An existing else with
    // statements would need its own state join, so leave that case alone.
    fn return_guard(&self, id: NodeId) -> Option<(NodeId, NodeId)> {
        let nodes = &self.p.nodes;
        let Node::If { cond, then, els } = nodes.get(id) else {
            return None;
        };
        if els.is_some_and(|other| !nodes.kids(other).is_empty()) {
            return None;
        }
        matches!(nodes.get(*nodes.kids(then).last()?), Node::Return { .. }).then_some((cond, then))
    }

    // Consecutive tests can share a cond until one needs bindings.
    // A single guard becomes an if. Emit the suffix exactly once.
    fn guard_tail(
        &self,
        mut rest: &[NodeId],
        early_return: &mut bool,
        mut remaining: usize,
    ) -> Result<Option<String>, String> {
        let mut groups = Vec::new();
        let mut scope = Self { ..*self };
        let mut prelude = vec![];
        let mut arms = vec![];
        while remaining > 0 && rest.len() > 1 {
            let Some((cond, hit)) = scope.return_guard(rest[0]) else {
                break;
            };
            let mut lines = vec![];
            let test = scope.eval(cond, &mut lines)?;
            // A test that binds state must run inside the preceding miss.
            // Subsequent arms then see those bindings on both outcomes.
            if !lines.is_empty() && !arms.is_empty() {
                groups.push((prelude, arms));
                prelude = vec![];
                arms = vec![];
            }
            prelude.extend(lines);
            arms.push((
                test,
                scope.in_arm(cond, true).tail_block(hit, early_return)?,
            ));
            scope = scope.in_arm(cond, false);
            remaining -= 1;
            rest = &rest[1..];
        }
        if arms.is_empty() {
            return Ok(None);
        }
        groups.push((prelude, arms));
        let mut fallback = scope.tail_sequence(rest, false, early_return, remaining)?;
        for (idx, (mut lines, arms)) in groups.into_iter().enumerate().rev() {
            if let [(test, yes)] = arms.as_slice() {
                lines.push(format!("if {test} do\n{yes}\nelse\n{fallback}\nend"));
            } else {
                let mut clauses = arms
                    .into_iter()
                    .map(|(test, body)| format!("{test} ->\n{body}"))
                    .collect::<Vec<_>>();
                clauses.push(format!("true ->\n{fallback}"));
                lines.push(format!("cond do\n{}\nend", indent(&clauses.join("\n"))));
            }
            let code = lines.join("\n");
            fallback = if idx == 0 { code } else { indent(&code) };
        }
        Ok(Some(fallback))
    }

    // Forward a final write or Void call only when the caller also
    // returns nil. A discarded non-Void result must stay discarded.
    fn tail_statement(
        &self,
        id: NodeId,
        rest: &[NodeId],
        lines: &mut Vec<String>,
        early_return: &mut bool,
    ) -> Result<Option<String>, String> {
        use Node::*;
        let nodes = &self.p.nodes;
        let ret = match rest {
            [] => None,
            [last] => match nodes.get(*last) {
                Return { value } => value,
                _ => return Ok(None),
            },
            _ => return Ok(None),
        };
        if let Some(value) = ret {
            if let Local { local } = nodes.get(value)
                && let Let {
                    local: bound,
                    init: Some(rhs),
                }
                | Assign {
                    local: bound,
                    value: rhs,
                } = nodes.get(id)
                && local == bound
                && !self.effects.cells.contains(&local)
            {
                // A captured map needs a statement boundary for its second output.
                if let Some(binding) = self.bind_accumulating_map(bound, rhs, Some(rest), lines) {
                    lines.push(binding?);
                    return self.returned(ret, lines).map(Some);
                }
                return self.returned(Some(rhs), lines).map(Some);
            }
            if !matches!(nodes.get(value), VoidLit {}) {
                return Ok(None);
            }
        }
        match nodes.get(id) {
            If { cond, then, els } => {
                if let Some(other) = els
                    && let Some(clauses::GuardedHead {
                        subject,
                        guard,
                        usage,
                        hit,
                        miss,
                    }) = self.guarded_head(cond, then, other)
                {
                    let list = self.eval(subject, lines)?;
                    let singleton = guard == clauses::ListGuard::Singleton;
                    let fallback = self.tail_block(miss, early_return)?;
                    let (first, selected) = match usage {
                        clauses::HeadUse::Bind(local, value) => {
                            let name = self.names.get(local);
                            self.cse.borrow_mut().bind(value, name);
                            let tail =
                                self.tail_statements(&nodes.kids(hit)[1..], false, early_return)?;
                            (name.to_owned(), tail)
                        }
                        clauses::HeadUse::Invoke(f) => {
                            let first = self.fresh_local("first");
                            let call = format!("{}.({first})", self.lazy(f)?);
                            (first, indent(&self.result(&call)))
                        }
                        clauses::HeadUse::Return => {
                            let first = self.fresh_local("first");
                            let result = self.result(&first);
                            (first, indent(&result))
                        }
                    };
                    let multiline = fallback.contains('\n') || selected.contains('\n');
                    let arm = |pattern: &str, body: &str| {
                        if multiline {
                            format!("{pattern} ->\n{body}")
                        } else {
                            format!("{pattern} -> {}", body.trim_start())
                        }
                    };
                    let arms = if singleton {
                        [arm(&format!("[{first}]"), &selected), arm("_", &fallback)]
                    } else {
                        [
                            arm("[]", &fallback),
                            arm(&format!("[{first} | _]"), &selected),
                        ]
                    }
                    .join("\n");
                    return Ok(Some(format!("case {list} do\n{}\nend", indent(&arms))));
                }
                if !self.threaded
                    && let Some(chain) = self.predicate_chain(&[id])
                {
                    return Ok(Some(chain));
                }
                if let Some(test) = self.membership(id) {
                    return Ok(Some(test));
                }
                let test = self.eval(cond, lines)?;
                let yes = self.in_arm(cond, true).tail_block(then, early_return)?;
                let no = match els {
                    Some(block) => self.in_arm(cond, false).tail_block(block, early_return)?,
                    None => indent(&self.result("nil")),
                };
                Ok(Some(format!("if {test} do\n{yes}\nelse\n{no}\nend")))
            }
            SetField {
                field,
                object,
                value,
            } => self.write_field(id, field, object, value, lines).map(Some),
            ExprStatement { expr }
                if self.uses_state(expr) && nodes.ty(expr) == temper_tmpl::TypeId::VOID =>
            {
                self.returned(Some(expr), lines).map(Some)
            }
            _ => Ok(None),
        }
    }

    fn binding_result<'a>(&'a self, mut slots: Vec<&'a str>) -> String {
        if self.threaded {
            slots.push(self.heap);
        }
        if let [only] = slots.as_slice() {
            (*only).to_owned()
        } else {
            format!("{{{}}}", slots.join(", "))
        }
    }

    // These type conversions don't evaluate any additional code.
    fn total_branch_value(&self, mut id: NodeId) -> bool {
        while let Node::AsNullable { value } | Node::NonNull { value } | Node::Upcast { value } =
            self.p.nodes.get(id)
        {
            id = value;
        }
        crate::cse::total(self.p, id)
    }

    // A nested conditional in tail position can return its parent's
    // bindings directly. Each arm uses the parent's declaration order.
    fn branch_if(
        &self,
        id: NodeId,
        state: &str,
        outputs: &[DeclId],
        lines: &mut Vec<String>,
    ) -> Code {
        let Node::If { cond, then, els } = self.p.nodes.get(id) else {
            unreachable!()
        };
        let test = self.eval(cond, lines)?;
        let yes = indent(&self.in_arm(cond, true).branch(then, state, Some(outputs))?);
        let no = indent(&match els {
            Some(n) => self.in_arm(cond, false).branch(n, state, Some(outputs))?,
            None => state.to_owned(),
        });
        Ok(format!("if {test} do\n{yes}\nelse\n{no}\nend"))
    }

    fn branch(&self, id: NodeId, state: &str, outputs: Option<&[DeclId]>) -> Code {
        let mut lines = vec![];
        let children = self.p.nodes.kids(id);
        // A direct return bypasses the branch output. Inside a loop,
        // labelled jumps may still read the enclosing state implicitly.
        let mut returns = children
            .last()
            .is_some_and(|&last| matches!(self.p.nodes.get(last), Node::Return { .. }));
        if returns && !self.loops.borrow().is_empty() {
            walk(self.p, id, &mut |node| {
                if let Node::Break { label } | Node::Continue { label } = self.p.nodes.get(node)
                    && self.loops.borrow().iter().any(|frame| frame.label == label)
                {
                    returns = false;
                }
            });
        }
        for (index, &child) in children.iter().enumerate() {
            if index + 1 == children.len()
                && let Some(outputs) = outputs
            {
                match self.p.nodes.get(child) {
                    Node::If { .. } => {
                        let code = self.branch_if(child, state, outputs, &mut lines)?;
                        lines.push(code);
                        return Ok(lines.join("\n"));
                    }
                    // A final pure assignment can fill its tuple slot.
                    // Keep ordered snapshots and captured cells on their
                    // ordinary binding path, which has a different ABI.
                    Node::Assign { local, value }
                        if outputs.contains(&local)
                            && !self.ordered_maps.locals.contains(&local)
                            && self.total_branch_value(value) =>
                    {
                        let rhs = self.eval(value, &mut lines)?;
                        let slots = outputs
                            .iter()
                            .map(|&d| {
                                if d == local {
                                    rhs.as_str()
                                } else {
                                    self.names.get(d)
                                }
                            })
                            .collect();
                        lines.push(self.binding_result(slots));
                        return Ok(lines.join("\n"));
                    }
                    _ => {}
                }
            }
            let line =
                self.scoped_stmt(children, index, returns.then_some(&children[index + 1..]))?;
            if !line.is_empty() {
                lines.push(line);
            }
            if crate::sequence::exits(self.p, child) {
                return Ok(lines.join("\n"));
            }
        }
        if !state.is_empty() {
            lines.push(state.into());
        }
        Ok(lines.join("\n"))
    }

    // Elixir bindings made in an if or anonymous function do not escape.
    // Return exactly the locals written here and declared outside the block.
    fn state(
        &self,
        id: NodeId,
        rest: Option<&[NodeId]>,
        local_scope: Option<&[NodeId]>,
    ) -> (String, String, Vec<DeclId>) {
        let mut assigned = vec![];
        let mut declared = vec![];
        walk(self.p, id, &mut |n| match self.p.nodes.get(n) {
            Node::Assign { local, .. } if !assigned.contains(&local) => assigned.push(local),
            Node::Let { local, .. } => declared.push(local),
            _ => {}
        });
        assigned.retain(|d| !declared.contains(d) && !self.effects.cells.contains(d));
        // A loop index may only be needed during iteration. Avoid binding
        // it again at the exit when the rest of the function never reads it.
        let mut read = std::collections::HashSet::new();
        if let Some(rest) = rest {
            for &stmt in rest {
                walk(self.p, stmt, &mut |n| {
                    if let Node::Local { local } = self.p.nodes.get(n) {
                        read.insert(local);
                    }
                });
            }
        }
        let tuple = |output: bool| {
            let names = assigned
                .iter()
                .map(|&d| {
                    if output
                        && rest.is_some()
                        && !read.contains(&d)
                        && local_scope.is_none_or(|scope| {
                            scope.iter().any(|&id| {
                                matches!(self.p.nodes.get(id), Node::Let {local, ..} if local == d)
                            })
                        })
                    {
                        "_"
                    } else {
                        self.names.get(d)
                    }
                })
                .collect::<Vec<_>>();
            self.binding_result(names)
        };
        (tuple(false), tuple(true), assigned)
    }

    fn scoped_stmt(&self, children: &[NodeId], index: usize, rest: Option<&[NodeId]>) -> Code {
        let child = children[index];
        if rest.is_none()
            && matches!(
                self.p.nodes.get(child),
                Node::If { .. } | Node::While { .. } | Node::DoWhile { .. }
            )
        {
            // An enclosing join, jump or back edge can read outer bindings
            // implicitly, but cannot see locals declared in this block.
            self.stmt_with_scope(
                child,
                Some(&children[index + 1..]),
                Some(&children[..index]),
            )
        } else {
            self.stmt(child, rest)
        }
    }

    fn stmt(&self, id: NodeId, rest: Option<&[NodeId]>) -> Code {
        self.stmt_with_scope(id, rest, None)
    }

    fn stmt_with_scope(
        &self,
        id: NodeId,
        rest: Option<&[NodeId]>,
        scope: Option<&[NodeId]>,
    ) -> Code {
        use Node::*;
        let mut lines = vec![];
        let stmt: Code = match self.p.nodes.get(id) {
            Let {
                local,
                init: Some(value),
            }
            | Assign { local, value }
                if self.effects.cells.contains(&local) =>
            {
                let value = self.eval(value, &mut lines)?;
                let key = self.names.get(local);
                let state = self.heap;
                if matches!(self.p.nodes.get(id), Let { .. }) {
                    lines.push(format!("{key} = make_ref()"));
                    Ok(format!(
                        "{state} = {}Map.put({state}, {key}, {value})",
                        self.module_prefix("Map")
                    ))
                } else {
                    Ok(format!("{state} = %{{{state} | {key} => {value}}}"))
                }
            }
            Let {
                local,
                init: Some(value),
            }
            | Assign { local, value } => self
                .bind_accumulating_map(local, value, rest, &mut lines)
                .unwrap_or_else(|| self.bind_local(local, value, &mut lines)),
            InitLet { target, value } | SetModuleLet { target, value }
                if self.effects.slots.contains(&target) =>
            {
                let value = self.eval(value, &mut lines)?;
                let heap = self.heap;
                let key = self.names.get(target);
                if let Some(slot) = self.dependency_slot(target) {
                    let op = if matches!(self.p.nodes.get(id), InitLet { .. }) {
                        "put"
                    } else {
                        "replace!"
                    };
                    Ok(format!("{heap} = Elixir.Map.{op}({heap}, {slot}, {value})"))
                } else if matches!(self.p.nodes.get(id), InitLet { .. }) {
                    Ok(format!(
                        "{heap} = {}Map.put({heap}, :{key}, {value})",
                        self.module_prefix("Map")
                    ))
                } else {
                    Ok(format!("{heap} = %{{{heap} | {key}: {value}}}"))
                }
            }
            Let { local, init: None } if self.joins.contains(&local) => return Ok(String::new()),
            Let { local, init: None } => Ok(format!("{} = nil", self.names.get(local))),
            Block { stmts } => {
                let children = self.p.nodes.list(stmts);
                // Include both the remaining siblings and the enclosing
                // continuation. None still means implicit outputs, e.g. a
                // loop back edge, so keep outer bindings in that case.
                let following = rest.map(|outer| [children, outer].concat());
                children
                    .iter()
                    .enumerate()
                    .map(|(i, _)| {
                        self.scoped_stmt(children, i, following.as_ref().map(|all| &all[i + 1..]))
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(|lines| lines.join("\n"))
            }
            SetField {
                field,
                object,
                value,
            } => {
                let call = self.write_field(id, field, object, value, &mut lines)?;
                Ok(format!("{} = {call}", self.result("nil")))
            }
            ExprStatement { expr } if self.threaded => {
                Ok(self.expression(expr, &mut lines)?.bind("_", self.heap))
            }
            ExprStatement { expr } => self.eval(expr, &mut lines),
            Return { value } => Ok(format!(
                "throw({{:temper_return, {}}})",
                self.returned(value, &mut lines)?
            )),
            If { cond, then, els } => {
                let (state, output, outputs) = self.state(id, rest, scope);
                if state == "{}" {
                    let test = self.eval(cond, &mut lines)?;
                    let yes = indent(&self.in_arm(cond, true).branch(then, "nil", None)?);
                    let no = match els {
                        Some(n) => format!(
                            "else\n{}\n",
                            indent(&self.in_arm(cond, false).branch(n, "nil", None)?)
                        ),
                        None => String::new(),
                    };
                    lines.push(format!("if {test} do\n{yes}\n{no}end"));
                    return Ok(lines.join("\n"));
                }
                let expr = self.branch_if(id, &state, &outputs, &mut lines)?;
                Ok(format!("{output} = {expr}"))
            }
            While { .. } | DoWhile { .. } => self.loop_statement(id, rest, scope),
            Break { label } => self.jump(label, "break"),
            Continue { label } => self.jump(label, "continue"),
            _ => Err(self.unsupported(id, self.p.nodes.kind(id).name())),
        };
        lines.push(stmt?);
        Ok(lines.join("\n"))
    }

    fn args(&self, args: Kids, lines: &mut Vec<String>) -> Result<Vec<String>, String> {
        self.p
            .nodes
            .list(args)
            .iter()
            .map(|&n| self.eval(n, lines))
            .collect()
    }
    pub(crate) fn qname(&self, d: DeclId) -> String {
        self.qnames
            .get(d)
            .map(|q| q.to_string())
            .unwrap_or_else(|| self.p.name(d).into())
    }
    fn net_helpers(&self) {
        self.helpers.borrow_mut().extend([
            include_str!("net.ex").trim_end(),
            include_str!("async.ex").trim_end(),
            include_str!("resolve.ex").trim_end(),
        ]);
    }
    // Keep any new CSE temporaries inside the selected expression arm.
    fn lazy(&self, id: NodeId) -> Code {
        let mut lines = vec![];
        let result = self.eval(id, &mut lines)?;
        if lines.is_empty() {
            return Ok(result);
        }
        lines.push(result);
        Ok(format!("(\n{}\n)", indent(&lines.join("\n"))))
    }

    // A literal prefix or suffix of N scalars cannot match a string shorter than N,
    // even though step clamps at either end. All receivers must
    // read the same local, so eliminating the extra reads loses no effects.
    fn literal_affix(&self, args: Kids) -> Option<String> {
        use Node::*;
        let n = &self.p.nodes;
        let [slice, literal] = n.list(args) else {
            return None;
        };
        let StringLit { value } = n.get(*literal) else {
            return None;
        };
        let text = self.p.strings.get(value);
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = n.get(*slice)
        else {
            return None;
        };
        let Local { local } = n.get(receiver) else {
            return None;
        };
        if self.qname(method) != "core.type String.slice()" {
            return None;
        }
        let [start, stop] = n.list(args) else {
            return None;
        };
        let method_args = |id, name: &str| match n.get(id) {
            CallMethod {
                receiver,
                method,
                args,
                ..
            } if self.qname(method) == name
                && matches!(n.get(receiver),Local{local: other} if other==local) =>
            {
                Some(n.list(args))
            }
            _ => None,
        };
        let begin = |id| matches!(n.get(id), GetStatic { target } if self.qname(target) == "core.type String.begin");
        let prefix = begin(*start);
        let step = if prefix { *stop } else { *start };
        let [anchor, by] = method_args(step, "core.type String.step()")? else {
            return None;
        };
        if prefix {
            if !begin(*anchor) {
                return None;
            }
        } else {
            for id in [*stop, *anchor] {
                if !method_args(id, "core.type String.get end()")?.is_empty() {
                    return None;
                }
            }
        }
        let delta = match n.get(*by) {
            Int32Lit { value } => value,
            Op { op, args, .. } if op.info()?.name == "Int32.neg" => {
                let [arg] = n.list(args) else { return None };
                let Int32Lit { value } = n.get(*arg) else {
                    return None;
                };
                value.checked_neg()?
            }
            _ => return None,
        };
        let function = match (prefix, delta.signum()) {
            (true, 1) => "starts_with?",
            (false, -1) => "ends_with?",
            _ => return None,
        };
        (delta.unsigned_abs() as usize == text.chars().count()).then(|| {
            format!(
                "{}String.{function}({}, {})",
                self.module_prefix("String"),
                self.names.get(local),
                string(text)
            )
        })
    }

    // A nonempty UTF-8 literal cannot begin inside a continuation byte.
    fn strict_equality(&self, left: NodeId, right: NodeId, lines: &mut Vec<String>) -> Code {
        if let Some((text, needle)) = self.prefix_search(left, right) {
            return Ok(format!(
                "{}String.starts_with?({}, {})",
                self.module_prefix("String"),
                self.eval(text, lines)?,
                self.eval(needle, lines)?
            ));
        }
        Ok(format!(
            "({} === {})",
            self.eval(left, lines)?,
            self.eval(right, lines)?
        ))
    }

    // A default-start search equals String.begin precisely for a prefix,
    // including an empty needle. Explicit offsets have different semantics.
    fn prefix_search(&self, left: NodeId, right: NodeId) -> Option<(NodeId, NodeId)> {
        let n = &self.p.nodes;
        let begin = |id| {
            let value = match n.get(id) {
                Node::Upcast { value } => value,
                _ => id,
            };
            matches!(n.get(value), Node::GetStatic { target } if self.qname(target) == "core.type String.begin")
        };
        let search = if begin(right) {
            left
        } else if begin(left) {
            right
        } else {
            return None;
        };
        let Node::CallMethod {
            method,
            receiver,
            args,
            ..
        } = n.get(search)
        else {
            return None;
        };
        let [needle, start] = n.list(args) else {
            return None;
        };
        (self.qname(method) == "core.type String.indexOf()"
            && matches!(n.get(*start), Node::Omitted {})
            && !self.cse.borrow().shared(search)
            && self.cse.borrow().lookup(search).is_none())
        .then_some((receiver, *needle))
    }

    // Testing presence needs neither a StringIndex value nor a sentinel.
    pub(crate) fn literal_search(&self, id: NodeId) -> Option<(NodeId, &str)> {
        let n = &self.p.nodes;
        let Node::Is { value, ty } = n.get(id) else {
            return None;
        };
        self.literal_index(value, ty)
    }

    fn literal_index(&self, value: NodeId, ty: temper_tmpl::TypeId) -> Option<(NodeId, &str)> {
        let n = &self.p.nodes;
        let Node::CallMethod {
            method,
            receiver,
            args,
            ..
        } = n.get(value)
        else {
            return None;
        };
        let [needle, start] = n.list(args) else {
            return None;
        };
        let Node::StringLit { value } = n.get(*needle) else {
            return None;
        };
        let text = self.p.strings.get(value);
        (self.core_type(ty, "core.type StringIndex")
            && self.qname(method) == "core.type String.indexOf()"
            && matches!(n.get(*start), Node::Omitted {})
            && !text.is_empty())
        .then_some((receiver, text))
    }

    // StringIndexOption is represented by nonnegative byte offsets
    // and -1. Do not mistake ordinary integers in AnyValue for indices.
    fn index_guard(&self, value: NodeId, ty: temper_tmpl::TypeId) -> Option<&'static str> {
        let source = self.p.types.non_null(self.p.nodes.ty(value));
        if ![
            "core.type StringIndexOption",
            "core.type StringIndex",
            "core.type NoStringIndex",
        ]
        .iter()
        .any(|name| self.core_type(source, name))
        {
            return None;
        }
        if self.core_type(ty, "core.type StringIndex") {
            Some(">= 0")
        } else if self.core_type(ty, "core.type NoStringIndex") {
            Some("== -1")
        } else if self.core_type(ty, "core.type StringIndexOption") {
            Some(">= -1")
        } else {
            None
        }
    }

    // Other runtime values also use two-tuples. Only narrow a statically
    // known Pair (possibly null) with the same type arguments.
    fn pair_check(&self, value: NodeId, ty: temper_tmpl::TypeId) -> bool {
        self.p.types.non_null(self.p.nodes.ty(value)) == ty && self.core_type(ty, "core.type Pair")
    }

    fn local_cast_pattern(&self, body: NodeId) -> Option<(NodeId, &'static str)> {
        let n = &self.p.nodes;
        let cast = match n.get(body) {
            Node::AsNullable { value } => value,
            _ => body,
        };
        match n.get(cast) {
            Node::As { value, .. } if self.core_type(n.ty(cast), "core.type Empty") => {
                Some((value, ":ok -> :ok"))
            }
            Node::As { value, .. } if self.pair_check(value, n.ty(cast)) => {
                Some((value, "{_, _} = temper_result -> temper_result"))
            }
            _ => None,
        }
    }

    // Prefixes can update the threaded heap. A write to a plain outer
    // local requires an explicit join from sequence::lower.
    fn expression_prefix(&self, stmts: Kids) -> bool {
        let nodes = &self.p.nodes;
        nodes
            .list(stmts)
            .iter()
            .all(|&stmt| self.prefix_statement(stmt))
    }

    fn prefix_statement(&self, stmt: NodeId) -> bool {
        match self.p.nodes.get(stmt) {
            Node::Let { .. } | Node::ExprStatement { .. } => true,
            Node::Assign { local, .. } => self.threaded && self.effects.cells.contains(&local),
            Node::SetField { object, .. } => {
                self.threaded
                    && matches!(self.p.nodes.get(object), Node::Local { .. } | Node::This {})
            }
            Node::Return { .. } => self.threaded,
            Node::Block { stmts } => self.expression_prefix(stmts),
            // An await in a protected conditional moves its dispatch into
            // the recovery expression. Only heap writes can cross this join.
            Node::If { then, els, .. } if self.threaded => {
                self.prefix_statement(then) && els.is_none_or(|arm| self.prefix_statement(arm))
            }
            _ => false,
        }
    }

    fn render(&self, id: NodeId, lines: &mut Vec<String>) -> Code {
        use Node::*;
        match self.p.nodes.get(id) {
            BoolLit { value } => Ok(value.to_string()),
            Int32Lit { value } => Ok(value.to_string()),
            Int64Lit { value } => Ok(value.to_string()),
            Float64Lit { value } if value.is_finite() => {
                let text = format!("{value:?}");
                // Elixir requires a decimal point before an exponent.
                Ok(match text.split_once('e') {
                    Some((whole, exponent)) if !whole.contains('.') => {
                        format!("{whole}.0e{exponent}")
                    }
                    _ => text,
                })
            }
            Float64Lit { value } => Ok(if value.is_nan() {
                ":temper_nan"
            } else if value.is_sign_negative() {
                ":temper_negative_infinity"
            } else {
                ":temper_infinity"
            }
            .into()),
            StringLit { value } => Ok(string(self.p.strings.get(value))),
            VoidLit {} | Null {} | Omitted {} => Ok("nil".into()),
            // Keep Void distinct from its inhabitant and the integer widths
            // distinct from one another. Only emit atoms known at compile time.
            TypeValue { of } => {
                use temper_tmpl::TypeId;
                Ok(match of {
                    TypeId::VOID => ":void",
                    TypeId::BOOLEAN => ":boolean",
                    TypeId::INT32 => ":int32",
                    TypeId::INT64 => ":int64",
                    TypeId::FLOAT64 => ":float64",
                    TypeId::STRING => ":string",
                    _ => return Err(self.unsupported(id, "non-builtin type as a value")),
                }
                .into())
            }
            Is {
                ty: temper_tmpl::TypeId::STRING,
                value,
            } => Ok(format!("is_binary({})", self.eval(value, lines)?)),
            As { value, .. } if self.p.nodes.ty(id) == temper_tmpl::TypeId::STRING => Ok(format!(
                "(case {} do temper_result when is_binary(temper_result) -> temper_result; _ -> throw(:temper_bubble) end)",
                self.eval(value, lines)?
            )),
            As { value, .. } if self.pair_check(value, self.p.nodes.ty(id)) => Ok(format!(
                "(case {} do {{_, _}} = temper_result -> temper_result; _ -> throw(:temper_bubble) end)",
                self.eval(value, lines)?
            )),
            // Empty has one inhabitant. Keep it distinct from nil, including
            // when a successful cast is wrapped in a nullable result.
            Is { value, ty } if self.core_type(ty, "core.type Empty") => {
                Ok(format!("({} === :ok)", self.eval(value, lines)?))
            }
            As { value, .. } if self.core_type(self.p.nodes.ty(id), "core.type Empty") => {
                Ok(format!(
                    "(case {} do :ok -> :ok; _ -> throw(:temper_bubble) end)",
                    self.eval(value, lines)?
                ))
            }
            Is { ty, value } if self.core_type(ty, "core.type ValueResult") => Ok(format!(
                "match?({{:value, _}}, {})",
                self.eval(value, lines)?
            )),
            Is { ty, value } if self.core_type(ty, "core.type DoneResult") => {
                Ok(format!("({} === :done)", self.eval(value, lines)?))
            }
            As { value, .. } if self.core_type(self.p.nodes.ty(id), "core.type ValueResult") => {
                Ok(format!(
                    "(case {} do {{:value, _}} = temper_result -> temper_result; _ -> throw(:temper_bubble) end)",
                    self.eval(value, lines)?
                ))
            }
            Is { ty, value } if self.core_type(ty, "std/temporal.type Date") => Ok(format!(
                "is_struct({}, Elixir.Date)",
                self.eval(value, lines)?
            )),
            As { value, .. } if self.core_type(self.p.nodes.ty(id), "std/temporal.type Date") => {
                Ok(format!(
                    "(case {} do %Elixir.Date{{}} = temper_result -> temper_result; _ -> throw(:temper_bubble) end)",
                    self.eval(value, lines)?
                ))
            }
            Is { ty, value } if let Some(pattern) = self.json_pattern(ty) => {
                Ok(format!("match?({pattern}, {})", self.eval(value, lines)?))
            }
            As { value, .. } if let Some(pattern) = self.json_pattern(self.p.nodes.ty(id)) => {
                Ok(format!(
                    "(case {} do temper_result = {pattern} -> temper_result; _ -> throw(:temper_bubble) end)",
                    self.eval(value, lines)?
                ))
            }
            Is { ty, value } if self.core_type(ty, "core.type StringBuilder") => Ok(format!(
                "match?({{:temper_string_builder, ref}} when is_reference(ref), {})",
                self.eval(value, lines)?
            )),
            As { value, .. } if self.core_type(self.p.nodes.ty(id), "core.type StringBuilder") => {
                Ok(format!(
                    "(case {} do {{:temper_string_builder, ref}} = temper_result when is_reference(ref) -> temper_result; _ -> throw(:temper_bubble) end)",
                    self.eval(value, lines)?
                ))
            }
            Is { ty, value } => {
                if let Some((receiver, needle)) = self.literal_search(id) {
                    return Ok(format!(
                        "(:binary.match({}, {}) != :nomatch)",
                        self.eval(receiver, lines)?,
                        string(needle)
                    ));
                }
                if let Some(test) = self.index_guard(value, ty) {
                    if self.p.types.non_null(self.p.nodes.ty(value)) == self.p.nodes.ty(value) {
                        return Ok(format!("({} {test})", self.eval(value, lines)?));
                    }
                    return Ok(format!(
                        "(case {} do temper_result when is_integer(temper_result) and temper_result {test} -> true; _ -> false end)",
                        self.eval(value, lines)?
                    ));
                }
                if let Some(protocol) = self.dispatch_protocol(ty) {
                    return Ok(format!(
                        "(not is_nil({protocol}.impl_for({})))",
                        self.eval(value, lines)?
                    ));
                }
                let class = self.class_type(id, ty)?;
                Ok(format!("is_struct({}, {class})", self.eval(value, lines)?))
            }
            As { value, .. } => {
                if let Some(test) = self.index_guard(value, self.p.nodes.ty(id)) {
                    return Ok(format!(
                        "(case {} do temper_result when is_integer(temper_result) and temper_result {test} -> temper_result; _ -> throw(:temper_bubble) end)",
                        self.eval(value, lines)?
                    ));
                }
                if let Some(protocol) = self.dispatch_protocol(self.p.nodes.ty(id)) {
                    if matches!(self.p.nodes.get(value), Local { .. }) {
                        let local = self.eval(value, lines)?;
                        return Ok(format!(
                            "(case {protocol}.impl_for({local}) do nil -> throw(:temper_bubble); _ -> {local} end)"
                        ));
                    }
                    // Bind the operand once, including when it has effects.
                    return Ok(format!(
                        "(case {} do temper_result -> if is_nil({protocol}.impl_for(temper_result)), do: throw(:temper_bubble), else: temper_result end)",
                        self.eval(value, lines)?
                    ));
                }
                let class = self.class_type(id, self.p.nodes.ty(id))?;
                Ok(format!(
                    "(case {} do temper_result when is_struct(temper_result, {class}) -> temper_result; _ -> throw(:temper_bubble) end)",
                    self.eval(value, lines)?
                ))
            }
            GetStatic { target }
                if self.qname(target) == "std/json.type NullInterchangeContext.instance" =>
            {
                Ok(":json_context".into())
            }
            GetStatic { target } if self.available_member(target) => {
                Ok(format!("{}()", self.member_name(target)))
            }
            GetStatic { target } if self.qname(target) == "core.type Float64.pi" => {
                Ok(":math.pi()".into())
            }
            GetStatic { target } if self.qname(target) == "core.type Float64.e" => {
                Ok("2.718281828459045".into())
            }
            GetStatic { target } if self.qname(target) == "core.type StringIndex.none" => {
                Ok("(-1)".into())
            }
            GetStatic { target } if self.qname(target) == "core.type String.begin" => {
                Ok("0".into())
            }
            CallFunction { callee, args, .. } if self.available_member(callee) => {
                self.call_member(callee, None, args, lines)
            }
            This {} => Ok(self.receiver.into()),
            New { args, .. }
                if self.effects.map_calls.contains(&id) && self.p.nodes.list(args).is_empty() =>
            {
                Ok(self.new_map_builder("{[], %{}}"))
            }
            New { args, .. }
                if self.effects.list_calls.contains(&id) && self.p.nodes.list(args).is_empty() =>
            {
                Ok(self.new_list_builder("[]"))
            }
            GetModuleLet { target }
                if let Some(special) = self.regex_special(&self.qname(target)) =>
            {
                Ok(special.into())
            }
            New { ctor, args, .. } if self.qname(ctor).starts_with("std/regex.") => {
                self.regex_node(id, &self.qname(ctor), self.method_args(args), lines)
            }
            CallFunction { callee, args, .. } if self.qname(callee).starts_with("std/regex.") => {
                self.regex_node(id, &self.qname(callee), self.method_args(args), lines)
            }
            GetField { field, object }
                if self.qname(field).starts_with("std/regex.type ")
                    && matches!(
                        self.p.name(field),
                        "full"
                            | "groups"
                            | "name"
                            | "value"
                            | "begin"
                            | "end"
                            | "data"
                            | "item"
                            | "items"
                            | "min"
                            | "max"
                            | "negated"
                            | "reluctant"
                    ) =>
            {
                Ok(format!(
                    "({}).{}",
                    self.eval(object, lines)?,
                    self.p.name(field)
                ))
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "std/temporal.type Date.constructor()" =>
            {
                self.date_new();
                Ok(format!(
                    "temper_date({})",
                    self.args(args, lines)?.join(", ")
                ))
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "std/json.type OrNullJsonAdapter.constructor()"
                    && let [adapter] = self.method_args(args) =>
            {
                Ok(format!(
                    "{{:json_nullable, make_ref(), {}}}",
                    self.eval(*adapter, lines)?
                ))
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "std/json.type JsonSyntaxTreeProducer.constructor()"
                    && self.method_args(args).is_empty() =>
            {
                Ok(self.new_json_tree())
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "std/json.type JsonTextProducer.constructor()"
                    && self.json_default_context(self.method_args(args)) =>
            {
                Ok(self.new_json())
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "core.type DenseBitVector.constructor()" =>
            {
                let [capacity] = self.p.nodes.list(args) else {
                    return Err(self.unsupported(id, "DenseBitVector constructor arity"));
                };
                self.new_bits(*capacity, lines)
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "core.type Deque.constructor()"
                    && self.p.nodes.list(args).is_empty() =>
            {
                Ok(self.new_deque())
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "core.type StringBuilder.constructor()" =>
            {
                if !self.p.nodes.list(args).is_empty() {
                    return Err(self.unsupported(id, "StringBuilder constructor arity"));
                }
                Ok(self.new_builder())
            }
            New { ctor, .. } if self.qname(ctor).starts_with("std/json.") => {
                Err(self.unsupported(id, self.qname(ctor)))
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "std/net.type NetRequest.constructor()"
                    && let [url] = self.p.nodes.list(args) =>
            {
                self.helpers.borrow_mut().insert("defp temper_request(state, url) do\n  key = make_ref()\n  {key, Elixir.Map.put(state, key, {url, nil})}\nend");
                Ok(format!(
                    "temper_request({}, {})",
                    self.heap,
                    self.eval(*url, lines)?
                ))
            }
            New { ctor, .. } if self.qname(ctor) == "core.type PromiseBuilder.constructor()" => {
                self.helpers.borrow_mut().insert("defp temper_builder(state) do\n  key = make_ref()\n  {{:builder, key}, Elixir.Map.put(state, key, {:pending, :queue.new()})}\nend");
                Ok(format!("temper_builder({})", self.heap))
            }
            New { ctor, args, .. } if self.qname(ctor) == "core.type Map.constructor()" => {
                let [entries] = self.p.nodes.list(args) else {
                    return Err(self.unsupported(id, "Map constructor arity"));
                };
                if let ListLit { items } = self.p.nodes.get(*entries)
                    && self.p.nodes.list(items).is_empty()
                {
                    return Ok("%{}".into());
                }
                Ok(format!(
                    "{}Map.new({})",
                    self.module_prefix("Map"),
                    self.eval(*entries, lines)?
                ))
            }
            New { ctor, args, .. }
                if self.qname(ctor) == "core.type ValueResult.constructor()"
                    && let [value] = self.p.nodes.list(args) =>
            {
                Ok(format!("{{:value, {}}}", self.eval(*value, lines)?))
            }
            New { ctor, args, .. } if crate::sequence::success_member(self.p, ctor) => {
                let value = self.p.nodes.list(args)[0];
                Ok(format!("{{:ok, {}}}", self.eval(value, lines)?))
            }
            GetField { field, object } if crate::sequence::success_member(self.p, field) => {
                Ok(format!("elem({}, 1)", self.eval(object, lines)?))
            }
            New { ctor, args, .. } if self.qname(ctor) == "core.type Pair.constructor()" => {
                let [key, value] = self.p.nodes.list(args) else {
                    return Err(self.unsupported(id, "Pair constructor arity"));
                };
                Ok(format!(
                    "{{{}, {}}}",
                    self.eval(*key, lines)?,
                    self.eval(*value, lines)?
                ))
            }
            GetField { field, object }
                if matches!(
                    self.qname(field).as_str(),
                    "std/temporal.type Date.year"
                        | "std/temporal.type Date.month"
                        | "std/temporal.type Date.day"
                ) =>
            {
                Ok(format!(
                    "({}).{}",
                    self.eval(object, lines)?,
                    self.p.name(field)
                ))
            }
            GetField { field, object }
                if matches!(
                    self.qname(field).as_str(),
                    "std/json.type JsonArray.elements"
                        | "std/json.type JsonObject.properties"
                        | "std/json.type JsonString.content"
                        | "std/json.type JsonInt32.content"
                        | "std/json.type JsonInt64.content"
                        | "std/json.type JsonFloat64.content"
                        | "std/json.type JsonNumericToken.content"
                        | "std/json.type JsonBoolean.content"
                ) =>
            {
                Ok(format!("elem({}, 2)", self.eval(object, lines)?))
            }
            GetField { field, object } if self.qname(field) == "core.type ValueResult.value" => {
                Ok(format!("elem({}, 1)", self.eval(object, lines)?))
            }
            GetField { field, object }
                if self.core_type(self.p.nodes.ty(object), "core.type Pair") =>
            {
                let index = match self.p.name(field) {
                    "key" => 0,
                    "value" => 1,
                    _ => return Err(self.unsupported(id, "unknown Pair field")),
                };
                Ok(format!("elem({}, {index})", self.eval(object, lines)?))
            }
            New { ctor, args, .. } if self.available_member(ctor) => {
                self.construct(ctor, args, lines)
            }
            GetField { field, object } if self.available_member(field) => {
                self.read_field(field, object, lines)
            }
            CallMethod {
                method,
                receiver,
                args,
                ..
            } if self.available_member(method) => {
                self.call_member(method, Some(receiver), args, lines)
            }
            GetModuleLet { target } if self.main_local(target) => Ok(self.local_read(target)),
            GetModuleLet { target }
                if self.imports.symbols.contains_key(&target)
                    || self.initializer(target).is_some() && !self.console(target) =>
            {
                Ok(format!("{}()", self.root_name(target)))
            }
            Local { local } => Ok(self.local_read(local)),
            FunctionRef { target }
                if self.available_member(target) || self.available_function(target) =>
            {
                let sig = self
                    .p
                    .types
                    .signature(self.p.decls.get(target).ty)
                    .ok_or_else(|| self.unsupported(id, "missing function signature"))?;
                if self.effects.needs(target) {
                    return Err(self.unsupported(id, "capture requiring state"));
                }
                // CallValue has one slot per parameter, including Omitted
                // nodes. Capture full arity so nil reaches the callee's lazy
                // defaults just as it does for a direct call.
                let name = if self.available_member(target) {
                    self.member_name(target)
                } else {
                    self.root_name(target)
                };
                Ok(format!("&{name}/{}", sig.params.len()))
            }
            FunctionLiteral { decl, body, .. } => self.closure(id, decl, body),
            // MAY_BUBBLE is handled by the same recovery path as direct calls.
            // Only the state convention changes the arity of a callback.
            CallValue { callee, args, .. } => {
                let function = self.eval(callee, lines)?;
                let mut values = self.args(args, lines)?;
                let handler = self.effects.handler_calls.contains(&id);
                if handler {
                    values.push(self.heap.to_owned());
                }
                let function = if handler || matches!(self.p.nodes.get(callee), Local { .. }) {
                    function
                } else {
                    format!("({function})")
                };
                Ok(format!("{function}.({})", values.join(", ")))
            }
            ListLit { items } => Ok(format!("[{}]", self.args(items, lines)?.join(", "))),
            ToFun { value } | FromFun { value } => self.eval(value, lines),
            Downcast { value } | Upcast { value } | AsNullable { value } | NonNull { value } => {
                self.eval(value, lines)
            }
            IsNull { value } => Ok(format!("is_nil({})", self.eval(value, lines)?)),
            // Keep statements inside the selected expression arm.
            BlockValue { stmts, value } if self.expression_prefix(stmts) => {
                let mut bindings = self
                    .p
                    .nodes
                    .list(stmts)
                    .iter()
                    .map(|&s| self.stmt(s, None))
                    .collect::<Result<Vec<_>, _>>()?;
                if self.threaded {
                    lines.append(&mut bindings);
                    self.eval(value, lines)
                } else {
                    bindings.push(self.lazy(value)?);
                    Ok(format!("(\n{}\n)", indent(&bindings.join("\n"))))
                }
            }
            Identical { left, right } | EqNullable { left, right, .. }
                if self.map_operand(left) || self.map_operand(right) =>
            {
                Err(self.unsupported(id, "map identity comparison"))
            }
            Identical { left, right } | EqNullable { left, right, .. } => {
                self.strict_equality(left, right, lines)
            }
            Or { left, right } => Ok(format!(
                "({} or {})",
                self.eval(left, lines)?,
                self.lazy(right)?
            )),
            And { left, right } => Ok(format!(
                "({} and {})",
                self.eval(left, lines)?,
                self.lazy(right)?
            )),
            Coalesce { left, right } => Ok(format!(
                "(case {} do nil -> {}; temper_result -> temper_result end)",
                self.eval(left, lines)?,
                self.lazy(right)?
            )),
            IfValue { cond, then, els } => {
                let test = self.eval(cond, lines)?;
                // The argument list already delimits a negated predicate.
                let test = if test.starts_with("(not ") && test.ends_with(')') {
                    &test[1..test.len() - 1]
                } else {
                    &test
                };
                // Render each arm once, keeping its temporaries local.
                let yes = self.conditional_arm(then)?;
                let no = self.conditional_arm(els)?;
                let compact = format!("if({test}, do: {yes}, else: {no})");
                if !compact.contains('\n') && compact.chars().count() <= 98 {
                    return Ok(compact);
                }
                Ok(format!(
                    "if {test} do\n{}\nelse\n{}\nend",
                    indent(&yes),
                    indent(&no)
                ))
            }
            Bubble { .. } => Ok("throw(:temper_bubble)".into()),
            Panic {} => Ok("raise(\"Temper panic\")".into()),
            OrElse { body, fallback }
                if let Some(code) = self.cast_field_or(body, fallback, lines) =>
            {
                code
            }
            OrElse { body, fallback }
                if let Some((value, pattern)) = self.local_cast_pattern(body)
                    && matches!(self.p.nodes.get(value), Local { .. }) =>
            {
                Ok(format!(
                    "case {} do\n  {pattern}\n  _ -> {}\nend",
                    self.eval(value, lines)?,
                    self.lazy(fallback)?
                ))
            }
            // Only the cast can fail when the receiver is a local or
            // literal. Keep the fallback in the miss arm, including its effects.
            OrElse { body, fallback }
                if let As { value, .. } = self.p.nodes.get(body)
                    && let Some((receiver, needle)) =
                        self.literal_index(value, self.p.nodes.ty(body))
                    && (matches!(self.p.nodes.get(receiver), Local { .. } | StringLit { .. })
                        || matches!(self.p.nodes.get(receiver), NonNull { value }
                            if matches!(self.p.nodes.get(value), Local { .. }))) =>
            {
                Ok(format!(
                    "case :binary.match({}, {}) do\n  {{temper_result, _}} -> temper_result\n  :nomatch -> {}\nend",
                    self.eval(receiver, lines)?,
                    string(needle),
                    self.lazy(fallback)?
                ))
            }
            OrElse { body, fallback } => Ok(format!(
                "(try do {} catch :temper_bubble -> {} end)",
                self.lazy(body)?,
                self.lazy(fallback)?
            )),
            CallFunction { callee, args, .. }
                if self.qname(callee) == "std/net.responseEtag()"
                    && let [response] = self.p.nodes.list(args) =>
            {
                Ok(format!("elem({}, 3)", self.eval(*response, lines)?))
            }
            CallFunction { callee, args, .. }
                if self.qname(callee) == "std/net.postIfMatch()"
                    && let [url, body, mime, validator] = self.p.nodes.list(args) =>
            {
                self.net_helpers();
                let url = self.eval(*url, lines)?;
                let body = self.eval(*body, lines)?;
                let mime = self.eval(*mime, lines)?;
                let validator = self.eval(*validator, lines)?;
                Ok(format!(
                    "temper_send({}, {{{url}, {{{body}, {mime}}}}}, {validator})",
                    self.heap
                ))
            }
            CallFunction { callee, args, .. }
                if self.qname(callee) == "std/net.getIfNoneMatch()"
                    && let [url, validator] = self.p.nodes.list(args) =>
            {
                self.net_helpers();
                let url = self.eval(*url, lines)?;
                let validator = self.eval(*validator, lines)?;
                Ok(format!(
                    "temper_send({}, {{{url}, nil}}, {validator})",
                    self.heap
                ))
            }
            CallFunction { callee, args, .. } if self.available_function(callee) => {
                let mut values = self.call_arguments(id, callee, args, lines)?;
                if let Some(slot) = self.effects.specialized.get(&id) {
                    values.insert(0, self.heap.into());
                    return Ok(format!(
                        "{}({})",
                        self.variant_name(callee, slot),
                        values.join(", ")
                    ));
                }
                if self.effects.needs(callee) {
                    values.insert(0, self.heap.into());
                }
                Ok(format!("{}({})", self.root_name(callee), values.join(", ")))
            }
            CallFunction { callee, args, .. }
                if matches!(
                    self.qname(callee).as_str(),
                    "core.type String.fromCodePoint()" | "core.type String.fromCodePoints()"
                ) =>
            {
                let [input] = self.p.nodes.list(args) else {
                    return Err(self.unsupported(id, "code point constructor arity"));
                };
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("string_scalar.ex").trim_end());
                let value = self.eval(*input, lines)?;
                if self.qname(callee).ends_with("fromCodePoint()") {
                    Ok(format!("temper_scalar({value})"))
                } else {
                    Ok(format!(
                        "{}Enum.map_join({value}, &temper_scalar/1)",
                        self.module_prefix("Enum")
                    ))
                }
            }
            CallFunction { callee, args, .. }
                if self.qname(callee) == "core.empty()" && self.p.nodes.list(args).is_empty() =>
            {
                Ok(":ok".into())
            }
            CallFunction { callee, args, .. }
                if self.qname(callee) == "core.safeAdaptGeneratorFn()"
                    && let [step] = self.p.nodes.list(args)
                    && matches!(self.p.nodes.get(*step),FunctionLiteral{decl,..} if self.effects.handlers.contains(&decl)) =>
            {
                self.eval(*step, lines)
            }
            CallFunction { callee, args, .. } if self.qname(callee) == "core.async()" => {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("async.ex").trim_end());
                Ok(format!(
                    "temper_async({}, {})",
                    self.heap,
                    self.args(args, lines)?.join(", ")
                ))
            }
            CallFunction { callee, args, .. }
                if matches!(
                    self.qname(callee).as_str(),
                    "core.awakeUpon()" | "core.getPromiseResultSync()"
                ) =>
            {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("await.ex").trim_end());
                let name = if self.qname(callee) == "core.awakeUpon()" {
                    "temper_await"
                } else {
                    "temper_result"
                };
                Ok(format!(
                    "{name}({}, {})",
                    self.heap,
                    self.args(args, lines)?.join(", ")
                ))
            }
            CallFunction { callee, .. } if self.qname(callee) == "core.doneResult()" => {
                Ok(":done".into())
            }
            CallFunction { callee, args, .. }
                if self.qname(callee).starts_with("std/temporal.type Date.") =>
            {
                let values = self.args(args, lines)?;
                match (self.qname(callee).as_str(), values.as_slice()) {
                    ("std/temporal.type Date.today()", []) => Ok("Elixir.Date.utc_today()".into()),
                    ("std/temporal.type Date.fromIsoString()", [text]) => {
                        self.date_parse();
                        Ok(format!("temper_date_parse({text})"))
                    }
                    ("std/temporal.type Date.yearsBetween()", [a, b]) => {
                        self.date_years();
                        Ok(format!("temper_date_years({a}, {b})"))
                    }
                    ("std/temporal.type Date.decodeFromJson()", [tree, ic]) => {
                        self.date_parse();
                        Ok(format!(
                            "(case {{{tree}, {ic}}} do {{{{:json_string, _, text}}, _}} -> temper_date_parse(text); _ -> throw(:temper_bubble) end)"
                        ))
                    }
                    _ => Err(self.unsupported(id, self.qname(callee))),
                }
            }
            CallFunction { callee, args, .. }
                if self.p.nodes.list(args).is_empty()
                    && let Some(tag) = (match self.qname(callee).as_str() {
                        "std/json.int32JsonAdapter()" => Some("json_int"),
                        "std/json.int64JsonAdapter()" => Some("json_long"),
                        "std/json.stringJsonAdapter()" => Some("json_string"),
                        "std/json.booleanJsonAdapter()" => Some("json_boolean"),
                        "std/json.float64JsonAdapter()" => Some("json_float"),
                        _ => None,
                    }) =>
            {
                Ok(format!("{{:json_scalar, make_ref(), :{tag}}}"))
            }
            CallFunction { callee, args, .. }
                if self.qname(callee) == "std/json.listJsonAdapter()"
                    && let [adapter] = self.p.nodes.list(args) =>
            {
                Ok(format!(
                    "{{:json_list, make_ref(), {}}}",
                    self.eval(*adapter, lines)?
                ))
            }
            CallFunction { callee, args, .. }
                if self.qname(callee) == "std/json.parseJson()"
                    && let [text] = self.p.nodes.list(args) =>
            {
                self.helpers
                    .borrow_mut()
                    .insert(include_str!("json_parse.ex").trim_end());
                Ok(format!(
                    "temper_json_parse({}, :tree)",
                    self.eval(*text, lines)?
                ))
            }
            CallFunction { callee, .. } => Err(self.unsupported(id, self.qname(callee))),
            CallMethod {
                method,
                receiver,
                args,
                ..
            } => {
                let q = self.qname(method);
                let args = self.method_args(args);
                if self.testing.is_some()
                    && let Some(op) = crate::state::test_op(self.p, method)
                {
                    return self.test_call(id, receiver, op, args, lines);
                }
                match (q.as_str(), args) {
                    (name, _)
                        if name.starts_with("std/regex.type Regex.")
                            || name.starts_with("std/regex.type RegexNode.") =>
                    {
                        self.regex_call(id, name, receiver, args, lines)
                    }
                    ("std/temporal.type Date.toString()", []) => Ok(format!(
                        "Elixir.Date.to_iso8601({})",
                        self.eval(receiver, lines)?
                    )),
                    ("std/temporal.type Date.get dayOfWeek()", []) => {
                        self.date_weekday();
                        Ok(format!(
                            "temper_date_weekday({})",
                            self.eval(receiver, lines)?
                        ))
                    }
                    (
                        "std/json.type JsonAdapter.encodeToJson()"
                        | "std/json.type JsonAdapter.decodeFromJson()"
                        | "std/json.type OrNullJsonAdapter.encodeToJson()"
                        | "std/json.type OrNullJsonAdapter.decodeFromJson()",
                        [x, y],
                    ) => {
                        let a = self.eval(receiver, lines)?;
                        let x = self.eval(*x, lines)?;
                        let y = self.eval(*y, lines)?;
                        if q.ends_with("encodeToJson()") {
                            self.json_events();
                            self.helpers
                                .borrow_mut()
                                .insert(include_str!("json_encode.ex").trim_end());
                            Ok(format!("temper_json_encode({}, {a}, {x}, {y})", self.heap))
                        } else {
                            self.integer_float_helper();
                            self.helpers.borrow_mut().extend([
                                include_str!("json_decode.ex").trim_end(),
                                include_str!("float_checked.ex").trim_end(),
                                include_str!("json_integer.ex").trim_end(),
                                include_str!("parse_float.ex").trim_end(),
                                include_str!("json_float.ex").trim_end(),
                            ]);
                            Ok(format!("temper_json_decode({a}, {x}, {y})"))
                        }
                    }
                    (
                        "std/json.type JsonObject.propertyValueOrNull()"
                        | "std/json.type JsonObject.propertyValueOrBubble()",
                        [key],
                    ) => {
                        let object = self.eval(receiver, lines)?;
                        let key = self.eval(*key, lines)?;
                        let last = format!(
                            "Elixir.List.last(Elixir.Map.get(elem({object}, 2), {key}, []))"
                        );
                        Ok(if q.ends_with("OrBubble()") {
                            format!("({last} || throw(:temper_bubble))")
                        } else {
                            last
                        })
                    }
                    (_, []) if let Some(projection) = self.json_projection(&q) => {
                        Ok(projection.replace("{}", &self.eval(receiver, lines)?))
                    }
                    ("core.type PromiseBuilder.get promise()", []) => {
                        Ok(format!("elem({}, 1)", self.eval(receiver, lines)?))
                    }
                    ("core.type PromiseBuilder.complete()", [_])
                    | ("core.type PromiseBuilder.breakPromise()", []) => {
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("resolve.ex").trim_end());
                        let builder = self.eval(receiver, lines)?;
                        let value = if let [arg] = args {
                            format!("{{:ok, {}}}", self.eval(*arg, lines)?)
                        } else {
                            ":broken".into()
                        };
                        Ok(format!("temper_resolve({}, {builder}, {value})", self.heap))
                    }
                    ("std/net.type NetRequest.post()", [body, mime]) => {
                        self.helpers.borrow_mut().insert("defp temper_post(state, key, body, mime) do\n  {url, _} = Elixir.Map.fetch!(state, key)\n  {nil, %{state | key => {url, {body, mime}}}}\nend");
                        let request = self.eval(receiver, lines)?;
                        let body = self.eval(*body, lines)?;
                        let mime = self.eval(*mime, lines)?;
                        Ok(format!(
                            "temper_post({}, {request}, {body}, {mime})",
                            self.heap
                        ))
                    }
                    ("std/net.type NetRequest.send()", []) => {
                        self.net_helpers();
                        Ok(format!(
                            "temper_send({}, Elixir.Map.fetch!({}, {}), nil)",
                            self.heap,
                            self.heap,
                            self.eval(receiver, lines)?
                        ))
                    }
                    ("std/net.type NetResponse.get status()", []) => {
                        Ok(format!("elem({}, 0)", self.eval(receiver, lines)?))
                    }
                    ("std/net.type NetResponse.get contentType()", []) => {
                        Ok(format!("elem({}, 1)", self.eval(receiver, lines)?))
                    }
                    ("std/net.type NetResponse.get bodyContent()", []) => {
                        Ok(format!("elem({}, 2)", self.eval(receiver, lines)?))
                    }
                    ("core.type SafeGenerator.nextSafe()", []) => {
                        self.helpers.borrow_mut().insert("defp temper_next_safe(state, {step, initial} = generator) do\n  step.(generator, Elixir.Map.merge(initial, state))\nend");
                        Ok(format!(
                            "temper_next_safe({}, {})",
                            self.heap,
                            self.eval(receiver, lines)?
                        ))
                    }
                    (
                        "core.type Int32.min()"
                        | "core.type Int64.min()"
                        | "core.type Int32.max()"
                        | "core.type Int64.max()",
                        [other],
                    ) => {
                        let op = if q.ends_with(".min()") { "min" } else { "max" };
                        Ok(format!(
                            "Elixir.Kernel.{op}({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*other, lines)?
                        ))
                    }
                    ("core.type String.toInt32()" | "core.type String.toInt64()", [] | [_]) => {
                        let text = self.eval(receiver, lines)?;
                        let radix = match args {
                            [base] => self.eval(*base, lines)?,
                            _ => "10".into(),
                        };
                        let limit = if q.ends_with("toInt32()") {
                            1_u64 << 31
                        } else {
                            1_u64 << 63
                        };
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("parse_integer.ex").trim_end());
                        Ok(format!("temper_parse_integer({text}, {radix}, {limit})"))
                    }
                    ("core.type Int32.toInt64()", []) => self.eval(receiver, lines),
                    ("core.type Int64.toInt32Unsafe()", []) => {
                        self.needs_wrap.set(true);
                        Ok(format!("temper_wrap({}, 32)", self.eval(receiver, lines)?))
                    }
                    ("core.type Int64.toInt32()", []) => {
                        self.helpers.borrow_mut().insert("defp temper_narrow(n) when n in -2147483648..2147483647, do: n\ndefp temper_narrow(_), do: throw(:temper_bubble)");
                        Ok(format!("temper_narrow({})", self.eval(receiver, lines)?))
                    }
                    (name, args) if let Some(projection) = maps::Projection::of(name) => {
                        self.map_projection(id, receiver, name, projection, args, lines)
                    }
                    ("core.type Mapped.toMap()", []) => self.eval(receiver, lines),
                    ("core.type Mapped.get length()", []) => {
                        Ok(format!("map_size({})", self.eval(receiver, lines)?))
                    }
                    ("core.type Mapped.has()", [key]) => Ok(format!(
                        "{}Map.has_key?({}, {})",
                        self.module_prefix("Map"),
                        self.eval(receiver, lines)?,
                        self.eval(*key, lines)?
                    )),
                    ("core.type Mapped.getOr()", [key, fallback]) => Ok(format!(
                        "{}Map.get({}, {}, {})",
                        self.module_prefix("Map"),
                        self.eval(receiver, lines)?,
                        self.eval(*key, lines)?,
                        self.eval(*fallback, lines)?
                    )),
                    ("core.type Mapped.get()", [key]) => {
                        self.helpers.borrow_mut().insert("defp temper_map_get(map, key) do\n  case Elixir.Map.fetch(map, key) do\n    {:ok, value} -> value\n    :error -> throw(:temper_bubble)\n  end\nend");
                        Ok(format!(
                            "temper_map_get({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*key, lines)?
                        ))
                    }
                    ("core.type String.split()", [sep]) => {
                        self.split_string(receiver, *sep, false, lines)
                    }
                    ("core.type List.get length()" | "core.type Listed.get length()", []) => {
                        Ok(format!("length({})", self.eval(receiver, lines)?))
                    }
                    ("core.type Listed.get isEmpty()", []) => {
                        Ok(format!("({} === [])", self.eval(receiver, lines)?))
                    }
                    ("core.type List.get()" | "core.type Listed.get()", [index]) => {
                        // Preserve receiver-first evaluation. :lists.nth raises
                        // for nonpositive positions, including negative Temper indices.
                        self.helpers
                            .borrow_mut()
                            .insert("defp temper_at(xs, index), do: :lists.nth(index + 1, xs)");
                        Ok(format!(
                            "temper_at({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*index, lines)?
                        ))
                    }
                    ("core.type Listed.toList()" | "core.type List.toList()", []) => {
                        self.eval(receiver, lines)
                    }
                    ("core.type Listed.getOr()" | "core.type List.getOr()", [index, fallback]) => {
                        let items = self.eval(receiver, lines)?;
                        let index = self.eval(*index, lines)?;
                        let fallback = self.eval(*fallback, lines)?;
                        Ok(self.list_get_or(&items, &index, &fallback))
                    }
                    ("core.type Listed.sorted()", [compare]) => {
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("stable_sort.ex").trim_end());
                        Ok(format!(
                            "temper_sorted({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*compare, lines)?
                        ))
                    }
                    ("core.type Listed.join()", [separator, callback]) => {
                        if let Some((text, pattern)) = self.replacement_split(receiver, *callback) {
                            let text = self.eval(text, lines)?;
                            let pattern = self.eval(pattern, lines)?;
                            let replacement = self.eval(*separator, lines)?;
                            return Ok(format!(
                                ":binary.replace({text}, {pattern}, {replacement}, [:global])"
                            ));
                        }
                        self.enumerate(receiver, *callback, "map_join", Some(*separator), lines)
                    }
                    ("core.type List.slice()" | "core.type Listed.slice()", [begin, end]) => {
                        self.helpers.borrow_mut().insert("defp temper_list_slice(xs, first, last) do\n  start = Elixir.Kernel.max(first, 0)\n  Elixir.Enum.slice(xs, start, Elixir.Kernel.max(last - start, 0))\nend");
                        Ok(format!(
                            "temper_list_slice({}, {}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*begin, lines)?,
                            self.eval(*end, lines)?
                        ))
                    }
                    ("core.type Listed.map()", [callback]) => {
                        self.enumerate(receiver, *callback, "map", None, lines)
                    }
                    ("core.type Listed.filter()", [callback]) => {
                        if let Some((text, separator)) = self.nonempty_split(receiver, *callback) {
                            return self.split_string(text, separator, true, lines);
                        }
                        self.enumerate(receiver, *callback, "filter", None, lines)
                    }
                    ("core.type Listed.reduce()", [callback]) => {
                        self.enumerate(receiver, *callback, "reduce", None, lines)
                    }
                    ("core.type Listed.reduceFrom()", [initial, callback]) => {
                        self.enumerate(receiver, *callback, "reduce", Some(*initial), lines)
                    }
                    ("core.type String.get end()", []) => {
                        Ok(format!("byte_size({})", self.eval(receiver, lines)?))
                    }
                    ("core.type String.get isEmpty()", []) => {
                        Ok(format!("({} === \"\")", self.eval(receiver, lines)?))
                    }
                    ("core.type String.hasIndex()", [index]) => Ok(format!(
                        "(byte_size({}) > {})",
                        self.eval(receiver, lines)?,
                        self.eval(*index, lines)?
                    )),
                    ("core.type String.get()", [index]) => {
                        self.string_helper(include_str!("string_get.ex"));
                        Ok(format!(
                            "temper_get({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*index, lines)?
                        ))
                    }
                    ("core.type String.next()" | "core.type String.prev()", [index]) => {
                        self.string_helper(include_str!("string_step.ex"));
                        let step = if q == "core.type String.next()" {
                            1
                        } else {
                            -1
                        };
                        Ok(format!(
                            "temper_step({}, {}, {step})",
                            self.eval(receiver, lines)?,
                            self.eval(*index, lines)?
                        ))
                    }
                    ("core.type StringIndexOption.compareTo()", [other]) => {
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("compare.ex").trim_end());
                        Ok(format!(
                            "temper_compare({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*other, lines)?
                        ))
                    }
                    ("core.type StringIndexOption.eq()", [other]) => {
                        self.strict_equality(receiver, *other, lines)
                    }
                    ("core.type String.indexOf()", [needle] | [needle, _]) => {
                        self.string_helper(include_str!("string_step.ex"));
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("string_search.ex").trim_end());
                        let text = self.eval(receiver, lines)?;
                        let needle = self.eval(*needle, lines)?;
                        let offset = match args {
                            [_, start] => self.eval(*start, lines)?,
                            _ => "0".into(),
                        };
                        Ok(format!("temper_search({text}, {needle}, {offset})"))
                    }
                    ("core.type String.step()", [index, by]) => {
                        self.string_helper(include_str!("string_step.ex"));
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("string_move.ex").trim_end());
                        Ok(format!(
                            "temper_move({}, {}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*index, lines)?,
                            self.eval(*by, lines)?
                        ))
                    }
                    ("core.type String.countBetween()", [start, end])
                    | ("core.type String.hasAtLeast()", [start, end, _]) => {
                        self.string_helper(include_str!("string_slice.ex"));
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("string_count.ex").trim_end());
                        let slice = format!(
                            "temper_slice({}, {}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*start, lines)?,
                            self.eval(*end, lines)?
                        );
                        if let [_, _, minimum] = args {
                            self.helpers
                                .borrow_mut()
                                .insert(include_str!("string_minimum.ex").trim_end());
                            Ok(format!(
                                "temper_at_least({slice}, {})",
                                self.eval(*minimum, lines)?
                            ))
                        } else {
                            Ok(format!("temper_count({slice}, 0, :all)"))
                        }
                    }
                    (
                        "core.type String.toFloat64()"
                        | "core.type Int32.toFloat64()"
                        | "core.type Int64.toFloat64()"
                        | "core.type Int64.toFloat64Unsafe()",
                        _,
                    ) => self.float_method(id, &q, receiver, args, lines),
                    (name, _) if name.starts_with("core.type Float64.") => {
                        self.float_method(id, name, receiver, args, lines)
                    }
                    ("core.type Int32.toString()" | "core.type Int64.toString()", [base]) => {
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("integer_string.ex").trim_end());
                        Ok(format!(
                            "temper_integer_string({}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*base, lines)?
                        ))
                    }
                    ("core.type String.slice()", [start, end]) => {
                        self.string_helper(include_str!("string_slice.ex"));
                        Ok(format!(
                            "temper_slice({}, {}, {})",
                            self.eval(receiver, lines)?,
                            self.eval(*start, lines)?,
                            self.eval(*end, lines)?
                        ))
                    }
                    ("core.type Console.log()", [msg]) if matches!(self.p.nodes.get(receiver),GetModuleLet{target} if self.console(target)) => {
                        Ok(format!(
                            "{}IO.puts({})",
                            self.module_prefix("IO"),
                            self.eval(*msg, lines)?
                        ))
                    }
                    (
                        "core.type Int32.toString()"
                        | "core.type Int64.toString()"
                        | "core.type Boolean.toString()"
                        | "core.type String.toString()",
                        [],
                    ) => Ok(format!("to_string({})", self.eval(receiver, lines)?)),
                    _ => Err(self.unsupported(id, q)),
                }
            }
            Op { op, args, .. } => {
                let name = op.info().unwrap().name;
                if let Some(op) = name.strip_prefix("Int32.")
                    && let Some(test) = self.list_length_test(op, args, lines)
                {
                    return test;
                }
                // Empty? has only :ok and nil, so comparing the two values
                // directly is equivalent to comparing their nullness.
                if name == "Boolean.eq"
                    && let &[a, b] = self.p.nodes.list(args)
                    && let (IsNull { value: left }, IsNull { value: right }) =
                        (self.p.nodes.get(a), self.p.nodes.get(b))
                    && [left, right].iter().all(|&id| {
                        self.core_type(
                            self.p.types.non_null(self.p.nodes.ty(id)),
                            "core.type Empty",
                        )
                    })
                {
                    return self.strict_equality(left, right, lines);
                }
                if name == "String.eq"
                    && let Some(affix) = self.literal_affix(args)
                {
                    return Ok(affix);
                }
                if name == "String.cat" {
                    if let Some(literal) = self.literal_string(id) {
                        return Ok(literal);
                    }
                    if let Some(chain) = self.string_chain(id, lines) {
                        return chain;
                    }
                    if self.runs_type_errors
                        && let [left, right] = self.p.nodes.list(args)
                    {
                        let left = self.string_operand(*left, lines)?;
                        let right = self.string_operand(*right, lines)?;
                        return Ok(format!("({left} <> {right})"));
                    }
                }
                if let [arg] = self.p.nodes.list(args) {
                    match (name, self.p.nodes.get(*arg)) {
                        ("Int32.neg", Int32Lit { value }) => {
                            return Ok(value.wrapping_neg().to_string());
                        }
                        ("Int64.neg", Int64Lit { value }) => {
                            return Ok(value.wrapping_neg().to_string());
                        }
                        _ => {}
                    }
                }
                let bounded = self.bounded_offset(name, args);
                let args = self.args(args, lines)?;
                if let (Some(symbol), [a, b]) = (bounded, args.as_slice()) {
                    return Ok(format!("({a} {symbol} {b})"));
                }
                if name.ends_with(".cmp")
                    || matches!(
                        name,
                        "Float64.eq" | "Float64.lt" | "Float64.le" | "Float64.gt" | "Float64.ge"
                    )
                {
                    self.helpers
                        .borrow_mut()
                        .insert(include_str!("compare.ex").trim_end());
                    let cmp = if name.starts_with("Float64.") {
                        self.helpers
                            .borrow_mut()
                            .insert(include_str!("float_compare.ex").trim_end());
                        format!("temper_float_compare({})", args.join(", "))
                    } else {
                        format!("temper_compare({})", args.join(", "))
                    };
                    if name.ends_with(".cmp") {
                        return Ok(cmp);
                    }
                    return operation(name, &[cmp, "0".into()], self.needs_wrap, "")
                        .ok_or_else(|| self.unsupported(id, name));
                }
                if name == "Float64.pow" {
                    self.helpers.borrow_mut().extend([
                        include_str!("float_pow.ex").trim_end(),
                        include_str!("float_negative.ex").trim_end(),
                    ]);
                    return Ok(format!("temper_pow({})", args.join(", ")));
                }
                if let Some(op @ ("add" | "sub" | "mul" | "div" | "mod" | "neg")) =
                    name.strip_prefix("Float64.")
                {
                    self.float_arithmetic();
                    return Ok(if op == "neg" {
                        format!("temper_float_op(:mul, {}, -1.0)", args[0])
                    } else {
                        format!("temper_float_op(:{op}, {})", args.join(", "))
                    });
                }
                operation(name, &args, self.needs_wrap, self.module_prefix("Bitwise"))
                    .ok_or_else(|| self.unsupported(id, name))
            }
            _ => Err(self.unsupported(id, self.p.nodes.kind(id).name())),
        }
    }
}

fn operation(
    name: &str,
    args: &[String],
    needs_wrap: &std::cell::Cell<bool>,
    prefix: &str,
) -> Option<String> {
    let (ty, op) = name.split_once('.')?;
    let width = match ty {
        "Int32" => Some(32),
        "Int64" => Some(64),
        _ => None,
    };
    let value = match (op, args) {
        ("not", [a]) => return Some(format!("(not {a})")),
        ("neg", [a]) => format!("(-{a})"),
        ("bitNot", [a]) => format!("{prefix}Bitwise.bnot({a})"),
        ("bitAnd", [a, b]) => format!("{prefix}Bitwise.band({a}, {b})"),
        ("bitOr", [a, b]) => format!("{prefix}Bitwise.bor({a}, {b})"),
        ("bitXor", [a, b]) => format!("{prefix}Bitwise.bxor({a}, {b})"),
        ("shl" | "shr" | "ushr", [a, b]) => {
            let bits = width?;
            let count = format!("{prefix}Bitwise.band({b}, {})", bits - 1);
            match op {
                "shl" => format!("{prefix}Bitwise.bsl({a}, {count})"),
                "shr" => format!("{prefix}Bitwise.bsr({a}, {count})"),
                _ => format!(
                    "{prefix}Bitwise.bsr({prefix}Bitwise.band({a}, {}), {count})",
                    (1_u128 << bits) - 1
                ),
            }
        }
        ("div" | "divSafe" | "mod" | "modSafe", [a, b]) if width.is_some() => {
            let f = if op.starts_with("div") { "div" } else { "rem" };
            // Only a complete signed decimal operand can pass this test,
            // including folded negative literals. MIN / -1 alone overflows.
            match b.parse::<i64>() {
                Ok(0) | Err(_) => format!(
                    "(try do {f}({a}, {b}) rescue ArithmeticError -> throw(:temper_bubble) end)"
                ),
                Ok(-1) if f == "div" => format!("div({a}, {b})"),
                Ok(_) => return Some(format!("{f}({a}, {b})")),
            }
        }
        (op, [a, b]) => {
            let symbol = match op {
                "add" => "+",
                "sub" => "-",
                "mul" => "*",
                "cat" => "<>",
                "eq" => "===",
                "lt" => "<",
                "le" => "<=",
                "gt" => ">",
                "ge" => ">=",
                _ => return None,
            };
            format!("({a} {symbol} {b})")
        }
        _ => return None,
    };
    match (width, op) {
        (Some(bits), "add" | "sub" | "mul" | "neg" | "div" | "divSafe" | "shl" | "ushr") => {
            needs_wrap.set(true);
            Some(format!("temper_wrap({value}, {bits})"))
        }
        _ => Some(value),
    }
}
