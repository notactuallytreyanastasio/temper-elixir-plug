//! Snapshot scalar dependency exports before reachability removes their
//! private helpers. Commit a plan only if the whole initializer is pure.
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};
use temper_tmpl::{
    Builder, DeclId, Facts, Module, Node, NodeId, Program, QNames, analysis::module_refs,
};

#[derive(Clone)]
enum Value {
    Int(i32),
    Literal(NodeId),
    List(Rc<[Value]>),
}

struct Eval<'a> {
    p: &'a Program,
    names: &'a QNames,
    helpers: HashMap<DeclId, NodeId>,
    values: HashMap<DeclId, Value>,
    fuel: usize,
}

impl Eval<'_> {
    fn expr(&mut self, id: NodeId, depth: usize) -> Option<Value> {
        self.fuel = self.fuel.checked_sub(1)?;
        let next = depth.checked_sub(1)?;
        let n = &self.p.nodes;
        match n.get(id) {
            Node::Int32Lit { value } => Some(Value::Int(value)),
            Node::BoolLit { .. }
            | Node::StringLit { .. }
            | Node::Int64Lit { .. }
            | Node::Float64Lit { .. } => Some(Value::Literal(id)),
            Node::GetModuleLet { target } => self.values.get(&target).cloned(),
            Node::Op { op, args, .. } => {
                let [a, b] = n.list(args) else { return None };
                let Value::Int(a) = self.expr(*a, next)? else {
                    return None;
                };
                let Value::Int(b) = self.expr(*b, next)? else {
                    return None;
                };
                Some(Value::Int(match op.info()?.name {
                    "Int32.add" => a.wrapping_add(b),
                    "Int32.sub" => a.wrapping_sub(b),
                    "Int32.mul" => a.wrapping_mul(b),
                    _ => return None,
                }))
            }
            Node::ListLit { items } => {
                // Even an unselected element could fail or have effects.
                let items = n
                    .list(items)
                    .iter()
                    .map(|&i| self.expr(i, next))
                    .collect::<Option<Vec<_>>>()?;
                Some(Value::List(items.into()))
            }
            Node::CallMethod {
                method,
                receiver,
                args,
                ..
            } if matches!(
                self.names.get(method)?.to_string().as_str(),
                "core.type List.get()" | "core.type Listed.get()"
            ) =>
            {
                let [index] = n.list(args) else { return None };
                let Value::List(items) = self.expr(receiver, next)? else {
                    return None;
                };
                let Value::Int(i) = self.expr(*index, next)? else {
                    return None;
                };
                items.get(usize::try_from(i).ok()?).cloned()
            }
            Node::CallFunction { callee, args, .. } if n.list(args).is_empty() => {
                self.expr(*self.helpers.get(&callee)?, next)
            }
            _ => None,
        }
    }
}

struct Plan {
    init: NodeId,
    bindings: Vec<(NodeId, NodeId, Value)>,
}

fn plan(p: &Program, m: &Module, names: &QNames) -> Option<Plan> {
    let mut eval = Eval {
        p,
        names,
        helpers: HashMap::new(),
        values: HashMap::new(),
        fuel: 4096,
    };
    let mut slots = HashSet::new();
    for &item in &m.items {
        match p.nodes.get(item) {
            Node::ModuleLet { decl } if crate::imports::scalar(p.decls.get(decl).ty) => {
                slots.insert(decl);
            }
            Node::Function {
                decl, params, body, ..
            } => {
                if params.is_empty()
                    && !p.decls.get(decl).facts.contains(Facts::CONNECTED)
                    && let [stmt] = p.nodes.kids(body)
                    && let Node::Return { value: Some(value) } = p.nodes.get(*stmt)
                {
                    eval.helpers.insert(decl, value);
                }
            }
            _ => return None,
        }
    }
    let shared: HashSet<_> = m
        .roots()
        .filter(|&r| r != m.init)
        .flat_map(|r| module_refs(p, r))
        .collect();
    let mut bindings = vec![];
    for &stmt in p.nodes.kids(m.init) {
        match p.nodes.get(stmt) {
            Node::InitLet { target, value } if slots.remove(&target) => {
                let v = eval.expr(value, 64)?;
                if matches!(v, Value::List(_)) {
                    return None;
                }
                bindings.push((stmt, value, v.clone()));
                eval.values.insert(target, v);
            }
            Node::SetModuleLet { target, value }
                if eval.values.contains_key(&target) && !shared.contains(&target) =>
            {
                let facts = p.decls.get(target).facts;
                if !facts.contains(Facts::VAR)
                    || [Facts::EXPORTED, Facts::KEEP, Facts::KEEP_TEST]
                        .iter()
                        .any(|&f| facts.contains(f))
                {
                    return None;
                }
                let v = eval.expr(value, 64)?;
                eval.values.insert(target, v);
            }
            _ => return None,
        }
    }
    Some(Plan {
        init: m.init,
        bindings,
    })
}

pub fn lower(p: &Program) -> Option<Program> {
    if p.modules.len() < 2 {
        return None;
    }
    let names = QNames::derive(p);
    let mut builder = None;
    for m in &p.modules[..p.modules.len() - 1] {
        if p.nodes.kids(m.init).is_empty() {
            continue;
        }
        let Some(plan) = plan(p, m, &names) else {
            continue;
        };
        let b = builder.get_or_insert_with(|| Builder::from_program(p.clone()));
        let mut kept = vec![];
        for (stmt, rhs, v) in plan.bindings {
            kept.push(stmt);
            let literal = match v {
                Value::Int(i) => b.int32(i),
                Value::Literal(id) => id,
                Value::List(_) => unreachable!(),
            };
            b.replace_with(rhs, literal);
        }
        let block = b.block(&kept);
        b.replace_with(plan.init, block);
    }
    let mut b = builder?;
    b.renumber();
    Some(b.finish())
}

#[test]
fn folded_value_imports_validate() {
    use temper_be_testkit as kit;
    use temper_tmpl::{Profile, validate};
    kit::with_stack(|| {
        let cases = kit::functional_cases("elixir", &["imports/values"]);
        let case = cases.iter().find(|c| c.key == "imports-values").unwrap();
        let p = kit::program(case);
        let p = lower(&p).unwrap();
        let problems = validate(&p, &Profile::full());
        assert!(problems.is_empty(), "{problems:#?}");
        let m = &p.modules[0];
        assert!(
            p.nodes
                .kids(m.init)
                .iter()
                .all(|&id| matches!(p.nodes.get(id), Node::InitLet{value,..}
           if matches!(p.nodes.get(value),Node::Int32Lit{value:42})))
        );
    });
}

// Test constants can depend on immutable library literals even when the
// library initializer as a whole has effects. Never evaluate its calls.
pub fn test_int(p: &Program, m: &Module, names: &QNames, binding: DeclId) -> Option<i32> {
    let mut eval = Eval {
        p,
        names,
        helpers: HashMap::new(),
        values: HashMap::new(),
        fuel: 4096,
    };
    for block in std::iter::once(m.init).chain(m.test_init) {
        for &stmt in p.nodes.kids(block) {
            if let Node::InitLet { target, value } = p.nodes.get(stmt)
                && !p.decls.get(target).facts.contains(Facts::VAR)
                && let Some(Value::Int(i)) = eval.expr(value, 64)
            {
                if target == binding {
                    return Some(i);
                }
                eval.values.insert(target, Value::Int(i));
            }
        }
    }
    None
}
