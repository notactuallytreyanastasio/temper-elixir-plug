//! Decide which calls need an explicit object-state argument. Propagate
//! backwards along call edges so mutually recursive functions agree on
//! their signatures. The module initializer is the root with no declaration.
#[path = "handlers.rs"]
mod handlers;
use std::collections::{HashMap, HashSet};
use temper_tmpl::{
    DeclId, DeclKind, Facts, Module, Node, Program,
    analysis::{ancestors, nominal_decl, walk},
};

#[derive(Clone, Default)]
pub struct Access {
    pub reads: HashSet<DeclId>,
    pub writes: HashSet<DeclId>,
    // Calls with external effects or fresh identities cannot be merged.
    pub opaque: bool,
}

impl Access {
    pub(super) fn uses_imports(&self, imports: &crate::imports::Imports) -> bool {
        self.reads
            .iter()
            .chain(&self.writes)
            .any(|id| imports.state_keys.contains_key(id))
    }
}

#[derive(Clone)]
pub(super) struct Variant {
    pub test: bool,
    pub item: temper_tmpl::NodeId,
    pub slots: Vec<usize>,
    pub supplied: Vec<(usize, temper_tmpl::analysis::ParamDefault)>,
    pub calls: Vec<temper_tmpl::NodeId>,
    pub forwards: Vec<(temper_tmpl::NodeId, Vec<usize>)>,
}

impl Variant {
    pub fn statements<'a>(
        &'a self,
        p: &'a Program,
        body: temper_tmpl::NodeId,
    ) -> impl Iterator<Item = temper_tmpl::NodeId> + 'a {
        p.nodes
            .kids(body)
            .iter()
            .copied()
            .filter(|id| !self.supplied.iter().any(|(_, default)| default.stmt == *id))
    }
}

#[derive(Clone, Default)]
pub struct Effects {
    pub(super) variants: Vec<Variant>,
    pub(super) specialized: HashMap<temper_tmpl::NodeId, Vec<usize>>,
    access: HashMap<DeclId, Access>,
    threaded: HashSet<DeclId>,
    pub(super) handlers: HashSet<DeclId>,
    pub(super) handler_calls: HashSet<temper_tmpl::NodeId>,
    identity: HashSet<DeclId>,
    pub factories: HashSet<DeclId>,
    pub cells: HashSet<DeclId>,
    pub slots: HashSet<DeclId>,
    pub public_state: bool,
    pub imports_at_startup: bool,
    pub immutable_params: HashSet<DeclId>,
    pub map_calls: HashSet<temper_tmpl::NodeId>,
    pub list_calls: HashSet<temper_tmpl::NodeId>,
}

pub fn called(node: Node) -> Option<DeclId> {
    match node {
        Node::CallFunction { callee, .. } => Some(callee),
        Node::CallMethod { method, .. } => Some(method),
        Node::New { ctor, .. } => Some(ctor),
        Node::GetField { field, .. } | Node::SetField { field, .. } => Some(field),
        _ => None,
    }
}

pub fn test_op(p: &Program, decl: DeclId) -> Option<&str> {
    let method = p.name(decl);
    if !matches!(
        method,
        "assert" | "assertHard" | "softFailToHard" | "passing" | "messages"
    ) {
        return None;
    }
    let owner = p.decls.get(decl).owner;
    (temper_tmpl::qname::is_external(p, decl)
        && temper_tmpl::qname::std_key(p, owner).as_deref() == Some("std/testing.type Test"))
    .then_some(method)
}

// Resolve by source name and member kind, before Elixir name escaping.
// The typed IR has already checked the substituted interface signature.
pub(crate) fn implementation(
    p: &Program,
    class: DeclId,
    members: temper_tmpl::Kids,
    method: DeclId,
) -> Option<DeclId> {
    // Match interp::find_member. An abstract declaration never hides a
    // concrete body later in the breadth-first search.
    provider(p, members, method).or_else(|| {
        ancestors(p, class).into_iter().find_map(|parent| {
            p.modules
                .iter()
                .flat_map(Module::all_items)
                .find_map(|item| match p.nodes.get(item) {
                    Node::Interface { decl, members } if decl == parent => {
                        provider(p, members, method)
                    }
                    _ => None,
                })
        })
    })
}

fn provider(p: &Program, members: temper_tmpl::Kids, method: DeclId) -> Option<DeclId> {
    let expected = p.signature(method)?;
    let mut matches = p.nodes.list(members).iter().filter_map(|&id| {
        let (Node::Method { decl, .. } | Node::Field { decl }) = p.nodes.get(id) else {
            return None;
        };
        let d = p.decls.get(decl);
        if p.name(decl) != p.name(method)
            || d.facts.contains(Facts::PRIVATE)
            || d.facts.contains(Facts::PROTECTED)
        {
            return None;
        }
        let kind = p.decls.get(method).kind;
        let compatible = match (d.kind, kind) {
            (DeclKind::Field, DeclKind::Getter) => expected.params.is_empty(),
            (DeclKind::Field, DeclKind::Setter) => {
                d.facts.contains(Facts::VAR) && expected.params.len() == 1
            }
            _ => d.kind == kind && p.signature(decl)?.params.len() == expected.params.len(),
        };
        compatible.then_some(decl)
    });
    let target = matches.next()?;
    matches.next().is_none().then_some(target)
}

// A caller can observe identity even when the defining module never
// compares instances. Collect observations once, including test roots.
#[derive(Default)]
pub struct Identity {
    compared: HashSet<DeclId>,
    unknown: bool,
}

impl Identity {
    pub fn analyze(p: &Program) -> Self {
        let mut result = Self::default();
        for root in p.modules.iter().flat_map(Module::roots) {
            walk(p, root, &mut |id| {
                // User-defined and synthesized == are ordinary calls.
                if let Node::Identical { left, right } = p.nodes.get(id) {
                    for operand in [left, right] {
                        match nominal_decl(p, p.nodes.ty(operand)) {
                            Some(ty) => {
                                result.compared.insert(ty);
                            }
                            None => result.unknown = true,
                        }
                    }
                }
            });
        }
        result
    }
}

impl Effects {
    pub fn analyze(
        p: &Program,
        module: &Module,
        generator: &crate::translate::Generator,
        identity: &Identity,
    ) -> Self {
        let proof = Self {
            immutable_params: generator.immutable_callback_params(module),
            ..Self::default()
        };
        let generator = &crate::translate::Generator {
            effects: &proof,
            ..*generator
        };
        let (mut slots, public_state) =
            crate::module_inputs::slots(p, module, &generator.imports.state_variables);
        // Reach partitioning puts test-only bindings in a separate initializer.
        // Scalar literals and snapshots of already initialized scalar exports
        // can start a suite without replaying library effects.
        if let Some(init) = module.test_init {
            for &stmt in p.nodes.kids(init) {
                if let Node::InitLet { target, value } = p.nodes.get(stmt)
                    && match p.nodes.get(value) {
                        Node::GetModuleLet { target: owner } => {
                            generator.imports.state_variables.contains(&owner)
                        }
                        Node::Int32Lit { .. }
                        | Node::Int64Lit { .. }
                        | Node::Float64Lit { .. }
                        | Node::BoolLit { .. }
                        | Node::StringLit { .. } => p.decls.get(target).facts.contains(Facts::VAR),
                        _ => false,
                    }
                {
                    slots.insert(target);
                }
            }
        }
        let mut captures = handlers::captures(p, module, generator);
        handlers::generators(p, module, generator, &mut captures);
        let mut callers: HashMap<DeclId, Vec<DeclId>> = HashMap::new();
        let mut work = vec![];
        let mut access = HashMap::<DeclId, Access>::new();
        let mut test_calls = HashSet::new();
        let mut map_calls = HashSet::new();
        let mut list_calls = HashSet::new();
        let mut collection_users = HashSet::new();
        let mut maps = vec![];
        let mut host_methods = vec![];
        let mut scan = |decl, body, private_list: bool, private_map: bool| {
            let summary = access.entry(decl).or_default();
            walk(p, body, &mut |id| {
                if !captures.cells.is_empty() && captures.uses_state(p, id) {
                    summary.opaque = true;
                    collection_users.insert(decl);
                }
                match p.nodes.get(id) {
                    Node::GetModuleLet { target }
                        if slots.contains(&target)
                            || generator.imports.state_variables.contains(&target) =>
                    {
                        summary.reads.insert(target);
                        collection_users.insert(decl);
                    }
                    Node::SetModuleLet { target, .. } | Node::InitLet { target, .. }
                        if slots.contains(&target) =>
                    {
                        summary.writes.insert(target);
                        collection_users.insert(decl);
                    }
                    Node::GetField { field, .. } => {
                        summary.reads.insert(field);
                    }
                    Node::SetField { field, .. } => {
                        summary.writes.insert(field);
                    }
                    Node::New { .. } | Node::FunctionLiteral { .. } | Node::CallValue { .. } => {
                        summary.opaque = true
                    }
                    _ => {}
                }
                if let Some(target) = called(p.nodes.get(id)) {
                    if let Some(imported) = generator.imports.state_functions.get(&target) {
                        summary.reads.extend(&imported.reads);
                        summary.writes.extend(&imported.writes);
                    }
                    if !private_map && generator.map_state_call(id, target) {
                        map_calls.insert(id);
                        collection_users.insert(decl);
                    }
                    // Listed methods share their declaration between lists
                    // and builders. Only the latter require state.
                    if !private_list && generator.list_state_call(id, target) {
                        list_calls.insert(id);
                        collection_users.insert(decl);
                    }
                    if !private_list
                        && let Node::CallMethod { args, .. } = p.nodes.get(id)
                        && let Some(callback) = p.nodes.list(args).last()
                        && let Node::FunctionLiteral { decl, body, .. } = p.nodes.get(*callback)
                    {
                        match generator.qname(target).as_str() {
                            "core.type Listed.map()" | "core.type Listed.join()" => {
                                maps.push((id, decl, body, false))
                            }
                            "core.type Mapped.forEach()" | "core.type Mapped.toListWith()" => {
                                maps.push((id, decl, body, true))
                            }
                            _ => {}
                        }
                    }
                    if test_op(p, target).is_some() {
                        test_calls.insert(target);
                    }
                    callers.entry(target).or_default().push(decl);
                }
            });
        };
        scan(DeclId::NONE, module.init, false, false);
        for item in module.all_items().chain(module.tests.iter().copied()) {
            walk(p, item, &mut |id| match p.nodes.get(id) {
                Node::Test { decl, body, .. } => {
                    work.push(decl);
                    scan(decl, body, false, false);
                }
                Node::Function { decl, body, params } => {
                    let private = generator.pair_store(params, body)
                        || generator
                            .private_list_snapshot(p.nodes.kids(body))
                            .is_some();
                    scan(
                        decl,
                        body,
                        private,
                        generator.map_update(params, body).is_some(),
                    )
                }
                Node::AbstractMethod { decl, .. } | Node::Method { decl, .. }
                    if temper_tmpl::host::uses_host(
                        p,
                        p.decls.get(decl).owner,
                        &[crate::BACKEND.name],
                    ) =>
                {
                    host_methods.push(decl);
                }
                Node::Method { decl, body, .. } => scan(decl, body, false, false),
                Node::Field { decl } if p.decls.get(decl).facts.contains(Facts::VAR) => {
                    work.push(decl)
                }
                _ => {}
            });
        }
        // A virtual call may reach any implementation. Propagate
        // reads, writes and the heap convention through the same call graph.
        for item in module.all_items() {
            let Node::Interface { decl, members } = p.nodes.get(item) else {
                continue;
            };
            for &entry in p.nodes.list(members) {
                let (Node::AbstractMethod { decl: method, .. } | Node::Method { decl: method, .. }) =
                    p.nodes.get(entry)
                else {
                    continue;
                };
                let summary = access.entry(method).or_default();
                summary.opaque = true;
                for class in module.all_items() {
                    if let Node::Class {
                        decl: owner,
                        members,
                    } = p.nodes.get(class)
                        && ancestors(p, owner).contains(&decl)
                        && let Some(target) = implementation(p, owner, members, method)
                    {
                        if p.decls.get(target).kind == DeclKind::Field {
                            if p.decls.get(method).kind == DeclKind::Setter {
                                summary.writes.insert(target);
                            } else {
                                summary.reads.insert(target);
                            }
                        }
                        callers.entry(target).or_default().push(method);
                    }
                }
            }
        }
        work.extend(callers.keys().copied().filter(|&target| {
            matches!(
                generator.qname(target).as_str(),
                "core.type SafeGenerator.nextSafe()"
                    | "core.async()"
                    | "std/net.type NetRequest.constructor()"
                    | "std/net.type NetRequest.post()"
                    | "std/net.type NetRequest.send()"
                    | "std/net.getIfNoneMatch()"
                    | "std/net.postIfMatch()"
                    | "core.awakeUpon()"
                    | "core.getPromiseResultSync()"
                    | "core.type PromiseBuilder.constructor()"
                    | "core.type PromiseBuilder.complete()"
                    | "core.type PromiseBuilder.breakPromise()"
            )
        }));
        work.extend(test_calls);
        // Propagate field dependencies and non-repeatable calls, including
        // through recursive call cycles. Builtins without bodies include IO.
        let mut pending: Vec<_> = access.keys().copied().collect();
        for (&target, users) in &callers {
            if !access.contains_key(&target) && p.decls.get(target).kind != DeclKind::Field {
                for user in users {
                    access.get_mut(user).unwrap().opaque = true;
                }
            }
        }
        while let Some(target) = pending.pop() {
            let Some(users) = callers.get(&target) else {
                continue;
            };
            let source = access.remove(&target).unwrap();
            for user in users {
                if *user == target {
                    continue;
                }
                let dest = access.get_mut(user).unwrap();
                let size = |a: &Access| (a.reads.len(), a.writes.len(), a.opaque);
                let old = size(dest);
                dest.reads.extend(&source.reads);
                dest.writes.extend(&source.writes);
                dest.opaque |= source.opaque;
                if old != size(dest) {
                    pending.push(*user);
                }
            }
            access.insert(target, source);
        }
        // Constructors allocate an entry even if no field has an initializer.
        let owners: HashSet<_> = work.iter().map(|&field| p.decls.get(field).owner).collect();
        work.extend(p.decls.ids().filter(|&id| {
            let d = p.decls.get(id);
            d.kind == DeclKind::Constructor && owners.contains(&d.owner)
        }));
        // Host methods have no analyzable body, so callers already mark
        // them opaque. Give every method on a mutable host the same ABI.
        work.extend(
            host_methods
                .into_iter()
                .filter(|&id| owners.contains(&p.decls.get(id).owner)),
        );
        // Builder operations read or write an entry in the caller's heap.
        // As external calls they also prevent reuse across mutations.
        work.extend(callers.keys().copied().filter(|&target| {
            matches!(
                generator.qname(target).as_str(),
                "std/json.parseJsonToProducer()"
                    | "std/json.type JsonAdapter.encodeToJson()"
                    | "std/temporal.type Date.encodeToJson()"
                    | "std/json.type OrNullJsonAdapter.encodeToJson()"
            ) || generator
                .qnames
                .get(p.decls.get(target).owner)
                .is_some_and(|name| {
                    matches!(
                        name.to_string().as_str(),
                        "std/json.type JsonTextProducer"
                            | "std/json.type JsonProducer"
                            | "std/json.type JsonSyntaxTreeProducer"
                            | "core.type StringBuilder"
                            | "core.type Deque"
                            | "core.type DenseBitVector"
                    )
                })
        }));
        // Propagate imported function effects through wrappers at every level.
        // Only an initializer that observes an earlier owner's state needs
        // the accumulated map as an argument. The root constructs it.
        work.extend(generator.imports.state_functions.keys().copied());
        let imports_at_startup =
            !module.path.is_empty() && access[&DeclId::NONE].uses_imports(generator.imports);
        let starts_dependencies = module.path.is_empty()
            && (!generator.imports.state_modules.is_empty()
                || !generator.imports.sibling_keys.is_empty());
        if starts_dependencies || imports_at_startup {
            work.push(DeclId::NONE);
        }
        work.extend(collection_users);
        // Mutable handles always need a key. An identity check
        // through any ancestor also observes the concrete instance.
        let mut effects = Self {
            slots,
            public_state: public_state || starts_dependencies || imports_at_startup,
            imports_at_startup,
            identity: owners,
            map_calls,
            list_calls,
            access,
            ..captures
        };
        for item in module.all_items() {
            if let Node::Class { decl, .. } = p.nodes.get(item)
                && (identity.unknown
                    || identity.compared.contains(&decl)
                    || ancestors(p, decl)
                        .iter()
                        .any(|d| identity.compared.contains(d)))
            {
                effects.identity.insert(decl);
            }
        }
        let mut propagate = |effects: &mut Self, mut pending: Vec<DeclId>| {
            while let Some(target) = pending.pop() {
                if effects.threaded.insert(target) {
                    pending.extend(callers.remove(&target).unwrap_or_default());
                }
            }
        };
        propagate(&mut effects, work);
        // Callback bodies can reach mutable fields through ordinary methods.
        // Resolve those first, then propagate the invocation convention.
        let users = handlers::private_callbacks(generator, module, &mut effects);
        propagate(&mut effects, users);
        // The enclosing scan already includes effects in the callback body.
        // Decide the callback ABI after transitive callees have been resolved.
        // A stateful receiver alone does not make the callback stateful.
        for (call, callback, body, keyed) in maps {
            let mut stateful = false;
            walk(p, body, &mut |id| {
                stateful |= effects.uses_state(p, id);
            });
            if stateful {
                effects.threaded.insert(callback);
                if keyed {
                    effects.map_calls.insert(call);
                } else {
                    effects.list_calls.insert(call);
                }
            }
        }
        handlers::analyze(p, module, generator, &mut effects);
        effects.immutable_params = proof.immutable_params;
        effects
    }

    pub fn uses_state(&self, p: &Program, id: temper_tmpl::NodeId) -> bool {
        matches!(p.nodes.get(id), Node::GetModuleLet {target} | Node::SetModuleLet {target,..} | Node::InitLet {target,..} if self.slots.contains(&target))
            || self.map_calls.contains(&id)
            || self.list_calls.contains(&id)
            || self.handler_calls.contains(&id)
            || matches!(p.nodes.get(id),Node::Local{local}|Node::Let{local,..}|Node::Assign{local,..} if self.cells.contains(&local))
            || called(p.nodes.get(id)).is_some_and(|d| self.needs(d))
    }

    pub fn access(&self, decl: DeclId) -> Option<&Access> {
        self.access.get(&decl)
    }

    pub fn needs_identity(&self, class: DeclId) -> bool {
        self.identity.contains(&class)
    }

    pub fn needs(&self, decl: DeclId) -> bool {
        self.threaded.contains(&decl)
    }
}
