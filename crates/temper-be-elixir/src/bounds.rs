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
}
