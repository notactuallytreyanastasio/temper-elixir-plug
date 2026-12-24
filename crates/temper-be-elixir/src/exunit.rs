//! Native ExUnit cases. A test gets a private object heap. Its Test value
//! keys a list of soft failures there, shared with helpers through the
//! ordinary state-passing convention.
use super::{Code, Generator, indent, string};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use temper_tmpl::{
    DeclId, Module, Node, NodeId,
    analysis::{TestParts, walk},
};

#[path = "native_tests.rs"]
mod native_tests;

enum Part<'a> {
    Text(&'a str),
    Local(DeclId),
}

impl Generator<'_> {
    fn test_name(&self, preferred: &str) -> String {
        let mut name = preferred.to_owned();
        while self.names.has_name(&name)
            || self
                .imports
                .contains_module(&format!("{}.{}", self.root, name))
        {
            name.push_str("Test");
        }
        name
    }

    pub fn tests(&self, module: &Module, parts: &TestParts) -> Code {
        let root = format!("{}.{}", self.root, self.test_name("TemperTests"));
        let suite = Generator {
            root: &root,
            testing: Some((self.root, parts)),
            modules: &RefCell::default(),
            helpers: &Default::default(),
            loop_defs: &Default::default(),
            needs_wrap: &Cell::new(false),
            ..*self
        };
        let checks = self.test_name("Checks");
        let mut defs = vec![format!("use {}ExUnit.Case", self.module_prefix("ExUnit"))];
        let mut needs_checks = false;
        defs.extend(suite.declarations(&module.test_items)?);
        let mut initial = Vec::new();
        let mut snapshots = HashSet::new();
        let mut slots = HashSet::new();
        if let Some(init) = module.test_init {
            for &stmt in self.p.nodes.kids(init) {
                if let Node::InitLet { target, value } = self.p.nodes.get(stmt)
                    && self.effects.slots.contains(&target)
                {
                    slots.insert(target);
                    let value = if let Node::GetModuleLet { target: owner } =
                        self.p.nodes.get(value)
                        && let Some([key]) = self.imports.state_keys.get(&owner).map(Vec::as_slice)
                    {
                        // A test-only import observes the completed library once.
                        snapshots.insert(owner);
                        format!("Elixir.Map.fetch!(@temper_initial, {key})")
                    } else {
                        suite.lazy(value)?
                    };
                    initial.push(format!("{}: {value}", self.names.get(target)));
                }
            }
        }
        let mut library_keys = Vec::new();
        let used = |target| {
            module.tests.iter().any(|&test| {
            matches!(self.p.nodes.get(test), Node::Test { decl, .. }
                if self.effects.access(decl).is_some_and(|a| a.reads.contains(&target) || a.writes.contains(&target)))
        })
        };
        for &stmt in self.p.nodes.kids(module.init) {
            if let Node::InitLet { target, .. } = self.p.nodes.get(stmt)
                && self.effects.slots.contains(&target)
                && used(target)
            {
                slots.insert(target);
                library_keys.push(
                    self.dependency_slot(target)
                        .unwrap_or_else(|| format!(":{}", self.names.get(target))),
                );
            }
        }
        for (&target, key) in &self.imports.state_keys {
            if used(target) || snapshots.contains(&target) {
                slots.insert(target);
                library_keys.extend(key.iter().cloned());
            }
        }
        let mut shared = Vec::new();
        let mut names = HashSet::new();
        for &id in &module.tests {
            let Node::Test {
                decl,
                name,
                params,
                body,
            } = self.p.nodes.get(id)
            else {
                return Err(self.unsupported(id, "test declaration"));
            };
            let [param] = self.p.nodes.list(params) else {
                return Err(self.unsupported(id, "test without one Test parameter"));
            };
            let Node::Param { decl: param } = self.p.nodes.get(*param) else {
                return Err(self.unsupported(id, "test parameter"));
            };
            let label = self.p.strings.get(name);
            let mut title = label.to_string();
            let mut count = 1;
            while !names.insert(title.clone()) {
                count += 1;
                title = format!("{label} ({count})");
            }
            let locals = RefCell::default();
            let function = suite.function(decl, id, &locals);
            let ordered = self.effects.access(decl).is_some_and(|access| {
                !access.reads.is_disjoint(&slots) || !access.writes.is_disjoint(&slots)
            });
            let (tags, run) = if !ordered && let Some(plan) = function.native_test(body, param) {
                plan.render(&function)?
            } else {
                needs_checks = true;
                let mut used = false;
                walk(self.p, body, &mut |id| {
                    used |= matches!(self.p.nodes.get(id),Node::Local{local} if local == param);
                });
                let test = if used { self.names.get(param) } else { "_" };
                let heap = function.heap;
                let code = function.tail_block(body, &mut false)?;
                if ordered {
                    let index = shared.len();
                    shared.push(format!("fn {test}, {heap} ->\n{code}\nend"));
                    (
                        format!("@tag temper_slot: {index}\n"),
                        format!("  {checks}.check(elem(results, {index}))"),
                    )
                } else {
                    let callback = format!("fn {test}, {heap} ->\n{}\n  end", indent(&code));
                    (String::new(), format!("  {checks}.run({callback})"))
                }
            };
            let original = if title == label {
                String::new()
            } else {
                format!("@tag temper_name: {}\n", string(label))
            };
            let context = if ordered {
                ", %{temper_results: results}"
            } else {
                ""
            };
            defs.push(format!(
                "{original}{tags}test {}{context} do\n{run}\nend",
                string(&title)
            ));
        }
        let mut binding = "";
        if !shared.is_empty() {
            // ExUnit randomizes cases. Evaluate the dependent bodies in source
            // order once per suite and expose their individual results to ExUnit.
            let bodies = indent(&indent(&shared.join(",\n")));
            let mut fields = format!("%{{{}}}", initial.join(", "));
            if !library_keys.is_empty() {
                binding = "temper_initial = ";
                library_keys.sort();
                library_keys.dedup();
                let keys = library_keys.join(", ");
                defs.push(format!(
                    "@temper_initial Elixir.Map.take(temper_initial, [{keys}])"
                ));
                fields = if initial.is_empty() {
                    "@temper_initial".into()
                } else {
                    format!("Elixir.Map.merge(@temper_initial, {fields})")
                };
            }
            // Test-only nested modules must be defined before setup references them.
            defs.push(
                include_str!("exunit_shared.ex")
                    .trim_end()
                    .replace("CHECKS", &checks)
                    .replace("BODIES", &bodies)
                    .replacen("INITIAL", &fields, 1),
            );
        }
        if needs_checks {
            defs.insert(
                1,
                include_str!("exunit.ex")
                    .trim_end()
                    .replacen("Checks", &checks, 1),
            );
        }
        Ok(format!(
            "unless Code.ensure_loaded?({0}), do: Code.require_file(\"../lib/main.ex\", __DIR__)\nExUnit.start()\n{binding}{0}.temper_main()\n\n{1}",
            self.root,
            suite.finish_scope(defs)?
        ))
    }

    // Equality assertions expand to a fixed diagnostic assembled from
    // strings and the already evaluated operands. Restrict interpolation
    // to primitive locals whose conversion is exactly Elixir's to_string.
    fn parts(&self, body: NodeId) -> Option<Vec<Part<'_>>> {
        let nodes = &self.p.nodes;
        let [ret] = nodes.kids(body) else { return None };
        let Node::Return { value: Some(value) } = nodes.get(*ret) else {
            return None;
        };
        let mut parts = vec![value];
        let mut result = vec![];
        while let Some(id) = parts.pop() {
            let local = match nodes.get(id) {
                Node::Op { op, args, .. } if op.info()?.name == "String.cat" => {
                    parts.extend(nodes.list(args).iter().rev().copied());
                    continue;
                }
                Node::StringLit { value } => {
                    result.push(Part::Text(self.p.strings.get(value)));
                    continue;
                }
                Node::Local { local } if nodes.ty(id) == temper_tmpl::TypeId::STRING => local,
                Node::CallMethod {
                    method,
                    receiver,
                    args,
                    ..
                } if matches!(
                    self.qname(method).as_str(),
                    "core.type Int32.toString()"
                        | "core.type Int64.toString()"
                        | "core.type Boolean.toString()"
                        | "core.type String.toString()"
                ) && nodes
                    .list(args)
                    .iter()
                    .all(|&a| matches!(nodes.get(a), Node::Omitted {})) =>
                {
                    let Node::Local { local } = nodes.get(receiver) else {
                        return None;
                    };
                    local
                }
                _ => return None,
            };
            result.push(Part::Local(local));
        }
        Some(result)
    }

    fn diagnostic(&self, body: NodeId) -> Option<String> {
        let mut text = String::new();
        for part in self.parts(body)? {
            match part {
                Part::Text(value) => {
                    let quoted = string(value);
                    text.push_str(&quoted[1..quoted.len() - 1]);
                }
                Part::Local(local) => text.push_str(&format!("#{{{}}}", self.names.get(local))),
            }
        }
        text.starts_with("expected ")
            .then(|| format!("  {{\"{text}\", {}}}", self.heap))
    }

    pub(super) fn test_call(
        &self,
        id: NodeId,
        receiver: NodeId,
        op: &str,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Code {
        let test = self.eval(receiver, lines)?;
        let heap = self.heap;
        let checks = self.test_name("Checks");
        match (op, args) {
            ("assert" | "assertHard", [success, message]) => {
                let condition = self.eval(*success, lines)?;
                let Node::FunctionLiteral { body, .. } = self.p.nodes.get(*message) else {
                    return Err(self.unsupported(*message, "assertion message callback"));
                };
                // The diagnostic closes over the assertion operands. Evaluate
                // it lazily, preserving any writes on the failing path.
                let message = match self.diagnostic(body) {
                    Some(text) => text,
                    None => self.body(body)?,
                };
                let check = if op == "assert" {
                    "assert_soft"
                } else {
                    "assert_hard"
                };
                Ok(format!(
                    "{checks}.{check}({heap}, {test}, {condition}, fn {heap} ->\n{message}\nend)"
                ))
            }
            ("passing", []) => Ok(self.result(&format!("{checks}.messages({heap}, {test}) == []"))),
            ("messages", []) => Ok(self.result(&format!("{checks}.messages({heap}, {test})"))),
            ("softFailToHard", []) => Ok(format!("{checks}.harden({heap}, {test})")),
            _ => Err(self.unsupported(id, format!("Test.{op}"))),
        }
    }
}
