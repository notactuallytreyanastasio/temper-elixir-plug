//! Facts from signed comparisons and their individual arms. Never derive
//! facts from rendered Elixir names, which can be rebound or shared by CSE.
use super::{DeclId, Generator, Kids, Node, NodeId};

#[derive(Clone, Copy)]
pub(crate) struct Bound {
    local: DeclId,
    width: &'static str,
    lower: bool,
    limit: i128,
}

impl Generator<'_> {
    fn operands(&self, args: Kids) -> Option<(DeclId, i128, bool)> {
        use Node::*;
        let nodes = &self.p.nodes;
        let [a, b] = nodes.list(args) else {
            return None;
        };
        let literal = |id| match nodes.get(id) {
            Int32Lit { value } => Some(i128::from(value)),
            Int64Lit { value } => Some(i128::from(value)),
            _ => None,
        };
        match (nodes.get(*a), nodes.get(*b)) {
            (Local { local }, _) => Some((local, literal(*b)?, false)),
            (_, Local { local }) => Some((local, literal(*a)?, true)),
            _ => None,
        }
    }

    fn comparison_bound(&self, cond: NodeId, truth: bool) -> Option<Bound> {
        let Node::Op { op, args, .. } = self.p.nodes.get(cond) else {
            return None;
        };
        let (width, cmp) = op.info()?.name.split_once('.')?;
        let (local, constant, reversed) = self.operands(args)?;
        if !matches!(width, "Int32" | "Int64") || self.assigned.contains(&local) {
            return None;
        }
        let (greater, strict) = match cmp {
            "gt" => (true, true),
            "ge" => (true, false),
            "lt" => (false, true),
            "le" => (false, false),
            _ => return None,
        };
        let lower = greater ^ reversed ^ !truth;
        let limit = match (lower, strict == truth) {
            (true, true) => constant + 1,
            (false, true) => constant - 1,
            _ => constant,
        };
        Some(Bound {
            local,
            width,
            lower,
            limit,
        })
    }

    // For a unary overflow predicate the false arm gives the largest
    // accepted byte count. Preserve the operand order and inclusivity
    // proven by comparison_bound, including a literal on the left.
    pub(crate) fn byte_limit(&self, params: Kids, body: NodeId) -> Option<i64> {
        let nodes = &self.p.nodes;
        let ([param], [stmt]) = (nodes.list(params), nodes.kids(body)) else {
            return None;
        };
        let Node::Param { decl } = nodes.get(*param) else {
            return None;
        };
        let Node::Return { value: Some(cond) } = nodes.get(*stmt) else {
            return None;
        };
        let bound = self.comparison_bound(cond, false)?;
        if bound.local != decl || bound.width != "Int64" || bound.lower || bound.limit < 0 {
            return None;
        }
        i64::try_from(bound.limit).ok()
    }

    pub(super) fn in_arm(&self, cond: NodeId, truth: bool) -> Self {
        // A nested comparison can replace an outer fact. Leaving the arm
        // restores the parent generator, including its original fact.
        Self {
            bound: self.comparison_bound(cond, truth).or(self.bound),
            ..*self
        }
    }

    pub(super) fn bounded_offset(&self, name: &str, args: Kids) -> Option<&'static str> {
        if !self.binary_sizes.is_empty()
            && matches!(name, "Int64.add" | "Int64.sub")
            && self.size_interval(name, args, 8).is_some()
        {
            return Some(if name == "Int64.add" { "+" } else { "-" });
        }
        let bound = self.bound?;
        let (width, op) = name.split_once('.')?;
        if width != bound.width || !matches!(op, "add" | "sub") {
            return None;
        }
        let (local, constant, reversed) = self.operands(args)?;
        if local != bound.local || (op == "sub" && reversed) {
            return None;
        }
        // Use wider arithmetic even for the proof itself. The opposite
        // endpoint is safe because the offset moves away from it.
        let offset = if op == "add" { constant } else { -constant };
        let sign_bit = if width == "Int32" {
            1_i128 << 31
        } else {
            1_i128 << 63
        };
        let safe = if bound.lower {
            offset <= 0 && bound.limit + offset >= -sign_bit
        } else {
            offset >= 0 && bound.limit + offset < sign_bit
        };
        safe.then_some(if op == "add" { "+" } else { "-" })
    }

    // A BEAM binary has a bit length representable by an unsigned word.
    // Check each intermediate in a wider domain, bounding proof depth
    // independently of the input tree.
    fn size_interval(&self, name: &str, args: Kids, depth: u8) -> Option<(i128, i128)> {
        let depth = depth.checked_sub(1)?;
        let nodes = &self.p.nodes;
        let [a, b] = nodes.list(args) else {
            return None;
        };
        let interval = |id| match nodes.get(id) {
            Node::Local { local } if self.binary_sizes.contains(&local) => {
                Some((0, i128::from(u64::MAX / 8)))
            }
            Node::Int64Lit { value } => Some((i128::from(value), i128::from(value))),
            Node::Op { op, args, .. } => self.size_interval(op.info()?.name, args, depth),
            _ => None,
        };
        let (lo, hi) = interval(*a)?;
        let (min, max) = interval(*b)?;
        let (lo, hi) = match name {
            "Int64.add" => (lo + min, hi + max),
            "Int64.sub" => (lo - max, hi - min),
            _ => return None,
        };
        (i64::try_from(lo).is_ok() && i64::try_from(hi).is_ok()).then_some((lo, hi))
    }
}

// Emit a private copy only when all dependencies are supplied by the
// binding. The public function keeps its original signed arithmetic.
impl Generator<'_> {
    pub(crate) fn inline_size_policy(
        &self,
        decl: DeclId,
        params: Kids,
        body: NodeId,
        sizes: &[usize],
        name: &str,
    ) -> Option<String> {
        use super::{RefCell, walk};
        use Node::*;
        let n = &self.p.nodes;
        let binary_sizes = sizes
            .iter()
            .map(|&index| match n.get(*n.list(params).get(index)?) {
                Param { decl } if self.p.decls.get(decl).ty == temper_tmpl::TypeId::INT64 => {
                    Some(decl)
                }
                _ => None,
            })
            .collect::<Option<Vec<_>>>()?;
        let mut closed = true;
        walk(self.p, body, &mut |id| {
            closed &= match n.get(id) {
                Block { .. }
                | BlockValue { .. }
                | If { .. }
                | IfValue { .. }
                | Let { init: Some(_), .. }
                | Local { .. }
                | Return { .. }
                | IsNull { .. }
                | NonNull { .. }
                | AsNullable { .. }
                | Upcast { .. }
                | BoolLit { .. }
                | Int64Lit { .. }
                | Null {}
                | CallValue {
                    may_bubble: false, ..
                } => true,
                Op { op, .. } => op.info().is_some_and(|info| {
                    matches!(
                        info.name,
                        "Boolean.not"
                            | "Int64.add"
                            | "Int64.sub"
                            | "Int64.lt"
                            | "Int64.gt"
                            | "Int64.le"
                            | "Int64.ge"
                            | "Int64.eq"
                    )
                }),
                _ => false,
            };
        });
        if !closed {
            return None;
        }
        let scope = Generator {
            cse: &Default::default(),
            helpers: &Default::default(),
            needs_wrap: &Default::default(),
            binary_sizes: &binary_sizes,
            ..*self
        };
        let locals = RefCell::default();
        let function = scope.function(decl, body, &locals);
        let args = function.parameters(params, false).ok()?;
        let code = function
            .definition(&format!("defp {name}"), params, &args, body)
            .ok()?;
        if function.needs_wrap.get() || !function.helpers.borrow().is_empty() {
            return None;
        }
        Some(format!(
            "@compile {{:inline, {name}: {}}}\n{code}",
            args.len()
        ))
    }
}
