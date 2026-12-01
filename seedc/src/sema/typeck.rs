//! Type checking (CP5).
//!
//! A deliberately small, *gradual* checker for the subset the back end
//! supports:
//!
//!   * concrete types — `Int`, `Float`, `Bool`, `Str`, `Unit` — must agree;
//!   * `Dyn` is the type of values whose type the language does not track yet
//!     (results of `perform`, `infer`, `think`, `ask`, `spawn`, unknown
//!     annotations such as structs); it is compatible with everything, so it
//!     never causes a false error but also never proves anything;
//!   * `Never` is the type of `return`/`break`/`continue` and of `loop {}`
//!     without a `break`; it is compatible with everything;
//!   * all integer widths collapse to `Int` and both float widths to `Float`
//!     (width checking is future work); there are **no implicit conversions**.
//!
//! The checker reports the first mismatch it finds. It replaces the earlier
//! dormant unification engine, which nothing called.

use super::TypeError;
use crate::ast::*;
use miette::SourceSpan;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ty {
    Unit,
    Bool,
    Int,
    Float,
    Str,
    Dyn,
    Never,
}

impl Ty {
    fn name(self) -> &'static str {
        match self {
            Ty::Unit => "unit",
            Ty::Bool => "bool",
            Ty::Int => "integer",
            Ty::Float => "float",
            Ty::Str => "string",
            Ty::Dyn => "dynamic",
            Ty::Never => "never",
        }
    }
}

fn from_annotation(ty: &Type) -> Ty {
    match ty {
        Type::Primitive(p) => match p {
            PrimitiveType::Bool => Ty::Bool,
            PrimitiveType::F32 | PrimitiveType::F64 => Ty::Float,
            PrimitiveType::String => Ty::Str,
            // `char` literals lower to their code point.
            _ => Ty::Int,
        },
        Type::Tuple(items) if items.is_empty() => Ty::Unit,
        // Structs, tuples, generics, effects, ...: not tracked yet.
        _ => Ty::Dyn,
    }
}

struct Sig {
    params: Vec<Ty>,
    ret: Ty,
}

struct Checker {
    sigs: HashMap<String, Sig>,
    scopes: Vec<HashMap<String, Ty>>,
    ret: Ty,
    /// One entry per enclosing loop: the join of its `break` value types.
    loops: Vec<Option<Ty>>,
    errors: Vec<TypeError>,
}

impl Checker {
    fn new() -> Self {
        Self {
            sigs: HashMap::new(),
            scopes: Vec::new(),
            ret: Ty::Unit,
            loops: Vec::new(),
            errors: Vec::new(),
        }
    }

    // ── diagnostics ──

    fn mismatch(&mut self, expected: Ty, found: Ty, span: SourceSpan) {
        self.errors.push(TypeError::Mismatch {
            expected: expected.name().into(),
            found: found.name().into(),
            span,
            found_span: None,
        });
    }

    fn expect(&mut self, expected: Ty, found: Ty, span: SourceSpan) {
        let ok = expected == found
            || matches!(expected, Ty::Dyn | Ty::Never)
            || matches!(found, Ty::Dyn | Ty::Never);
        if !ok {
            self.mismatch(expected, found, span);
        }
    }

    /// The type of two alternatives (`if`/`else` branches, `match` arms).
    fn join(&mut self, a: Ty, b: Ty, span: SourceSpan) -> Ty {
        match (a, b) {
            (Ty::Never, x) | (x, Ty::Never) => x,
            (Ty::Dyn, _) | (_, Ty::Dyn) => Ty::Dyn,
            (x, y) if x == y => x,
            (x, y) => {
                self.mismatch(x, y, span);
                x
            }
        }
    }

    // ── scopes ──

    fn bind(&mut self, name: &str, ty: Ty) {
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<Ty> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    // ── program ──

    fn check_program(&mut self, program: &Program) {
        for item in &program.items {
            match item {
                TopLevelItem::Fn(f) => self.declare(&f.name.name, f),
                TopLevelItem::Agent(a) => {
                    for m in &a.members {
                        if let AgentMember::Method(f) = m {
                            self.declare(&format!("{}::{}", a.name.name, f.name.name), f);
                        }
                    }
                }
                _ => {}
            }
        }
        for item in &program.items {
            match item {
                TopLevelItem::Fn(f) => self.check_fn(f),
                TopLevelItem::Agent(a) => {
                    for m in &a.members {
                        if let AgentMember::Method(f) = m {
                            self.check_fn(f);
                        }
                    }
                }
                TopLevelItem::Expression(e) => {
                    self.scopes = vec![HashMap::new()];
                    self.ret = Ty::Dyn;
                    self.ty(e);
                }
                _ => {}
            }
        }
    }

    fn declare(&mut self, name: &str, f: &FnDecl) {
        let params = f.params.iter().map(|p| from_annotation(&p.ty)).collect();
        let ret = f.return_ty.as_ref().map_or(Ty::Unit, from_annotation);
        self.sigs.insert(name.to_string(), Sig { params, ret });
    }

    fn check_fn(&mut self, f: &FnDecl) {
        self.scopes = vec![HashMap::new()];
        self.loops.clear();
        self.ret = f.return_ty.as_ref().map_or(Ty::Unit, from_annotation);
        for p in &f.params {
            self.bind(&p.name.name, from_annotation(&p.ty));
        }
        if let Some(body) = &f.body {
            let got = self.block(body);
            self.expect(self.ret, got, f.span);
        }
    }

    // ── blocks and statements ──

    fn block(&mut self, b: &BlockExpr) -> Ty {
        self.scopes.push(HashMap::new());
        let mut diverges = false;
        for s in &b.stmts {
            diverges |= self.stmt(s);
        }
        let t = match &b.last {
            Some(e) => self.ty(e),
            None if diverges => Ty::Never,
            None => Ty::Unit,
        };
        self.scopes.pop();
        t
    }

    /// Returns true if the statement unconditionally diverges.
    fn stmt(&mut self, s: &Stmt) -> bool {
        match s {
            Stmt::Let(l) => {
                self.let_stmt(l);
                false
            }
            Stmt::Expr(e) => self.ty(e) == Ty::Never,
            Stmt::Return(r) => {
                let t = match &r.expr {
                    Some(e) => self.ty(e),
                    None => Ty::Unit,
                };
                self.expect(self.ret, t, r.span);
                true
            }
            Stmt::Break(b) => {
                let t = match &b.expr {
                    Some(e) => self.ty(e),
                    None => Ty::Unit,
                };
                self.note_break(t, b.span);
                true
            }
            Stmt::Continue(_) => true,
            Stmt::Item(TopLevelItem::Expression(e)) => self.ty(e) == Ty::Never,
            Stmt::Item(_) => false,
        }
    }

    fn note_break(&mut self, t: Ty, span: SourceSpan) {
        if let Some(slot) = self.loops.last().copied() {
            let joined = match slot {
                None => t,
                Some(prev) => self.join(prev, t, span),
            };
            if let Some(last) = self.loops.last_mut() {
                *last = Some(joined);
            }
        }
    }

    fn let_stmt(&mut self, l: &LetStmt) {
        let init = self.ty(&l.init);
        let ty = match &l.ty {
            Some(ann) => {
                let a = from_annotation(ann);
                self.expect(a, init, l.span);
                a
            }
            None => init,
        };
        if let PatternKind::Binding(id, None) = &l.pattern.kind {
            self.bind(&id.name, ty);
        } else {
            self.bind_dyn(&l.pattern);
        }
    }

    fn bind_dyn(&mut self, pat: &Pattern) {
        match &pat.kind {
            PatternKind::Binding(id, sub) => {
                self.bind(&id.name, Ty::Dyn);
                if let Some(p) = sub {
                    self.bind_dyn(p);
                }
            }
            PatternKind::Tuple(ps) | PatternKind::Or(ps) => {
                ps.iter().for_each(|p| self.bind_dyn(p))
            }
            PatternKind::Struct(_, fs) => fs.iter().for_each(|(_, p)| self.bind_dyn(p)),
            PatternKind::EnumVariant(_, _, Some(ps)) => ps.iter().for_each(|p| self.bind_dyn(p)),
            _ => {}
        }
    }

    // ── expressions ──

    fn lit(l: &Literal) -> Ty {
        match l {
            Literal::Int(..) | Literal::Char(_) => Ty::Int,
            Literal::Float(_) => Ty::Float,
            Literal::String(_) | Literal::RawString(_) => Ty::Str,
            Literal::Bool(_) => Ty::Bool,
            Literal::Null => Ty::Dyn,
        }
    }

    fn numeric(&mut self, a: Ty, b: Ty, span: SourceSpan, allow_str: bool) -> Ty {
        match (a, b) {
            (Ty::Int, Ty::Int) => Ty::Int,
            (Ty::Float, Ty::Float) => Ty::Float,
            (Ty::Str, Ty::Str) if allow_str => Ty::Str,
            (Ty::Dyn, _) | (_, Ty::Dyn) => Ty::Dyn,
            (Ty::Never, x) | (x, Ty::Never) => x,
            (x, y) => {
                self.mismatch(x, y, span);
                x
            }
        }
    }

    fn ty(&mut self, e: &Expr) -> Ty {
        let span = e.span;
        match &e.kind {
            ExprKind::Lit(l) => Self::lit(l),
            ExprKind::Ident(id) => self.lookup(&id.name).unwrap_or(Ty::Dyn),

            ExprKind::Binary(op, l, r) => {
                let (a, b) = (self.ty(l), self.ty(r));
                match op {
                    BinaryOp::Add => self.numeric(a, b, span, true),
                    BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                        self.numeric(a, b, span, false)
                    }
                    BinaryOp::BitAnd
                    | BinaryOp::BitOr
                    | BinaryOp::BitXor
                    | BinaryOp::Shl
                    | BinaryOp::Shr => {
                        self.expect(Ty::Int, a, l.span);
                        self.expect(Ty::Int, b, r.span);
                        Ty::Int
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        self.expect(Ty::Bool, a, l.span);
                        self.expect(Ty::Bool, b, r.span);
                        Ty::Bool
                    }
                    BinaryOp::Eq | BinaryOp::NotEq => {
                        self.join(a, b, span);
                        Ty::Bool
                    }
                    BinaryOp::Lt | BinaryOp::Gt | BinaryOp::LtEq | BinaryOp::GtEq => {
                        if !matches!(a, Ty::Dyn | Ty::Never | Ty::Int | Ty::Float | Ty::Str) {
                            self.mismatch(Ty::Int, a, l.span);
                        }
                        self.join(a, b, span);
                        Ty::Bool
                    }
                }
            }

            ExprKind::Unary(op, x) => {
                let t = self.ty(x);
                match op {
                    UnaryOp::Neg => {
                        if !matches!(t, Ty::Int | Ty::Float | Ty::Dyn | Ty::Never) {
                            self.mismatch(Ty::Int, t, x.span);
                        }
                        t
                    }
                    UnaryOp::Not => {
                        self.expect(Ty::Bool, t, x.span);
                        Ty::Bool
                    }
                    UnaryOp::BitNot => {
                        self.expect(Ty::Int, t, x.span);
                        Ty::Int
                    }
                    _ => Ty::Dyn,
                }
            }

            ExprKind::Call(callee, args) => {
                let arg_tys: Vec<Ty> = args.iter().map(|a| self.ty(a)).collect();
                let ExprKind::Ident(id) = &callee.kind else {
                    return Ty::Dyn;
                };
                if id.name == "print" && self.lookup("print").is_none() {
                    return Ty::Unit;
                }
                let Some(sig) = self.sigs.get(&id.name) else {
                    return Ty::Dyn;
                };
                let (params, ret) = (sig.params.clone(), sig.ret);
                for ((p, a), arg) in params.iter().zip(arg_tys).zip(args) {
                    self.expect(*p, a, arg.span);
                }
                ret
            }

            ExprKind::Block(b) => self.block(b),
            ExprKind::If(i) => self.if_expr(i),

            ExprKind::Match(m) => {
                let scrut = self.ty(&m.scrutinee);
                let mut result = Ty::Never;
                for arm in &m.arms {
                    self.scopes.push(HashMap::new());
                    match &arm.pattern.kind {
                        PatternKind::Lit(l) => {
                            let lt = Self::lit(l);
                            self.expect(scrut, lt, arm.span);
                        }
                        PatternKind::Binding(id, None) => self.bind(&id.name, scrut),
                        _ => self.bind_dyn(&arm.pattern),
                    }
                    if let Some(g) = &arm.guard {
                        let gt = self.ty(g);
                        self.expect(Ty::Bool, gt, g.span);
                    }
                    let bt = self.ty(&arm.body);
                    self.scopes.pop();
                    result = self.join(result, bt, arm.span);
                }
                result
            }

            ExprKind::Loop(l) => {
                self.loops.push(None);
                self.block(&l.body);
                match self.loops.pop().flatten() {
                    Some(t) => t,
                    None => Ty::Never,
                }
            }
            ExprKind::While(w) => {
                let c = self.ty(&w.cond);
                self.expect(Ty::Bool, c, w.cond.span);
                self.loops.push(None);
                self.block(&w.body);
                self.loops.pop();
                Ty::Unit
            }
            ExprKind::For(f) => {
                if let ExprKind::Range(a, _, b) = &f.iter.kind {
                    let (ta, tb) = (self.ty(a), self.ty(b));
                    self.expect(Ty::Int, ta, a.span);
                    self.expect(Ty::Int, tb, b.span);
                }
                self.scopes.push(HashMap::new());
                if let PatternKind::Binding(id, None) = &f.pattern.kind {
                    self.bind(&id.name, Ty::Int);
                }
                self.loops.push(None);
                self.block(&f.body);
                self.loops.pop();
                self.scopes.pop();
                Ty::Unit
            }

            ExprKind::Return(x) => {
                let t = match x {
                    Some(x) => self.ty(x),
                    None => Ty::Unit,
                };
                self.expect(self.ret, t, span);
                Ty::Never
            }
            ExprKind::Break(x) => {
                let t = match x {
                    Some(x) => self.ty(x),
                    None => Ty::Unit,
                };
                self.note_break(t, span);
                Ty::Never
            }
            ExprKind::Continue => Ty::Never,
            ExprKind::Let(l) => {
                self.let_stmt(l);
                Ty::Unit
            }

            ExprKind::Assignment(target, op, rhs) => {
                let tt = self.ty(target);
                let rt = self.ty(rhs);
                match op {
                    AssignOp::Eq => self.expect(tt, rt, span),
                    AssignOp::AndEq
                    | AssignOp::OrEq
                    | AssignOp::XorEq
                    | AssignOp::ShlEq
                    | AssignOp::ShrEq => {
                        self.expect(Ty::Int, tt, target.span);
                        self.expect(Ty::Int, rt, rhs.span);
                    }
                    AssignOp::PlusEq => {
                        self.numeric(tt, rt, span, true);
                    }
                    _ => {
                        self.numeric(tt, rt, span, false);
                    }
                }
                Ty::Unit
            }

            ExprKind::Discharge(scrutinee, arms) => {
                self.ty(scrutinee);
                let mut result = Ty::Never;
                for (_, body) in arms {
                    let bt = self.block(body);
                    result = self.join(result, bt, span);
                }
                result
            }
            ExprKind::Perform(_, args, _) => {
                for a in args {
                    self.ty(a);
                }
                Ty::Dyn
            }
            ExprKind::Ask(_, x)
            | ExprKind::Confident(x, _)
            | ExprKind::Think(_, x)
            | ExprKind::Observe(x)
            | ExprKind::Infer(x)
            | ExprKind::Spawn(x) => {
                self.ty(x);
                Ty::Dyn
            }
            ExprKind::Memo(_, x) | ExprKind::Await(x) => self.ty(x),

            // Forms the back end rejects anyway.
            _ => Ty::Dyn,
        }
    }

    fn if_expr(&mut self, i: &IfExpr) -> Ty {
        let c = self.ty(&i.cond);
        self.expect(Ty::Bool, c, i.cond.span);
        let then_t = self.block(&i.then_branch);
        match i.else_branch.as_deref() {
            None => Ty::Unit,
            Some(ElseBranch::Block(b)) => {
                let else_t = self.block(b);
                self.join(then_t, else_t, i.cond.span)
            }
            Some(ElseBranch::If(inner)) => {
                let else_t = self.if_expr(inner);
                self.join(then_t, else_t, i.cond.span)
            }
        }
    }
}

/// Type-check a resolved program; returns it unchanged if well-typed.
pub fn infer_types(program: Program) -> Result<Program, TypeError> {
    let mut c = Checker::new();
    c.check_program(&program);
    if c.errors.is_empty() {
        Ok(program)
    } else {
        Err(c.errors.remove(0))
    }
}
