//! Propagate local copies after scalar replacement, before value numbering.
//! Substitution moves names only. After resolving aliases, fold private
//! string builders whose appends read only literals and local values.
use std::collections::HashSet;
use temper_tmpl::{Builder, DeclId, Node, NodeId, Program, QNames, analysis::walk, ops::Op};

pub fn lower(p: Program, names: &QNames) -> Program {
    let mut blocks = vec![];
    let mut branches = vec![];
    let mut assignments = vec![];
    let mut candidates = HashSet::new();
    let mut captured = HashSet::new();
    let mut referenced = HashSet::new();
    for root in p.modules.iter().flat_map(|m| m.roots()) {
        walk(&p, root, &mut |id| match p.nodes.get(id) {
            Node::Block { .. } => blocks.push(id),
            Node::Local { local } | Node::Assign { local, .. } => {
                referenced.insert(local);
            }
            // The frontend can retain an assignment expression after
            // eliminating an unreachable orelse. Drop only its discarded
            // Void wrapper, preserving the statement's original position.
            Node::ExprStatement { expr } => {
                if let Node::BlockValue { stmts, value } = p.nodes.get(expr)
                    && matches!(p.nodes.get(value), Node::VoidLit {})
                    && let [stmt] = p.nodes.list(stmts)
                    && matches!(p.nodes.get(*stmt), Node::Assign { .. })
                {
                    assignments.push((id, *stmt));
                }
            }
            Node::If { .. } => branches.push(id),
            Node::Let {
                local,
                init: Some(value),
            } => {
                if let Node::Local { local: source } = p.nodes.get(value) {
                    candidates.extend([local, source]);
                }
            }
            Node::FunctionLiteral { decl, .. } => {
                captured.extend(p.decls.captures(decl).iter().copied());
            }
            _ => {}
        });
    }
    let mut b = Builder::from_program(p);
    let mut changed = !assignments.is_empty();
    for (id, assignment) in assignments {
        b.replace_with(id, assignment);
    }
    // Work inside out so a nested selection can itself become one arm.
    for branch in branches.into_iter().rev() {
        changed |= selection(&mut b, branch, &candidates, &captured);
    }
    for block in blocks {
        let stmts = b.program().nodes.kids(block).to_vec();
        let mut keep = Vec::new();
        for (i, &stmt) in stmts.iter().enumerate() {
            // Resolving calls through an alias can leave its capture unused.
            // A named reference alone never runs the function or its defaults.
            if let Node::Let {
                local,
                init: Some(value),
            } = b.program().nodes.get(stmt)
                && matches!(b.program().nodes.get(value), Node::FunctionRef { .. })
                && !referenced.contains(&local)
                && !captured.contains(&local)
            {
                continue;
            }
            // Scalar replacement leaves empty blocks in place of handle aliases.
            if matches!(b.program().nodes.get(stmt), Node::Block { .. })
                && b.program().nodes.kids(stmt).is_empty()
            {
                continue;
            }
            // An adjacent first write can initialize a declaration
            // directly if the RHS never observes its prior binding.
            if let Some(&previous) = keep.last()
                && let Node::Let { local, init: None } = b.program().nodes.get(previous)
                && let Node::Assign {
                    local: target,
                    value,
                } = b.program().nodes.get(stmt)
                && local == target
                && !captured.contains(&local)
            {
                let mut mentioned = false;
                walk(b.program(), value, &mut |id| {
                    mentioned |= matches!(b.program().nodes.get(id),
                        Node::Local {local: d} | Node::Assign {local: d, ..} if d == local);
                });
                if !mentioned {
                    let initialized = b.let_stmt(local, Some(value));
                    b.replace_with(previous, initialized);
                    continue;
                }
            }
            if !propagate(
                &mut b,
                keep.last().copied(),
                stmt,
                &stmts[i + 1..],
                &captured,
            ) {
                keep.push(stmt);
            }
        }
        // A selection immediately returned needs no name at the join.
        if let [.., binding, ret] = keep.as_slice()
            && let Node::Let {
                local,
                init: Some(value),
            } = b.program().nodes.get(*binding)
            && matches!(b.program().nodes.get(value), Node::IfValue { .. })
            && let Node::Return { value: Some(read) } = b.program().nodes.get(*ret)
            && matches!(b.program().nodes.get(read), Node::Local {local: d} if d == local)
            && !captured.contains(&local)
        {
            let result = b.return_stmt(Some(value));
            b.replace_with(*ret, result);
            keep.remove(keep.len() - 2);
        }
        if let Some((start, parts)) = private_string(b.program(), names, &keep) {
            let cat = Op::named("String.cat").unwrap();
            let value = parts
                .into_iter()
                .reduce(|left, right| b.op(cat, &[left, right]))
                .unwrap_or_else(|| b.string(""));
            keep.truncate(start);
            keep.push(b.return_stmt(Some(value)));
        }
        if keep.len() != stmts.len() {
            let replacement = b.block(&keep);
            b.replace_with(block, replacement);
            changed = true;
        }
    }
    if changed {
        b.renumber();
    }
    b.finish()
}

// Walk backwards from the sole snapshot to a fresh, block-local allocation.
// The entire suffix must consist of appends of strings already in scope.
// No handle can escape, and no mutation can intervene between operand reads.
// Bound the depth of the new left-associated expression for long input blocks.
fn private_string(p: &Program, names: &QNames, stmts: &[NodeId]) -> Option<(usize, Vec<NodeId>)> {
    use Node::*;
    let n = &p.nodes;
    let (&tail, prefix) = stmts.split_last()?;
    let Return {
        value: Some(result),
    } = n.get(tail)
    else {
        return None;
    };
    let CallMethod {
        receiver,
        method,
        args,
        may_bubble: false,
        ..
    } = n.get(result)
    else {
        return None;
    };
    let Local { local } = n.get(receiver) else {
        return None;
    };
    if !n.list(args).is_empty()
        || names.get(method)?.to_string() != "core.type StringBuilder.toString()"
    {
        return None;
    }
    let mut parts = vec![];
    for (index, &stmt) in prefix.iter().enumerate().rev() {
        match n.get(stmt) {
            Let {
                local: target,
                init: Some(init),
            } if target == local => {
                let New { ctor, args, .. } = n.get(init) else {
                    return None;
                };
                if !n.list(args).is_empty()
                    || names.get(ctor)?.to_string() != "core.type StringBuilder.constructor()"
                {
                    return None;
                }
                parts.reverse();
                return Some((index, parts));
            }
            ExprStatement { expr } if parts.len() < 128 => {
                let CallMethod {
                    receiver,
                    method,
                    args,
                    may_bubble: false,
                    ..
                } = n.get(expr)
                else {
                    return None;
                };
                let [arg] = n.list(args) else { return None };
                if !matches!(n.get(receiver), Local { local: d } if d == local)
                    || !matches!(n.get(*arg), StringLit { .. } | Local { .. })
                    || n.ty(*arg) != temper_tmpl::TypeId::STRING
                    || names.get(method)?.to_string() != "core.type StringBuilder.append()"
                {
                    return None;
                }
                parts.push(*arg);
            }
            _ => return None,
        }
    }
    None
}

// Turn a conditional update into one definition at the join. A missing
// assignment selects the incoming value. IfValue keeps both arms lazy,
// including calls that return an updated heap.
fn selection(
    b: &mut Builder,
    id: NodeId,
    candidates: &HashSet<DeclId>,
    captured: &HashSet<DeclId>,
) -> bool {
    use Node::*;
    let nodes = &b.program().nodes;
    let If { cond, then, els } = nodes.get(id) else {
        return false;
    };
    let mut target = None;
    let mut values = [None, None];
    for (slot, arm) in values.iter_mut().zip([Some(then), els]) {
        let Some(block) = arm else { continue };
        match nodes.kids(block) {
            [] => continue,
            [stmt] => {
                let Assign { local, value } = nodes.get(*stmt) else {
                    return false;
                };
                if target.is_some_and(|d| d != local)
                    || !candidates.contains(&local)
                    || captured.contains(&local)
                {
                    return false;
                }
                target = Some(local);
                *slot = Some(value);
            }
            _ => return false,
        }
    }
    let Some(local) = target else { return false };
    let ty = b.program().decls.get(local).ty;
    let [yes, no] = values.map(|v| v.unwrap_or_else(|| b.local(local)));
    let value = b.if_value(ty, cond, yes, no);
    let update = b.assign(local, value);
    b.replace_with(id, update);
    true
}

fn propagate(
    b: &mut Builder,
    previous: Option<NodeId>,
    stmt: NodeId,
    rest: &[NodeId],
    captured: &HashSet<DeclId>,
) -> bool {
    use Node::*;
    let p = b.program();
    let Let {
        local: dest,
        init: Some(rhs),
    } = p.nodes.get(stmt)
    else {
        return false;
    };
    let Local { local: source } = p.nodes.get(rhs) else {
        return false;
    };
    if captured.contains(&dest)
        || captured.contains(&source)
        || p.decls.get(dest).ty != p.decls.get(source).ty
    {
        return false;
    }

    if substitute(b, rest, dest, source) {
        return true;
    }

    // If the original changes first, give its initializer the snapshot's
    // name instead. Adjacency ensures the initializer stays in place.
    if let Some(prev) = previous
        && let Let {
            local,
            init: Some(value),
        } = b.program().nodes.get(prev)
        && local == source
        && substitute(b, rest, source, dest)
    {
        let init = b.let_stmt(dest, Some(value));
        b.replace_with(prev, init);
        return true;
    }
    false
}

fn substitute(b: &mut Builder, rest: &[NodeId], dest: DeclId, source: DeclId) -> bool {
    use Node::*;
    let p = b.program();
    let mut scan = Scan {
        p,
        dest,
        source,
        reads: vec![],
    };
    let mut flow = Flow::default();
    let mut first_write = None;
    for &id in rest {
        if let Assign { local, value } = p.nodes.get(id)
            && local == dest
        {
            // The RHS still sees the old binding.
            if !scan.visit(value, &mut flow) {
                return false;
            }
            first_write = Some((id, value));
            break;
        }
        if !scan.visit(id, &mut flow) {
            return false;
        }
    }
    let reads = scan.reads;
    if reads.is_empty() {
        return false;
    }
    let rhs = b.local(source);
    for read in reads {
        b.replace_with(read, rhs);
    }
    if let Some((id, value)) = first_write {
        let init = b.let_stmt(dest, Some(value));
        b.replace_with(id, init);
    }
    true
}

#[derive(Clone, Copy, Default)]
struct Flow {
    overwritten: bool,
    returned: bool,
}

struct Scan<'a> {
    p: &'a Program,
    dest: DeclId,
    source: DeclId,
    reads: Vec<NodeId>,
}

impl Scan<'_> {
    fn visit(&mut self, id: NodeId, flow: &mut Flow) -> bool {
        use Node::*;
        let nodes = &self.p.nodes;
        match nodes.get(id) {
            Block { .. } => nodes.kids(id).iter().all(|&child| self.visit(child, flow)),
            If { cond, then, els } => {
                if !self.visit(cond, flow) {
                    return false;
                }
                let mut yes = *flow;
                if !self.visit(then, &mut yes) || els.is_some_and(|no| !self.visit(no, flow)) {
                    return false;
                }
                // A returning arm cannot invalidate a copy at the join.
                if flow.returned {
                    *flow = yes;
                } else if !yes.returned {
                    flow.overwritten |= yes.overwritten;
                }
                true
            }
            Assign { local, value } => {
                if local == self.dest || !self.visit(value, flow) {
                    return false;
                }
                flow.overwritten |= local == self.source;
                true
            }
            _ => {
                // Treat loops as a unit: a write can affect an earlier read
                // on the next iteration. Never move a copy past such a read.
                let start = self.reads.len();
                let mut safe = true;
                walk(self.p, id, &mut |n| match nodes.get(n) {
                    Local { local } if local == self.dest => self.reads.push(n),
                    Assign { local, .. } if local == self.dest => safe = false,
                    Assign { local, .. } if local == self.source => flow.overwritten = true,
                    _ => {}
                });
                flow.returned |= matches!(nodes.get(id), Return { .. });
                safe && (!flow.overwritten || self.reads.len() == start)
            }
        }
    }
}
