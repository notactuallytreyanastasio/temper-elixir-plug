//! Propagate local copies after scalar replacement, before value numbering.
//! Only substitute names. Calls and field reads stay at their evaluation site.
use std::collections::HashSet;
use temper_tmpl::{Builder, DeclId, Node, NodeId, Program, analysis::walk};

pub fn lower(p: Program) -> Program {
    let mut blocks = vec![];
    let mut captured = HashSet::new();
    for root in p.modules.iter().flat_map(|m| m.roots()) {
        walk(&p, root, &mut |id| match p.nodes.get(id) {
            Node::Block { .. } => blocks.push(id),
            Node::FunctionLiteral { decl, .. } => {
                captured.extend(p.decls.captures(decl).iter().copied());
            }
            _ => {}
        });
    }
    let mut b = Builder::from_program(p);
    let mut changed = false;
    for block in blocks {
        let stmts = b.program().nodes.kids(block).to_vec();
        let mut keep = Vec::new();
        for (i, &stmt) in stmts.iter().enumerate() {
            // Scalar replacement leaves empty blocks in place of handle aliases.
            if matches!(b.program().nodes.get(stmt), Node::Block { .. })
                && b.program().nodes.kids(stmt).is_empty()
            {
                continue;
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
    // A direct assignment ends the copy's lifetime *after* its RHS.
    // Nested writes may be conditional or loop-carried. Keep the original
    // binding when a read could see a different version on any path.
    let mut reads = vec![];
    let mut overwritten = false;
    let mut first_write = None;
    for &id in rest {
        let mut conditional = false;
        let before = reads.len();
        walk(p, id, &mut |n| match p.nodes.get(n) {
            Local { local } if local == dest => reads.push(n),
            Assign { local, .. } if local == source => overwritten = true,
            Assign { local, .. } if local == dest && n != id => conditional = true,
            _ => {}
        });
        if conditional || (overwritten && reads.len() != before) {
            return false;
        }
        if let Assign { local, value } = p.nodes.get(id)
            && local == dest
        {
            first_write = Some((id, value));
            break;
        }
    }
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
