//! Scalar replacement of local, single-field cells before state propagation.
//! A cell's identity is unobservable if every use is a field read, a known
//! update, or another immutable binding subject to the same restrictions.
use std::collections::{HashMap, HashSet};
use temper_tmpl::{Builder, DeclId, DeclKind, Facts, Node, NodeId, Program, analysis::walk};

#[derive(Default)]
struct Cells {
    // Constructor -> field, and mutator -> (field, operation on its value).
    constructors: HashMap<DeclId, DeclId>,
    updates: HashMap<DeclId, (DeclId, DeclId)>,
}

impl Cells {
    fn inspect(&mut self, p: &Program, member: NodeId) {
        use Node::*;
        let nodes = &p.nodes;
        let Method { decl, params, body } = nodes.get(member) else {
            return;
        };
        let ([param], [stmt]) = (nodes.list(params), nodes.kids(body)) else {
            return;
        };
        let Param { decl: arg } = nodes.get(*param) else {
            return;
        };
        let SetField {
            field,
            object,
            value,
        } = nodes.get(*stmt)
        else {
            return;
        };
        if !matches!(nodes.get(object), This {})
            || !p.decls.get(field).facts.contains(Facts::VAR)
            || p.decls.get(arg).facts.contains(Facts::OPTIONAL)
            || !p.decls.type_params(decl).is_empty()
        {
            return;
        }
        let is_arg = |id| matches!(nodes.get(id), Local { local } if local == arg);
        if p.decls.get(decl).kind == DeclKind::Constructor {
            // new Cell(x) only initializes this.field = x.
            if is_arg(value) {
                self.constructors.insert(decl, field);
            }
            return;
        }
        // Only inline this.field = this.field.operation(arg). The new
        // receiver and argument are each evaluated once, in source order.
        let CallMethod {
            method,
            receiver,
            args,
            type_args,
            may_bubble: false,
        } = nodes.get(value)
        else {
            return;
        };
        let GetField {
            field: read,
            object,
        } = nodes.get(receiver)
        else {
            return;
        };
        if read == field
            && matches!(nodes.get(object), This {})
            && p.types.args_of(type_args).is_empty()
            && matches!(nodes.list(args), [a] if is_arg(*a))
            && !p.decls.get(method).facts.contains(Facts::PRIVATE)
            && !p.decls.get(method).facts.contains(Facts::PROTECTED)
        {
            self.updates.insert(decl, (field, method));
        }
    }
}

enum Edit {
    Init(NodeId, NodeId),
    Alias(NodeId),
    Read(NodeId),
    Write(NodeId, NodeId),
    Update(NodeId, DeclId, NodeId),
}

struct Plan {
    local: DeclId,
    field: DeclId,
    edits: Vec<Edit>,
}

impl Plan {
    fn analyze(p: &Program, cells: &Cells, body: NodeId, stmt: NodeId) -> Option<Self> {
        use Node::*;
        let nodes = &p.nodes;
        let Let {
            local,
            init: Some(init),
        } = nodes.get(stmt)
        else {
            return None;
        };
        let New { ctor, args, .. } = nodes.get(init) else {
            return None;
        };
        let field = *cells.constructors.get(&ctor)?;
        let [value] = nodes.list(args) else {
            return None;
        };
        if p.decls.get(local).facts.contains(Facts::VAR) || matches!(nodes.get(*value), Omitted {})
        {
            return None;
        }
        let mut edits = vec![Edit::Init(stmt, *value)];
        let mut aliases = HashSet::from([local]);
        let mut allowed = HashSet::new();
        // Only top-level, straight-line statements can rebind the cell.
        for &id in nodes.kids(body) {
            let alias = |n| matches!(nodes.get(n), Local { local } if aliases.contains(&local));
            match nodes.get(id) {
                Let {
                    local: other,
                    init: Some(rhs),
                } if alias(rhs) && !p.decls.get(other).facts.contains(Facts::VAR) => {
                    aliases.insert(other);
                    allowed.insert(rhs);
                    edits.push(Edit::Alias(id));
                }
                SetField {
                    field: f,
                    object,
                    value,
                } if field == f && alias(object) => {
                    allowed.insert(object);
                    edits.push(Edit::Write(id, value));
                }
                ExprStatement { expr } => {
                    if let CallMethod {
                        receiver,
                        method,
                        args,
                        ..
                    } = nodes.get(expr)
                        && alias(receiver)
                        && let Some(&(f, op)) = cells.updates.get(&method)
                        && f == field
                        && let [arg] = nodes.list(args)
                        && !matches!(nodes.get(*arg), Omitted {})
                    {
                        allowed.insert(receiver);
                        edits.push(Edit::Update(id, op, *arg));
                    }
                }
                _ => {}
            }
        }
        // Check *all* uses, including those in arguments and return values.
        // A single unknown use (e.g. storing the handle) vetoes the plan.
        let mut uses = Vec::new();
        let mut safe = true;
        walk(p, body, &mut |id| match nodes.get(id) {
            GetField { field: f, object }
                if f == field
                    && matches!(nodes.get(object), Local { local } if aliases.contains(&local)) =>
            {
                allowed.insert(object);
                edits.push(Edit::Read(id));
            }
            Local { local } if aliases.contains(&local) => uses.push(id),
            Assign { local, .. } if aliases.contains(&local) => safe = false,
            // An assertion's lazy diagnostic often captures only the
            // compared primitives. Block replacement if the cell escapes.
            FunctionLiteral { decl, .. }
                if p.decls.captures(decl).iter().any(|d| aliases.contains(d)) =>
            {
                safe = false
            }
            _ => {}
        });
        (safe && uses.len() == allowed.len() && uses.iter().all(|id| allowed.contains(id)))
            .then_some(Self {
                local,
                field,
                edits,
            })
    }

    fn apply(self, b: &mut Builder) {
        let local = self.local;
        b.set_decl_type(local, b.program().decls.get(self.field).ty);
        b.add_facts(local, Facts::VAR);
        for edit in self.edits {
            let (id, replacement) = match edit {
                Edit::Init(id, arg) => (id, b.let_stmt(local, Some(arg))),
                Edit::Alias(id) => (id, b.block(&[])),
                Edit::Read(id) => (id, b.local(local)),
                Edit::Write(id, rhs) => (id, b.assign(local, rhs)),
                Edit::Update(id, op, arg) => {
                    let receiver = b.local(local);
                    let call = b.call_method(op, receiver, &[arg]);
                    (id, b.assign(local, call))
                }
            };
            b.replace_with(id, replacement);
        }
    }
}

pub fn lower(p: Program) -> Program {
    let [module] = p.modules.as_slice() else {
        return p;
    };
    let mut cells = Cells::default();
    for &item in &module.items {
        if let Node::Class { decl, members } = p.nodes.get(item)
            && p.decls.type_params(decl).is_empty()
            && p.nodes
                .list(members)
                .iter()
                .filter(|&&m| matches!(p.nodes.get(m), Node::Field { .. }))
                .count()
                == 1
        {
            for &member in p.nodes.list(members) {
                cells.inspect(&p, member);
            }
        }
    }
    let mut plans = vec![];
    for item in module.all_items().chain(module.tests.iter().copied()) {
        if let Node::Function { body, .. } | Node::Test { body, .. } = p.nodes.get(item) {
            for &stmt in p.nodes.kids(body) {
                if let Some(plan) = Plan::analyze(&p, &cells, body, stmt) {
                    plans.push(plan);
                }
            }
        }
    }
    if plans.is_empty() {
        return p;
    }
    let mut b = Builder::from_program(p);
    for plan in plans {
        plan.apply(&mut b);
    }
    b.renumber();
    b.finish()
}
