//! Plan explicit scalar state and private module object inputs.
//! Only the initializer can supply an object handle. All other callers
//! must be known helpers that can forward it without changing a public ABI.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use temper_tmpl::{
    Builder, DeclId, DeclKind, Facts,
    Node::*,
    NodeId, Program,
    analysis::{module_refs, walk},
};

#[derive(Default)]
struct Plan {
    helpers: BTreeMap<DeclId, NodeId>,
    needs: BTreeMap<DeclId, BTreeSet<DeclId>>,
    reads: Vec<(NodeId, DeclId, DeclId)>,
    calls: Vec<(NodeId, Option<DeclId>, DeclId)>,
}

// Mutable slots share the same closed-caller and initialization proof
// as forwarded handles. Only their representation differs.
fn plan(p: &Program, m: &temper_tmpl::Module, mutable: bool, imported: &HashSet<DeclId>) -> Plan {
    let n = &p.nodes;
    let mut initialized = HashMap::new();
    let tests = mutable.then(|| temper_tmpl::analysis::test_parts(p, m));
    for (index, &stmt) in n.kids(m.init).iter().enumerate() {
        if let InitLet { target, value } = n.get(stmt) {
            let d = p.decls.get(target);
            // An effectful scalar initializer used by tests must run once,
            // in the library, even when the binding itself is immutable.
            let test_snapshot = tests
                .as_ref()
                .is_some_and(|parts| parts.used.contains(&target))
                && !d.facts.contains(Facts::EXPORTED)
                && crate::imports::scalar(d.ty)
                && matches!(n.get(value), CallFunction { .. });
            let snapshot = test_snapshot
                || (mutable
                    && !d.facts.contains(Facts::EXPORTED)
                    && crate::imports::scalar(d.ty)
                    && matches!(n.get(value), GetModuleLet { target: owner }
                    if imported.contains(&owner) || p.decls.get(owner).facts.contains(Facts::VAR)
                    && p.decls.get(owner).facts.contains(Facts::EXPORTED)
                    && p.decls.get(owner).owner != m.decl));
            let eligible = if mutable {
                snapshot
                    || matches!(
                        n.get(value),
                        Int32Lit { .. }
                            | Int64Lit { .. }
                            | Float64Lit { .. }
                            | BoolLit { .. }
                            | StringLit { .. }
                    )
            } else {
                matches!(n.get(value), New { .. })
            };
            let facts = d.facts;
            if eligible
                && (snapshot || facts.contains(Facts::VAR) == mutable)
                && (mutable || !facts.contains(Facts::EXPORTED))
                && !facts.contains(Facts::CONNECTED)
                && !facts.contains(Facts::KEEP)
            {
                initialized.insert(target, index);
            }
        }
    }
    if initialized.is_empty() {
        return Plan::default();
    }

    let mut helpers = BTreeMap::new();
    for item in m
        .items
        .iter()
        .copied()
        .chain(m.test_items.iter().copied().filter(|_| mutable))
    {
        if let Function { decl, .. } = n.get(item) {
            let d = p.decls.get(decl);
            if (mutable || !d.facts.contains(Facts::EXPORTED))
                && !d.facts.contains(Facts::CONNECTED)
                && !d.facts.contains(Facts::KEEP)
                && p.decls.type_params(decl).is_empty()
                // Mutable slots use the existing state argument. Forwarding
                // object handles adds parameters and still requires fixed arity.
                && p.types
                    .signature(d.ty)
                    .is_some_and(|s| mutable || !s.optional.contains(&true))
            {
                helpers.insert(decl, item);
            }
        }
    }
    // Propagate each requirement backwards, including around recursive
    // cycles. Disqualify an object if any path reaches an unknown caller.
    let mut callers = HashMap::<_, Vec<_>>::new();
    let mut blocked = HashSet::new();
    let mut pending = Vec::new();
    let mut reads = vec![];
    let mut calls = vec![];
    // Directory modules before the root run in dependency order. Their
    // initializers and ordinary functions can use the same scalar snapshot.
    let clients: HashSet<_> = p
        .modules
        .iter()
        .take_while(|entry| !entry.path.is_empty())
        .chain(p.modules.iter().find(|entry| entry.path.is_empty()))
        .filter(|entry| mutable && !m.path.is_empty() && entry.decl != m.decl)
        .flat_map(|entry| {
            entry.roots().filter(|&id| {
                id == entry.init
                    || Some(id) == entry.test_init
                    || matches!(n.get(id), Function { .. } | Test { .. })
            })
        })
        .collect();
    for root in p.modules.iter().flat_map(|module| module.roots()) {
        let caller = match n.get(root) {
            Function { decl, .. } if helpers.contains_key(&decl) => Some(decl),
            _ if clients.contains(&root) => Some(DeclId::NONE),
            Test { .. } if mutable && m.tests.contains(&root) => Some(DeclId::NONE),
            _ => None,
        };
        walk(p, root, &mut |id| match n.get(id) {
            FunctionLiteral { .. } => blocked.extend(module_refs(p, id)),
            FunctionRef { target } => {
                blocked.insert(target);
            }
            SetModuleLet { target, .. } if !mutable => {
                blocked.insert(target);
            }
            GetModuleLet { target } | SetModuleLet { target, .. }
                if initialized.contains_key(&target) =>
            {
                if let Some(owner) = caller {
                    pending.push((owner, target));
                    reads.push((id, owner, target));
                } else if root != m.init {
                    blocked.insert(target);
                }
            }
            CallFunction { callee, .. } if helpers.contains_key(&callee) => {
                if let Some(owner) = caller {
                    callers.entry(callee).or_default().push(owner);
                } else if root != m.init {
                    blocked.insert(callee);
                }
                calls.push((id, caller, callee));
            }
            _ => {}
        });
    }
    // The initializer (DeclId::NONE) publishes exported slots even when
    // no function in this library reads them.
    if mutable {
        for &target in initialized.keys() {
            if p.decls.get(target).facts.contains(Facts::EXPORTED) {
                pending.push((DeclId::NONE, target));
            }
        }
    }
    if pending.is_empty() {
        return Plan::default();
    }
    let mut needs = BTreeMap::<DeclId, BTreeSet<DeclId>>::new();
    while let Some((helper, input)) = pending.pop() {
        if blocked.contains(&helper) {
            blocked.insert(input);
        } else if needs.entry(helper).or_default().insert(input)
            && let Some(parents) = callers.get(&helper)
        {
            pending.extend(parents.iter().map(|&parent| (parent, input)));
        }
    }
    // An initializer is complete only after the entire statement returns.
    for (index, &stmt) in n.kids(m.init).iter().enumerate() {
        for target in module_refs(p, stmt) {
            if initialized.get(&target).is_some_and(|&at| at >= index) {
                blocked.insert(target);
            }
            if let Some(inputs) = needs.get(&target) {
                blocked.extend(inputs.iter().filter(|d| initialized[d] >= index).copied());
            }
        }
    }
    needs.retain(|_, inputs| {
        inputs.retain(|d| !blocked.contains(d));
        !inputs.is_empty()
    });
    Plan {
        helpers,
        needs,
        reads,
        calls,
    }
}

pub fn slots(
    p: &Program,
    m: &temper_tmpl::Module,
    imported: &HashSet<DeclId>,
) -> (HashSet<DeclId>, bool) {
    let needs = plan(p, m, true, imported).needs;
    let public = needs
        .keys()
        .any(|&d| d == DeclId::NONE || p.decls.get(d).facts.contains(Facts::EXPORTED));
    (needs.into_values().flatten().collect(), public)
}

pub fn lower(p: Program) -> Program {
    let Some(entry) = p
        .modules
        .iter()
        .find(|m| m.path.is_empty())
        .or_else(|| p.modules.first().filter(|_| p.modules.len() == 1))
    else {
        return p;
    };
    let Plan {
        helpers,
        needs,
        reads,
        calls,
    } = plan(&p, entry, false, &HashSet::new());
    if needs.is_empty() {
        return p;
    }
    let mut b = Builder::from_program(p);
    let mut params = HashMap::new();
    for (&helper, inputs) in &needs {
        let item = helpers[&helper];
        let Function {
            params: original,
            body,
            ..
        } = b.program().nodes.get(item)
        else {
            unreachable!()
        };
        let mut args = b.program().nodes.list(original).to_vec();
        let sig = b
            .program()
            .types
            .signature(b.program().decls.get(helper).ty)
            .unwrap();
        let (mut types, result, bubbles) = (sig.params.to_vec(), sig.result, sig.bubbles);
        for &input in inputs {
            let name = b.program().name(input).to_owned();
            let ty = b.program().decls.get(input).ty;
            let param = b.declare_made(DeclKind::Param, &[&name], helper, ty);
            let d = b.program().decls.get(input);
            let (span, name_span) = (d.span, d.name_span);
            b.set_decl_spans(param, span, name_span);
            params.insert((helper, input), param);
            types.push(ty);
            let node = b.param(param);
            b.set_span(node, name_span, true);
            args.push(node);
        }
        let ty = b.function_type(&types, result, bubbles);
        b.set_decl_type(helper, ty);
        let function = b.function(helper, &args, body);
        b.replace_with(item, function);
    }
    for (site, helper, input) in reads {
        if let Some(&param) = params.get(&(helper, input)) {
            let read = b.local(param);
            b.replace_with(site, read);
        }
    }
    for (site, caller, callee) in calls {
        let Some(inputs) = needs.get(&callee) else {
            continue;
        };
        let mut args = b.program().nodes.kids(site).to_vec();
        for &input in inputs {
            let arg = match caller {
                Some(owner) => b.local(params[&(owner, input)]),
                None => b.get_module_let(input),
            };
            b.set_span(arg, b.program().nodes.span(site), true);
            args.push(arg);
        }
        let call = b.call(callee, &args);
        b.replace_with(site, call);
    }
    b.renumber();
    b.finish()
}

#[test]
fn lifted_calls_and_signatures_validate() {
    use temper_be_testkit as kit;
    use temper_tmpl::{Profile, validate};
    kit::with_stack(|| {
        let cases = kit::cases("elixir", &["generics"]);
        let case = cases.iter().find(|c| c.key == "generics").unwrap();
        let original = kit::program(case);
        // The frontend normally orders these. Simulate an initializer
        // calling bump before its map exists and require a conservative skip.
        let init = original.modules[0].init;
        let mut stmts = original.nodes.kids(init).to_vec();
        let pos = stmts
            .iter()
            .position(|&s| {
                matches!(original.nodes.get(s),
            InitLet { target, .. } if original.name(target) == "tally")
            })
            .unwrap();
        let late = stmts.remove(pos);
        stmts.push(late);
        let mut b = Builder::from_program(original.clone());
        let body = b.block(&stmts);
        b.replace_with(init, body);
        b.renumber();
        let early = lower(b.finish());
        assert!(early.modules[0].items.iter().any(|&id| {
            matches!(early.nodes.get(id), Function { decl, params, .. }
                if early.name(decl) == "bump" && early.nodes.list(params).len() == 1)
        }));

        let p = lower(original);
        let problems = validate(&p, &Profile::full());
        assert!(problems.is_empty(), "{problems:#?}");
        assert!(p.modules[0].items.iter().any(|&id| {
            matches!(p.nodes.get(id), Function { decl, params, .. }
                if p.name(decl) == "bump" && p.nodes.list(params).len() == 2)
        }));
    });
}
