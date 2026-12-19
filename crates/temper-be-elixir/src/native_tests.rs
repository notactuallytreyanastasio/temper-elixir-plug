//! Native ExUnit assertions for a straight-line setup and a final group of
//! checks. Tuple equality evaluates all the actuals, even after a mismatch.
//! The CLI uses the tags to report just the failing elements in source order.
use super::{Generator, Part, indent, string};
use crate::state::{called, test_op};
use temper_tmpl::{DeclId, Flags, Node, NodeId, analysis::walk};

struct Check<'a> {
    actual: NodeId,
    expected: Option<NodeId>,
    label: &'a str,
}

pub(super) struct Plan<'a> {
    setup: &'a [NodeId],
    checks: Vec<Check<'a>>,
    heap_uses: Vec<NodeId>,
}

impl Generator<'_> {
    pub(super) fn native_test(&self, body: NodeId, test: DeclId) -> Option<Plan<'_>> {
        let nodes = &self.p.nodes;
        let stmts = nodes.kids(body);
        let mut heap_uses = vec![];
        let mut safe = true;
        let mut inspect = |root| {
            walk(self.p, root, &mut |id| {
                let node = nodes.get(id);
                if matches!(node, Node::Local { local } if local == test)
                    || matches!(
                        node,
                        Node::Return { .. } | Node::Bubble { .. } | Node::FunctionLiteral { .. }
                    )
                    || nodes.flags(id).contains(Flags::MAY_BUBBLE)
                {
                    safe = false;
                }
                if let Some(d) = called(node) {
                    safe &= test_op(self.p, d).is_none();
                    if self.effects.needs(d) {
                        heap_uses.push(id);
                    }
                }
            })
        };
        let mut checks = vec![];
        for (i, &stmt) in stmts.iter().enumerate() {
            if let Some(check) = self.native_check(stmt, test, i + 1 == stmts.len()) {
                inspect(check.actual);
                if let Some(rhs) = check.expected {
                    inspect(rhs);
                }
                checks.push(check);
            } else if checks.is_empty() {
                inspect(stmt);
            } else {
                // A later statement may observe whether the soft assertion failed.
                return None;
            }
        }
        let setup = &stmts[..stmts.len() - checks.len()];
        // A literal false in a tuple compared to true triggers Elixir's
        // disjoint-type warning, losing the failure report in strict mode.
        if checks.len() > 1
            && checks.iter().any(|check| {
                check.expected.is_none()
                    && matches!(nodes.get(check.actual), Node::BoolLit { value: false })
            })
        {
            return None;
        }
        safe.then_some(Plan {
            setup,
            checks,
            heap_uses,
        })
    }

    fn native_check(&self, stmt: NodeId, test: DeclId, last: bool) -> Option<Check<'_>> {
        use Node::*;
        let nodes = &self.p.nodes;
        let (bindings, call) = match nodes.get(stmt) {
            Block { stmts } => nodes
                .list(stmts)
                .split_last()
                .map(|(&last, before)| (before, last))?,
            _ => (&[][..], stmt),
        };
        let ExprStatement { expr } = nodes.get(call) else {
            return None;
        };
        let CallMethod {
            receiver,
            method,
            args,
            ..
        } = nodes.get(expr)
        else {
            return None;
        };
        if !matches!(nodes.get(receiver),Local{local} if local == test) {
            return None;
        }
        match test_op(self.p, method)? {
            "assert" => (),
            "assertHard" if last => (),
            _ => return None,
        }
        let [condition, message] = nodes.list(args) else {
            return None;
        };
        let FunctionLiteral { body, .. } = nodes.get(*message) else {
            return None;
        };
        let parts = self.parts(body)?;
        if let ([], [Part::Text(label)]) = (bindings, parts.as_slice()) {
            return Some(Check {
                actual: *condition,
                expected: None,
                label,
            });
        }

        // Undo only the frontend's primitive equality expansion. User-defined
        // comparisons, custom callbacks and conversions retain their bodies.
        let [lhs, rhs] = bindings else { return None };
        let Let {
            local: a,
            init: Some(actual),
        } = nodes.get(*lhs)
        else {
            return None;
        };
        let Let {
            local: b,
            init: Some(expected),
        } = nodes.get(*rhs)
        else {
            return None;
        };
        let Op { op, args, .. } = nodes.get(*condition) else {
            return None;
        };
        let [left, right] = nodes.list(args) else {
            return None;
        };
        if !matches!(op.info()?.name, "Int32.eq" | "Int64.eq" | "Boolean.eq" | "String.eq")
            || !matches!(nodes.get(*left),Local{local} if local == a)
            || !matches!(nodes.get(*right),Local{local} if local == b)
            // All expected values in a tuple are evaluated after the actuals.
            || (!last && !self.scalar_literal(expected) && !matches!(nodes.get(expected),Local{..}))
        {
            return None;
        }
        let [
            Part::Text(prefix),
            Part::Local(want),
            Part::Text(") not ("),
            Part::Local(got),
            Part::Text(")"),
        ] = parts.as_slice()
        else {
            return None;
        };
        if (*want, *got) != (b, a) {
            return None;
        }
        let label = prefix.strip_prefix("expected ")?.strip_suffix(" == (")?;
        Some(Check {
            actual,
            expected: Some(expected),
            label,
        })
    }
}

impl Plan<'_> {
    pub(super) fn render(self, function: &Generator<'_>) -> Result<(String, String), String> {
        // A single stateful setup binding cannot communicate its heap
        // to another call. Supply an empty map and discard the final map.
        let isolated = match &self.heap_uses[..] {
            [call] => self.setup.iter().copied().find(|&stmt| {
                matches!(
                    function.p.nodes.get(stmt), Node::Let {init: Some(rhs), ..} if rhs == *call
                )
            }),
            _ => None,
        };
        let f = Generator {
            threaded: !self.heap_uses.is_empty() && isolated.is_none(),
            ..*function
        };
        let mut lines = vec![];
        if f.threaded {
            lines.push(format!("{} = %{{}}", f.heap));
        }
        for &stmt in self.setup {
            if Some(stmt) == isolated
                && let Node::Let {
                    local,
                    init: Some(rhs),
                } = f.p.nodes.get(stmt)
            {
                let one = Generator { heap: "%{}", ..f };
                let call = one.render(rhs, &mut lines)?;
                let name = f.names.get(local);
                lines.push(format!("{{{name}, _}} = {call}"));
                continue;
            }
            let code = f.stmt(stmt, None)?;
            if !code.is_empty() {
                lines.push(code);
            }
        }
        let mut tags = vec![];
        let mut actuals = vec![];
        let mut expected = vec![];
        let single_truth = self.checks.len() == 1 && self.checks[0].expected.is_none();
        for check in self.checks {
            actuals.push(f.eval(check.actual, &mut lines)?);
            let label = string(check.label);
            if let Some(rhs) = check.expected {
                expected.push(f.eval(rhs, &mut lines)?);
                tags.push(label);
            } else if single_truth {
                expected.push(label);
            } else {
                expected.push("true".into());
                tags.push(format!("{{:truth, {label}}}"));
            }
        }
        if f.threaded {
            lines.push(format!("_ = {}", f.heap));
        }
        let values = |xs: Vec<String>| {
            if xs.len() == 1 {
                xs.join("")
            } else {
                format!("{{{}}}", xs.join(", "))
            }
        };
        let metadata = if actuals.is_empty() {
            lines.push(":ok".into());
            String::new()
        } else if single_truth {
            lines.push(format!("assert {}, {}", actuals[0], expected[0]));
            String::new()
        } else {
            lines.push(format!(
                "assert {} === {}",
                values(actuals),
                values(expected)
            ));
            format!("@tag temper_checks: [{}]\n", tags.join(", "))
        };
        Ok((metadata, indent(&lines.join("\n"))))
    }
}
