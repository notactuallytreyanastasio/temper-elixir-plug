//! Lift direct local recursion before reachability and effect analysis.
//! The private function takes stable free values as explicit parameters.
//! Mutable objects keep their handles and the usual heap calling convention.
use std::collections::HashSet;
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
        for group in function_groups(p, p.nodes.kids(body)) {
            if let Some(plan) = plan(p, decl, body, &group) {
                let b = builder.get_or_insert_with(|| Builder::from_program(p.clone()));
                plan.lift(p, b, module.decl, decl, &group);
            }
        }
    }
    builder.map(Builder::finish)
}

struct Plan {
    literal: DeclId,
    params: Vec<NodeId>,
    body: NodeId,
    calls: Vec<NodeId>,
    reads: Vec<(NodeId, usize)>,
    recursive: HashSet<NodeId>,
}

fn plan(p: &Program, owner: DeclId, root: NodeId, group: &FunctionGroup) -> Option<Plan> {
    let [local] = group.members.as_slice() else {
        return None;
    };
    let n = &p.nodes;
    let Let {
        init: Some(init), ..
    } = n.get(group.lets[0])
    else {
        return None;
    };
    let FunctionLiteral { decl, params, body } = n.get(init) else {
        return None;
    };
    let d = p.decls.get(decl);
    let sig = p.types.signature(d.ty)?;
    if d.facts.contains(Facts::GENERATOR)
        || sig.bubbles
        || sig.optional.contains(&true)
        || group.captures.iter().any(|&c| {
            let capture = p.decls.get(c);
            capture.owner != owner
                || capture.facts.contains(Facts::VAR)
                || !matches!(capture.kind, DeclKind::Local | DeclKind::Param)
        })
    {
        return None;
    }
    // Every use of the function must be the callee of a direct invocation.
    // A nested closure would also need its capture list and ownership rebuilt.
    let mut calls = vec![];
    let mut uses = 0;
    let mut safe = true;
    walk(p, root, &mut |id| match n.get(id) {
        Local { local: target } if target == *local => uses += 1,
        CallValue { callee, args, .. } if matches!(n.get(callee), Local { local: target } if target == *local) =>
        {
            safe &= n.list(args).len() == sig.params.len();
            calls.push(id);
        }
        Assign { local, .. } if group.captures.contains(&local) => safe = false,
        FunctionLiteral { decl: other, .. }
            if other != decl && p.decls.captures(other).contains(local) =>
        {
            safe = false
        }
        _ => {}
    });
    let mut recursive = HashSet::new();
    let mut reads = vec![];
    walk(p, body, &mut |id| match n.get(id) {
        FunctionLiteral { .. } | This {} => safe = false,
        CallValue { .. } => {
            recursive.insert(id);
        }
        Local { local } => {
            if let Some(index) = group.captures.iter().position(|&c| c == local) {
                reads.push((id, index));
            }
        }
        _ => {}
    });
    (safe && uses == calls.len()).then(|| Plan {
        literal: decl,
        params: n.list(params).to_vec(),
        body,
        calls,
        reads,
        recursive,
    })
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
        let sig = p.types.signature(p.decls.get(self.literal).ty).unwrap();
        let mut types = sig.params.to_vec();
        types.extend(group.captures.iter().map(|&c| p.decls.get(c).ty));
        let ty = b.function_type(&types, sig.result, false);
        let name = format!("{}_{}", p.name(owner), p.name(group.members[0]));
        let target = b.declare(DeclKind::Function, &name, module, ty);
        let mut params = self.params;
        let mut captures = vec![];
        for &c in &group.captures {
            let arg = b.declare(DeclKind::Param, p.name(c), target, p.decls.get(c).ty);
            captures.push(arg);
            params.push(b.param(arg));
        }
        for id in p
            .decls
            .ids()
            .filter(|&id| p.decls.get(id).owner == self.literal)
        {
            b.set_owner(id, target);
        }
        for (read, index) in self.reads {
            let value = b.local(captures[index]);
            b.replace_with(read, value);
        }
        for call in self.calls {
            let CallValue { args, .. } = p.nodes.get(call) else {
                unreachable!()
            };
            let mut args = p.nodes.list(args).to_vec();
            let extra = if self.recursive.contains(&call) {
                &captures
            } else {
                &group.captures
            };
            args.extend(extra.iter().map(|&c| b.local(c)));
            let direct = b.call(target, &args);
            b.replace_with(call, direct);
        }
        let function = b.function(target, &params, self.body);
        b.add_item(module, function);
        let empty = b.block(&[]);
        b.replace_with(group.lets[0], empty);
    }
}
