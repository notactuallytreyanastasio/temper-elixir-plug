//! Lower structural std/regex objects without exposing interpolated strings
//! or capture names as executable pattern syntax.
use super::{Code, Generator, Node, NodeId};
use temper_tmpl::analysis::walk;

impl Generator<'_> {
    // Only replay closed trees of immutable pattern constructors. Do not
    // move arbitrary calls or interpolations out of module initialization.
    pub(super) fn regex_literal(&self, id: NodeId) -> bool {
        let mut ok = true;
        if !self.core_type(self.p.nodes.ty(id), "std/regex.type Regex") {
            return false;
        }
        walk(self.p, id, &mut |n| {
            ok &= match self.p.nodes.get(n) {
                Node::New { ctor, .. } => self.qname(ctor).starts_with("std/regex.type "),
                Node::CallMethod { method, .. } => {
                    self.qname(method) == "std/regex.type RegexNode.compiled()"
                }
                Node::GetModuleLet { target } => self.qname(target).starts_with("std/regex."),
                Node::ListLit { .. }
                | Node::Upcast { .. }
                | Node::AsNullable { .. }
                | Node::Omitted {} => true,
                _ => self.scalar_literal(n),
            }
        });
        ok
    }

    pub(super) fn regex_special(&self, name: &str) -> Option<&'static str> {
        Some(match name {
            "std/regex.Begin" => ":begin",
            "std/regex.End" => ":end",
            "std/regex.WordBoundary" => ":boundary",
            "std/regex.Dot" => ":dot",
            "std/regex.Space" => ":space",
            "std/regex.Word" => ":word",
            "std/regex.Digit" => ":digit",
            _ => return None,
        })
    }

    fn compile_regex(&self, data: &str) -> String {
        self.helpers
            .borrow_mut()
            .insert(include_str!("regex_compile.ex").trim_end());
        format!("temper_re_compile({data})")
    }

    pub(super) fn regex_node(
        &self,
        id: NodeId,
        q: &str,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Code {
        let args = args
            .iter()
            .map(|&a| self.eval(a, lines))
            .collect::<Result<Vec<_>, _>>()?;
        let (kind, fields): (&str, &[&str]) = match q {
            "std/regex.type Regex.constructor()" if args.len() == 1 => {
                return Ok(self.compile_regex(&args[0]));
            }
            "std/regex.type Capture.constructor()" => ("capture", &["name", "item"]),
            "std/regex.type CodePoints.constructor()" => ("points", &["value"]),
            "std/regex.type CodeRange.constructor()" => ("range", &["min", "max"]),
            "std/regex.type CodeSet.constructor()" => ("set", &["items", "negated"]),
            "std/regex.type Or.constructor()" => ("or", &["items"]),
            "std/regex.type Sequence.constructor()" => ("sequence", &["items"]),
            "std/regex.type Repeat.constructor()" => {
                ("repeat", &["item", "min", "max", "reluctant"])
            }
            "std/regex.entire()" if args.len() == 1 => {
                return Ok(format!(
                    "%{{kind: :sequence, items: [:begin, {}, :end]}}",
                    args[0]
                ));
            }
            "std/regex.oneOrMore()" | "std/regex.optional()" if !args.is_empty() => {
                let (min, max) = if q.ends_with("optional()") {
                    (0, "1")
                } else {
                    (1, "nil")
                };
                let lazy = args.get(1).map(String::as_str).unwrap_or("false");
                return Ok(format!(
                    "%{{kind: :repeat, item: {}, min: {min}, max: {max}, reluctant: {lazy}}}",
                    args[0]
                ));
            }
            _ => return Err(self.unsupported(id, q)),
        };
        let mut entries = vec![format!("kind: :{kind}")];
        for (i, &key) in fields.iter().enumerate() {
            let value = match args.get(i) {
                Some(s) => s.as_str(),
                None if matches!(key, "negated" | "reluctant") => "false",
                _ => return Err(self.unsupported(id, q)),
            };
            entries.push(format!("{key}: {value}"));
        }
        Ok(format!("%{{{}}}", entries.join(", ")))
    }

    pub(super) fn regex_call(
        &self,
        id: NodeId,
        q: &str,
        receiver: NodeId,
        args: &[NodeId],
        lines: &mut Vec<String>,
    ) -> Code {
        let node = self.eval(receiver, lines)?;
        let regex = if q.starts_with("std/regex.type RegexNode.") {
            self.compile_regex(&node)
        } else {
            node
        };
        let method = q.rsplit('.').next().unwrap();
        if method == "compiled()" {
            return Ok(regex);
        }
        let [input, rest @ ..] = args else {
            return Err(self.unsupported(id, q));
        };
        let text = self.eval(*input, lines)?;
        match (method, rest) {
            ("found()", []) => Ok(format!(
                "(:re.run({text}, ({regex}).pattern, [{{:capture, :none}}]) == :match)"
            )),
            ("find()", [] | [_]) => {
                self.helpers.borrow_mut().extend([
                    include_str!("regex_match.ex").trim_end(),
                    include_str!("ordered_map.ex").trim_end(),
                ]);
                let offset = match rest.first() {
                    Some(&n) => self.eval(n, lines)?,
                    None => "0".into(),
                };
                Ok(format!(
                    "(temper_re_match({regex}, {text}, {offset}) || throw(:temper_bubble))"
                ))
            }
            ("split()", []) | ("replace()", [_]) => {
                self.helpers.borrow_mut().extend([
                    include_str!("regex_match.ex").trim_end(),
                    include_str!("regex_scan.ex").trim_end(),
                    include_str!("ordered_map.ex").trim_end(),
                ]);
                let callback = match rest.first() {
                    Some(&n) => self.eval(n, lines)?,
                    None => "nil".into(),
                };
                Ok(format!(
                    "temper_re_scan({regex}, {text}, {callback}, 0, 0, [])"
                ))
            }
            _ => Err(self.unsupported(id, q)),
        }
    }
}
