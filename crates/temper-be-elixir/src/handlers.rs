//! A private list of callbacks has a closed calling convention only if
//! every write is a literal registration and every indexed read invokes it.
//! Pass the current heap at dispatch time, never the registration snapshot.
use crate::{state::Effects, translate::Generator};
use std::collections::HashMap;
use temper_tmpl::{
    DeclId, Facts, Module,
    Node::*,
    NodeId, Program, TypeId,
    analysis::{nominal_decl, walk},
};

struct Registry {
    register: DeclId,
    calls: Vec<NodeId>,
    literals: Vec<DeclId>,
    stateful: bool,
}

pub(super) fn analyze(p: &Program, module: &Module, g: &Generator, effects: &mut Effects) {
    let mut candidates = vec![];
    for item in module.all_items() {
        let Class { decl, members } = p.nodes.get(item) else {
            continue;
        };
        if p.decls.get(decl).facts.contains(Facts::EXPORTED) || !p.decls.supers(decl).is_empty() {
            continue;
        }
        for &member in p.nodes.list(members) {
            if let Field { decl } = p.nodes.get(member) {
                let d = p.decls.get(decl);
                if d.facts.contains(Facts::PRIVATE)
                    && !d.facts.contains(Facts::VAR)
                    && g.core_type(d.ty, "core.type ListBuilder")
                {
                    candidates.push(decl);
                }
            }
        }
    }
    if candidates.is_empty() {
        return;
    }
    let mut parents = HashMap::new();
    for root in module.roots() {
        walk(p, root, &mut |id| {
            for &kid in p.nodes.kids(id) {
                parents.insert(kid, id);
            }
        });
    }
    for field in candidates {
        if let Some(registry) = registry(p, g, effects, &parents, field)
            && registry.stateful
            && !registry.calls.is_empty()
        {
            effects.handler_calls.extend(registry.calls);
            effects.threaded.extend(registry.literals.iter().copied());
            effects.handlers.extend(registry.literals);
        }
    }
}

fn registry(
    p: &Program,
    g: &Generator,
    effects: &Effects,
    parents: &HashMap<NodeId, NodeId>,
    field: DeclId,
) -> Option<Registry> {
    let n = &p.nodes;
    let owner = p.decls.get(field).owner;
    let mut registry = Registry {
        register: DeclId::NONE,
        calls: vec![],
        literals: vec![],
        stateful: false,
    };
    let mut initialized = false;
    for (&id, &parent) in parents {
        match n.get(id) {
            SetField {
                field: target,
                value,
                ..
            } if target == field => {
                if !matches!(n.get(value), New { ctor, args, .. }
                    if g.qname(ctor) == "core.type ListBuilder.constructor()" && n.list(args).is_empty())
                {
                    return None;
                }
                initialized = true;
            }
            GetField { field: target, .. } if target == field => {
                let CallMethod {
                    receiver,
                    method,
                    args,
                    ..
                } = n.get(parent)
                else {
                    return None;
                };
                if receiver != id {
                    return None;
                }
                match (g.qname(method).as_str(), g.method_args(args)) {
                    (
                        "core.type ListBuilder.get length()" | "core.type Listed.get length()",
                        [],
                    ) => {}
                    ("core.type Listed.get()", [_]) => {
                        let call = *parents.get(&parent)?;
                        if !matches!(n.get(call), CallValue { callee, may_bubble: false, .. } if callee == parent)
                            || n.ty(call) != TypeId::VOID
                            || !effects.list_calls.contains(&parent)
                        {
                            return None;
                        }
                        registry.calls.push(call);
                    }
                    ("core.type ListBuilder.add()", [value])
                        if registry.register == DeclId::NONE =>
                    {
                        registry.register = registration(p, parents, owner, parent, *value)?;
                    }
                    _ => return None,
                }
            }
            _ => {}
        }
    }
    if !initialized || registry.register == DeclId::NONE {
        return None;
    }
    for &id in parents.keys() {
        match n.get(id) {
            FunctionRef { target } if target == registry.register => return None,
            CallMethod { method, args, .. } if method == registry.register => {
                let [arg] = n.list(args) else { return None };
                let FunctionLiteral { decl, body, .. } = n.get(*arg) else {
                    return None;
                };
                let mut safe = true;
                walk(p, body, &mut |site| {
                    if effects.uses_state(p, site) {
                        safe &= effects.list_calls.contains(&site);
                        registry.stateful = true;
                    }
                    safe &= !matches!(n.get(site), FunctionLiteral { .. } | CallValue { .. });
                });
                if !safe {
                    return None;
                }
                registry.literals.push(decl);
            }
            _ => {}
        }
    }
    Some(registry)
}

// The registration method must do nothing except append its sole
// parameter. A conversion, second use or return could leak the new arity.
fn registration(
    p: &Program,
    parents: &HashMap<NodeId, NodeId>,
    owner: DeclId,
    parent: NodeId,
    value: NodeId,
) -> Option<DeclId> {
    let n = &p.nodes;
    let Local { local } = n.get(value) else {
        return None;
    };
    let interface = nominal_decl(p, p.decls.get(local).ty)?;
    let facts = p.decls.get(interface).facts;
    if !facts.contains(Facts::FUN) || facts.contains(Facts::EXPORTED) {
        return None;
    }
    let statement = *parents.get(&parent)?;
    let body = *parents.get(&statement)?;
    let Method {
        decl,
        params,
        body: method_body,
    } = n.get(*parents.get(&body)?)
    else {
        return None;
    };
    let [param] = n.list(params) else { return None };
    if method_body != body
        || n.kids(body) != [statement]
        || !matches!(n.get(statement), ExprStatement { expr } if expr == parent)
        || !matches!(n.get(*param), Param { decl } if decl == local)
        || p.decls.get(decl).owner != owner
    {
        return None;
    }
    Some(decl)
}

// An explicitly supplied optional argument is widened to nullable.
// This conversion neither creates a closure nor changes its arity.
fn supplied_arg(p: &Program, id: NodeId) -> NodeId {
    match p.nodes.get(id) {
        AsNullable { value } => value,
        _ => id,
    }
}

// A private @fun interface gives every producer and consumer a common
// calling convention. Do not change it if a plain function can cross the
// boundary, or if a capture also belongs to an unrelated callback ABI.
pub(super) fn captures(p: &Program, module: &Module, g: &Generator) -> Effects {
    use std::collections::HashSet;
    let mut result = Effects::default();
    if p.modules.len() != 1 || g.unstable.is_empty() {
        return result;
    }
    let n = &p.nodes;
    let interface = |id| {
        nominal_decl(p, n.ty(id)).filter(|&d| {
            let facts = p.decls.get(d).facts;
            facts.contains(Facts::FUN) && !facts.contains(Facts::EXPORTED)
        })
    };
    let mut cells = HashSet::new();
    let mut blocked = HashSet::new();
    let mut literals = vec![];
    let mut calls = vec![];
    let mut named = HashMap::new();
    let mut uses = HashMap::<_, usize>::new();
    let mut passed = HashMap::<_, usize>::new();
    for root in module.roots() {
        walk(p, root, &mut |id| match n.get(id) {
            Let {
                local,
                init: Some(_),
            } if g.unstable.contains(&local)
                && matches!(
                    p.decls.get(local).ty,
                    TypeId::BOOLEAN
                        | TypeId::INT32
                        | TypeId::INT64
                        | TypeId::FLOAT64
                        | TypeId::STRING
                ) =>
            {
                cells.insert(local);
            }
            Let {
                local,
                init: Some(value),
            } if !g.unstable.contains(&local) => {
                if let FunctionLiteral { decl, .. } = n.get(value) {
                    named.insert(decl, local);
                }
            }
            Local { local } => *uses.entry(local).or_default() += 1,
            CallFunction { callee, args, .. }
                if p.decls.get(callee).facts.contains(Facts::EXPORTED) =>
            {
                for &arg in n.list(args) {
                    if let Local { local } = n.get(supplied_arg(p, arg)) {
                        *passed.entry(local).or_default() += 1;
                    }
                }
            }
            FunctionLiteral { decl, .. } => literals.push((decl, interface(id))),
            ToFun { .. } | FunctionRef { .. } => blocked.extend(interface(id)),
            FromFun { value } => blocked.extend(interface(value)),
            CallValue { callee, .. } => calls.push((id, interface(callee))),
            _ => {}
        });
    }
    // A named closure used only as a direct argument may qualify for
    // a private variant below. A cell never changes the public ABI:
    // check_callback rejects the literal if the full use proof fails.
    let candidate = |decl| {
        named
            .get(&decl)
            .is_some_and(|local| passed.contains_key(local) && passed.get(local) == uses.get(local))
    };
    for &(decl, ty) in &literals {
        if ty.map_or(!candidate(decl), |d| blocked.contains(&d)) {
            for c in p.decls.captures(decl) {
                cells.remove(c);
            }
        }
    }
    let mut threaded = HashSet::new();
    for &(decl, ty) in &literals {
        for &c in p.decls.captures(decl) {
            if cells.contains(&c) {
                threaded.extend(ty);
                result.cells.insert(c);
            }
        }
    }
    for (decl, ty) in literals {
        if ty.is_some_and(|d| threaded.contains(&d)) {
            result.handlers.insert(decl);
            result.threaded.insert(decl);
        }
    }
    for (id, ty) in calls {
        if ty.is_some_and(|d| threaded.contains(&d)) {
            result.handler_calls.insert(id);
        }
    }
    result
}

// The shared coroutine pass wraps a step literal in a
// factory. Its hoisted locals belong to this instance. Only the step
// sees the caller's heap, so creating a factory runs no body effects.
pub(super) fn generators(p: &Program, module: &Module, g: &Generator, effects: &mut Effects) {
    let n = &p.nodes;
    for root in module.roots() {
        walk(p, root, &mut |id| {
            let FunctionLiteral { decl, body, .. } = n.get(id) else {
                return;
            };
            let Some(&last) = n.kids(body).last() else {
                return;
            };
            let Return {
                value: Some(result),
            } = n.get(last)
            else {
                return;
            };
            let CallFunction { callee, args, .. } = n.get(result) else {
                return;
            };
            if g.qname(callee) != "core.safeAdaptGeneratorFn()" {
                return;
            }
            let [literal] = n.list(args) else { return };
            let FunctionLiteral { decl: step, .. } = n.get(*literal) else {
                return;
            };
            effects.factories.insert(decl);
            effects.handlers.extend([decl, step]);
            effects.threaded.extend([decl, step]);
            effects
                .cells
                .extend(p.decls.captures(step).iter().copied().filter(|&d| {
                    p.decls.get(d).owner == decl
                        && p.decls.get(d).kind == temper_tmpl::DeclKind::Local
                }));
        });
    }
}

// A private parameter can use the heap convention if all its inputs are
// known literals and its only use is invocation. A named literal must also
// stay within that same parameter slot, even when the caller retries.
pub(super) fn private_callbacks(
    g: &Generator,
    module: &Module,
    effects: &mut Effects,
) -> Vec<DeclId> {
    use std::collections::HashSet;
    let p = g.p;
    let n = &p.nodes;
    let mut inputs = HashMap::<_, Vec<_>>::new();
    let mut invocations = HashMap::<_, Vec<_>>::new();
    let mut literals = HashMap::new();
    let mut blocked = HashSet::new();
    let mut seen = HashSet::new();
    let mut passed = HashMap::new();
    let mut uses = HashMap::<_, usize>::new();
    let mut known = HashMap::<_, Vec<NodeId>>::new();
    for root in module.roots() {
        walk(p, root, &mut |id| match n.get(id) {
            Local { local } => *uses.entry(local).or_default() += 1,
            Assign { local, .. } => {
                blocked.insert(local);
            }
            FunctionRef { target } => {
                blocked.insert(target);
            }
            FunctionLiteral { decl, .. } => {
                blocked.extend(p.decls.captures(decl));
                if !seen.insert(decl) {
                    blocked.insert(decl);
                }
            }
            Let {
                local,
                init: Some(value),
            } if matches!(n.get(value), FunctionLiteral { .. }) => {
                literals.insert(local, value);
            }
            CallValue { callee, .. } => {
                if let Local { local } = n.get(callee) {
                    invocations.entry(local).or_default().push(id);
                }
            }
            CallFunction { callee, args, .. } => {
                inputs.entry(callee).or_default().push(args);
                for (index, &arg) in n.list(args).iter().enumerate() {
                    if let Local { local } = n.get(supplied_arg(p, arg)) {
                        known.entry(local).or_default().push(id);
                        let slot = (callee, index);
                        if passed.insert(local, slot).is_some_and(|old| old != slot) {
                            blocked.insert(local);
                        }
                    }
                }
            }
            _ => {}
        });
    }
    let mut users = vec![];
    for item in module.all_items() {
        let Function { decl, params, .. } = n.get(item) else {
            continue;
        };
        let Some(sites) = inputs.get(&decl) else {
            continue;
        };
        if blocked.contains(&decl) || p.decls.get(decl).facts.contains(Facts::EXPORTED) {
            continue;
        }
        for (index, &param) in n.list(params).iter().enumerate() {
            let Param { decl: local } = n.get(param) else {
                continue;
            };
            let Some(calls) = invocations.get(&local) else {
                continue;
            };
            if blocked.contains(&local) || uses.get(&local) != Some(&calls.len()) {
                continue;
            }
            let mut threaded = false;
            let producers: Option<Vec<_>> = sites
                .iter()
                .map(|&args| {
                    let mut arg = *n.list(args).get(index)?;
                    if let Local { local } = n.get(arg) {
                        if blocked.contains(&local)
                            || uses.get(&local).copied() != known.get(&local).map(Vec::len)
                        {
                            return None;
                        }
                        arg = *literals.get(&local)?;
                    }
                    let FunctionLiteral { decl, body, .. } = n.get(arg) else {
                        return None;
                    };
                    if blocked.contains(&decl) || effects.handlers.contains(&decl) {
                        return None;
                    }
                    walk(p, body, &mut |id| threaded |= effects.uses_state(p, id));
                    Some(decl)
                })
                .collect();
            if let Some(producers) = producers
                && threaded
            {
                effects.handlers.extend(&producers);
                effects.threaded.extend(producers);
                effects.handler_calls.extend(calls);
                users.push(decl);
            }
        }
    }
    // Unlike a private callback, an exported parameter must still accept
    // ordinary Elixir functions. Specialize only calls using this literal,
    // and only if every use can select the same convention.
    if seen.is_empty() {
        return users;
    }
    let functions: HashMap<_, _> = module
        .all_items()
        .filter_map(|id| match n.get(id) {
            Function { decl, .. } => Some((decl, id)),
            _ => None,
        })
        .collect();
    let mut emitted = HashSet::new();
    let mut rejected = HashSet::new();
    for (test, roots) in [
        (false, &module.items),
        (true, &module.test_items),
        (true, &module.tests),
    ] {
        for &root in roots {
            let (owner, body) = match n.get(root) {
                Function { decl, body, .. } | Test { decl, body, .. } => (decl, body),
                _ => continue,
            };
            if !effects.needs(owner) {
                continue;
            }
            walk(p, body, &mut |id| {
                let CallFunction { callee, args, .. } = n.get(id) else {
                    return;
                };
                if !p.decls.get(callee).facts.contains(Facts::EXPORTED)
                    || effects.specialized.contains_key(&id)
                {
                    return;
                }
                // Each call may have a different mix of plain and heap-aware
                // inputs. Prove the whole mix before committing any change.
                let mut slots = Vec::new();
                let mut producers = Vec::new();
                for (slot, &arg) in n.list(args).iter().enumerate() {
                    let arg = supplied_arg(p, arg);
                    let literal = match n.get(arg) {
                        FunctionLiteral { .. } => arg,
                        Local { local }
                            if !blocked.contains(&local)
                                && uses.get(&local).copied() == known.get(&local).map(Vec::len) =>
                        {
                            let Some(&literal) = literals.get(&local) else {
                                continue;
                            };
                            literal
                        }
                        _ => continue,
                    };
                    let FunctionLiteral { decl, body, .. } = n.get(literal) else {
                        continue;
                    };
                    if blocked.contains(&decl) || p.decls.captures(decl).is_empty() {
                        continue;
                    }
                    let mut stateful = false;
                    walk(p, body, &mut |node| stateful |= effects.uses_state(p, node));
                    if stateful {
                        slots.push(slot);
                        producers.push(decl);
                    }
                }
                if slots.is_empty() {
                    return;
                }
                let Some(plan) = variants(g, &functions, effects, (callee, slots.clone()), test)
                else {
                    rejected.extend(producers);
                    return;
                };
                effects.variants.extend(
                    plan.into_iter()
                        .filter(|v| emitted.insert((test, v.item, v.slots.clone()))),
                );
                effects.specialized.insert(id, slots);
                effects.handler_calls.insert(id);
                effects.handlers.extend(&producers);
                effects.threaded.extend(producers);
            });
        }
    }
    // A named literal may be passed repeatedly with different companion
    // callbacks. A failed proof at any of its sites invalidates its ABI.
    for producer in rejected {
        effects.handlers.remove(&producer);
    }
    users
}

// A caller can supply a heap-aware closure to a pure exported function
// without changing its public calling convention. Every selected parameter
// must only be invoked or forwarded. Key recursive visits by the exact
// positions in the callee, since forwarding may reorder the callbacks.
fn variants(
    g: &Generator,
    functions: &HashMap<DeclId, NodeId>,
    effects: &Effects,
    entry: (DeclId, Vec<usize>),
    test: bool,
) -> Option<Vec<super::Variant>> {
    let p = g.p;
    let n = &p.nodes;
    let mut pending = vec![entry];
    let mut seen = std::collections::HashSet::new();
    let mut result = vec![];
    while let Some((decl, slots)) = pending.pop() {
        if !seen.insert((decl, slots.clone())) {
            continue;
        }
        let item = *functions.get(&decl)?;
        let Function { params, body, .. } = n.get(item) else {
            return None;
        };
        let d = p.decls.get(decl);
        let sig = p.types.signature(d.ty)?;
        if effects.needs(decl)
            || d.facts.contains(Facts::GENERATOR)
            || d.facts.contains(Facts::CONNECTED)
        {
            return None;
        }
        let defaults = temper_tmpl::analysis::defaults(p, body);
        let mut supplied = vec![];
        let mut formals = HashMap::new();
        for &slot in &slots {
            let Param { decl } = n.get(*n.list(params).get(slot)?) else {
                return None;
            };
            // Each selected slot originates at a non-null literal and is
            // forwarded unchanged. Its private parameter can bind the
            // resolved local directly. Other defaults must still be walked.
            let local = if *sig.optional.get(slot)? {
                let default = defaults.iter().find(|d| d.param == decl)?;
                supplied.push((slot, *default));
                default.local
            } else {
                decl
            };
            formals.insert(local, (0usize, 0usize));
        }
        let mut variant = super::Variant {
            test,
            item,
            slots,
            supplied,
            calls: vec![],
            forwards: vec![],
        };
        let statements = variant.statements(p, body).collect::<Vec<_>>();
        let mut safe = true;
        let mut inspect = |id| match n.get(id) {
            Local { local } => {
                safe &= !variant.supplied.iter().any(|(_, d)| d.param == local);
                if let Some((reads, _)) = formals.get_mut(&local) {
                    *reads += 1;
                }
            }
            CallValue { callee, .. } => {
                if let Local { local } = n.get(callee)
                    && let Some((_, accepted)) = formals.get_mut(&local)
                {
                    *accepted += 1;
                    variant.calls.push(id);
                }
            }
            CallFunction { callee, args, .. } => {
                let mut next = Vec::new();
                for (index, &arg) in n.list(args).iter().enumerate() {
                    if let Local { local } = n.get(supplied_arg(p, arg))
                        && let Some((_, accepted)) = formals.get_mut(&local)
                    {
                        *accepted += 1;
                        next.push(index);
                    }
                }
                if next.is_empty() {
                    // A copy in the test module can still call a public
                    // pure function through its ordinary library name.
                    safe &= functions.contains_key(&callee)
                        && p.decls.get(callee).facts.contains(Facts::EXPORTED)
                        && !effects.needs(callee);
                } else {
                    variant.forwards.push((id, next.clone()));
                    pending.push((callee, next));
                }
            }
            // Immutable list reads lower locally in both library and test
            // variants. Builder or host method calls need a separate proof.
            CallMethod {
                receiver, method, ..
            } if g.core_type(n.ty(receiver), "core.type List")
                && matches!(
                    g.qname(method).as_str(),
                    "core.type List.get length()"
                        | "core.type Listed.get length()"
                        | "core.type List.get()"
                        | "core.type Listed.get()"
                        | "core.type Listed.get isEmpty()"
                ) => {}
            FunctionLiteral { .. }
            | FunctionRef { .. }
            | CallMethod { .. }
            | New { .. }
            | GetModuleLet { .. }
            | GetField { .. }
            | Assign { .. } => safe = false,
            _ => {}
        };
        for stmt in statements {
            walk(p, stmt, &mut inspect);
        }
        if !safe
            || formals
                .values()
                .any(|&(reads, accepted)| reads == 0 || reads != accepted)
        {
            return None;
        }
        result.push(variant);
    }
    result.iter().any(|v| !v.calls.is_empty()).then_some(result)
}
