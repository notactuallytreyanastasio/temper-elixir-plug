//! Lift direct local recursion before reachability and effect analysis.
//! The private function takes stable free values as explicit parameters.
//! Mutable objects keep their handles and the usual heap calling convention.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use temper_tmpl::{
    Builder, DeclId, DeclKind, Facts,
    Node::*,
    NodeId, Program,
    analysis::{FunctionGroup, function_groups, walk},
};

pub fn lower(p: &Program) -> Option<Program> {
    let [module] = p.modules.as_slice() else {
        return None;
    };
    let mut builder = None;
    for item in module.all_items() {
        let Function { decl, body, .. } = p.nodes.get(item) else {
            continue;
        };
        if !p.decls.type_params(decl).is_empty() {
            continue;
        }
        // Block expressions and branch bodies can introduce their own
        // recursive groups. Stop at literals, whose locals have another owner.
        let mut pending = vec![body];
        while let Some(id) = pending.pop() {
            let node = p.nodes.get(id);
            if matches!(node, FunctionLiteral { .. }) {
                continue;
            }
            pending.extend(p.nodes.kids(id).iter().rev().copied());
            let (Block { stmts } | BlockValue { stmts, .. }) = node else {
                continue;
            };
            for group in function_groups(p, p.nodes.list(stmts)) {
                if let Some(plan) = plan(p, decl, body, &group) {
                    let b = builder.get_or_insert_with(|| Builder::from_program(p.clone()));
                    plan.lift(p, b, module.decl, decl, &group);
                }
            }
        }
    }
    builder.map(Builder::finish)
}

struct Member {
    literal: DeclId,
    params: Vec<NodeId>,
    body: NodeId,
    reads: Vec<(NodeId, DeclId)>,
    captures: BTreeSet<DeclId>,
}

struct Call {
    site: NodeId,
    caller: Option<usize>,
    callee: usize,
}

struct Plan {
    members: Vec<Member>,
    calls: Vec<Call>,
}

fn plan(p: &Program, owner: DeclId, root: NodeId, group: &FunctionGroup) -> Option<Plan> {
    let n = &p.nodes;
    if group.captures.iter().any(|&c| {
        let capture = p.decls.get(c);
        capture.owner != owner
            || capture.facts.contains(Facts::VAR)
            || !matches!(capture.kind, DeclKind::Local | DeclKind::Param)
    }) {
        return None;
    }

    let mut members = vec![];
    let mut callers = HashMap::new();
    let mut safe = true;
    for (index, &stmt) in group.lets.iter().enumerate() {
        let Let {
            init: Some(init), ..
        } = n.get(stmt)
        else {
            return None;
        };
        let FunctionLiteral { decl, params, body } = n.get(init) else {
            return None;
        };
        let d = p.decls.get(decl);
        let sig = p.types.signature(d.ty)?;
        if d.facts.contains(Facts::GENERATOR) || sig.bubbles {
            return None;
        }
        let mut reads = vec![];
        walk(p, body, &mut |id| match n.get(id) {
            FunctionLiteral { .. } | This {} => safe = false,
            CallValue { .. } => {
                callers.insert(id, index);
            }
            Local { local } if group.captures.contains(&local) => reads.push((id, local)),
            _ => {}
        });
        members.push(Member {
            literal: decl,
            params: n.list(params).to_vec(),
            body,
            captures: reads.iter().map(|&(_, c)| c).collect(),
            reads,
        });
    }
    // A single escaping reference or indirect capture invalidates the group.
    // Do not rewrite any binding until all call sites pass this check.
    let mut calls = vec![];
    let mut uses = 0;
    walk(p, root, &mut |id| match n.get(id) {
        Local { local } if group.members.contains(&local) => uses += 1,
        CallValue { callee, args, .. } => {
            if let Local { local } = n.get(callee)
                && let Some(callee) = group.members.iter().position(|&c| c == local)
            {
                safe &= n.list(args).len() == members[callee].params.len();
                calls.push(Call {
                    site: id,
                    caller: callers.get(&id).copied(),
                    callee,
                });
            }
        }
        Assign { local, .. } if group.captures.contains(&local) => safe = false,
        FunctionLiteral { decl, .. }
            if !members.iter().any(|m| m.literal == decl)
                && p.decls
                    .captures(decl)
                    .iter()
                    .any(|c| group.members.contains(c)) =>
        {
            safe = false
        }
        _ => {}
    });
    if !safe || uses != calls.len() {
        return None;
    }

    // A caller must forward values read only by its callees. Groups may
    // include one-way edges, so a shared union can add unused parameters.
    let mut incoming = vec![BTreeSet::new(); members.len()];
    for call in &calls {
        if let Some(caller) = call.caller
            && caller != call.callee
        {
            incoming[call.callee].insert(caller);
        }
    }
    let mut pending = vec![];
    for (index, member) in members.iter().enumerate() {
        pending.extend(member.captures.iter().map(|&capture| (index, capture)));
    }
    while let Some((callee, capture)) = pending.pop() {
        for &caller in &incoming[callee] {
            if members[caller].captures.insert(capture) {
                pending.push((caller, capture));
            }
        }
    }
    Some(Plan { members, calls })
}

impl Plan {
    fn lift(
        self,
        p: &Program,
        b: &mut Builder,
        module: DeclId,
        owner: DeclId,
        group: &FunctionGroup,
    ) {
        // Declare every target first, including forward references.
        let mut targets = vec![];
        let mut bindings = vec![];
        for (member, &local) in self.members.iter().zip(&group.members) {
            let sig = p.types.signature(p.decls.get(member.literal).ty).unwrap();
            let mut types = sig.params.to_vec();
            types.extend(member.captures.iter().map(|&c| p.decls.get(c).ty));
            // Calls already include omitted arguments. Keep the source
            // optional flags and leave appended captures required.
            let ty = b.function_type_with(&types, sig.optional, sig.result, false);
            let name = format!("{}_{}", p.name(owner), p.name(local));
            let target = b.declare(DeclKind::Function, &name, module, ty);
            targets.push(target);
            let mut captures = BTreeMap::new();
            for &c in &member.captures {
                captures.insert(
                    c,
                    b.declare(DeclKind::Param, p.name(c), target, p.decls.get(c).ty),
                );
            }
            bindings.push(captures);
        }
        for Call {
            site,
            caller,
            callee,
        } in self.calls
        {
            let CallValue { args, .. } = p.nodes.get(site) else {
                unreachable!()
            };
            let mut args = p.nodes.list(args).to_vec();
            for &c in bindings[callee].keys() {
                args.push(b.local(caller.map_or(c, |i| bindings[i][&c])));
            }
            let direct = b.call(targets[callee], &args);
            b.replace_with(site, direct);
        }
        for (index, member) in self.members.into_iter().enumerate() {
            let target = targets[index];
            for id in p
                .decls
                .ids()
                .filter(|&id| p.decls.get(id).owner == member.literal)
            {
                b.set_owner(id, target);
            }
            for (read, capture) in member.reads {
                let value = b.local(bindings[index][&capture]);
                b.replace_with(read, value);
            }
            let mut params = member.params;
            params.extend(bindings[index].values().map(|&arg| b.param(arg)));
            let function = b.function(target, &params, member.body);
            b.add_item(module, function);
            let empty = b.block(&[]);
            b.replace_with(group.lets[index], empty);
        }
    }
}
