//! Parameters' defaults in [`to_tmpl`](super) (notes/tmpl/nodes.md,
//! "Parameters' defaults"). A parameter with a default is optional and
//! typed `T?`, since null means its default, as in Kotlin Temper; its
//! function's body starts with `let x = coalesce(x', default)` for it, in
//! parameter order, and the body reads that local. A call leaves out a
//! trailing optional parameter as `Omitted`, and passes a value of `T` as
//! `T?`.

use super::{Translator, Tx};
use crate::core;
use temper_syntax::tree::NodeId as FNode;
use temper_tmpl::{DeclId, DeclKind, NodeId, TypeId};

impl Translator<'_> {
    /// A parameter's default, if it has one.
    pub(super) fn param_default(&self, p: FNode) -> Option<FNode> {
        core::let_parts(&self.s.library.tree, p).2
    }

    /// The defaults of `params` (each a parameter's `Let`, its
    /// declaration, and the type the body reads it as), as the `let`s a
    /// body starts with, in order. Each default sees the parameters
    /// before it with their defaults applied, so the body's reads, and
    /// later defaults', go to its local from here on.
    pub(super) fn defaults(
        &mut self,
        params: &[(FNode, DeclId, TypeId)],
        out: &mut Vec<NodeId>,
    ) -> Tx<()> {
        for &(p, param, ty) in params {
            let Some(default) = self.param_default(p) else {
                continue;
            };
            let value = self.expr(default)?;
            let value = self.fit(value, ty);
            let read = self.b.local(param);
            let read = self.made(read, p);
            let init = self.b.coalesce(read, value);
            let init = self.made(init, p);
            let name = self.b.program().name(param).to_string();
            let local = self.b.declare(DeclKind::Local, &name, self.owner, ty);
            self.decl_spans(local, p);
            self.decls.insert(p, local);
            let stmt = self.b.let_stmt(local, Some(init));
            out.push(self.made(stmt, p));
        }
        Ok(())
    }

    /// The type a body reads a parameter with a default as: its declared
    /// type (or its default's), which its signature makes nullable.
    pub(super) fn default_ty(&mut self, p: FNode) -> Tx<TypeId> {
        self.decl_ty(p)
    }

    /// Fit actuals to their instantiated parameters. Blocks moving earlier
    /// were reordered in call(). A block moving later is still last, so
    /// insert omissions before it as well as after it. Only constructors
    /// count the class itself in the runtime position recorded by typing.
    pub(super) fn signature_args(
        &mut self,
        params: &[TypeId],
        optional: &[bool],
        args: &[FNode],
        at: FNode,
        constructor: bool,
    ) -> Tx<Vec<NodeId>> {
        let gap = self
            .s
            .typing
            .trailing_blocks
            .get(&at)
            .and_then(|i| i.checked_sub(usize::from(constructor)))
            .filter(|&i| i >= args.len());
        if args.len() > params.len() || gap.is_some_and(|i| i >= params.len() || args.is_empty()) {
            return self.not_yet(at, "an argument too many");
        }
        let prefix = args.len() - usize::from(gap.is_some());
        let mut values = Vec::with_capacity(params.len());
        for (i, &ty) in params.iter().enumerate() {
            let arg = if gap == Some(i) {
                args.last()
            } else {
                args[..prefix].get(i)
            };
            if let Some(&arg) = arg {
                let value = self.expr(arg)?;
                values.push(self.fit(value, ty));
            } else if optional.get(i) == Some(&true) {
                let omitted = self.b.omitted(ty);
                values.push(self.made(omitted, at));
            } else {
                return self.not_yet(at, "an argument left out");
            }
        }
        Ok(values)
    }

    pub(super) fn declared_args(
        &mut self,
        callee: DeclId,
        receiver: Option<NodeId>,
        type_args: &[TypeId],
        args: &[FNode],
        at: FNode,
    ) -> Tx<Vec<NodeId>> {
        let Some(sig) = self.b.program().signature(callee) else {
            return self.not_yet(at, "a call without a signature");
        };
        let (params, optional) = (sig.params.to_vec(), sig.optional.to_vec());
        let constructor = self.b.program().decls.get(callee).kind == DeclKind::Constructor;
        let receiver = receiver.map(|r| self.b.program().nodes.ty(r));
        let (from, to) =
            temper_tmpl::analysis::bindings(self.b.program(), callee, receiver, type_args);
        let params: Vec<TypeId> = (params.into_iter())
            .map(|p| self.b.program_mut().types.substitute(p, &from, &to))
            .collect();
        self.signature_args(&params, &optional, args, at, constructor)
    }
}
