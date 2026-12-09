use std::collections::{HashMap, HashSet};

use crate::common::{CompileError, FuncId, LocalId, Span, TypeId, TypeTable};
use crate::frontend::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, ForKind, Program, Stmt, TypeName, UnaryOp,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub functions: Vec<TypedFunction>,
    pub main_id: FuncId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedLocal {
    pub id: LocalId,
    pub name: String,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedFunction {
    pub id: FuncId,
    pub name: String,
    pub params: Vec<TypedLocal>,
    pub return_type: TypeId,
    pub locals: Vec<TypedLocal>,
    pub local_count: u32,
    pub body: TypedBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedBlock {
    pub stmts: Vec<TypedStmt>,
    pub tail: Option<Box<TypedExpr>>,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedForKind {
    Infinite,
    Cond(TypedExpr),
    Range {
        var: LocalId,
        start: TypedExpr,
        end: TypedExpr,
        inclusive: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedStmt {
    Init {
        local: LocalId,
        value: TypedExpr,
    },
    Assign {
        local: LocalId,
        value: TypedExpr,
    },
    For {
        kind: TypedForKind,
        body: TypedBlock,
    },
    Break,
    Cont,
    Ret(Option<TypedExpr>),
    Expr(TypedExpr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: TypeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedUnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedBinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedLogicalOp {
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedExprKind {
    IntLit(i128),
    FloatLit(u64),
    CharLit(u32),
    StrLit(String),
    BoolLit(bool),
    UnitLit,
    Local(LocalId),
    Call {
        callee: FuncId,
        args: Vec<TypedExpr>,
    },
    Cast {
        expr: Box<TypedExpr>,
        target: TypeId,
    },
    Unary {
        op: TypedUnaryOp,
        operand: Box<TypedExpr>,
    },
    Binary {
        op: TypedBinaryOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
    Logical {
        op: TypedLogicalOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
    Block(TypedBlock),
    If {
        condition: Box<TypedExpr>,
        then_branch: TypedBlock,
        else_branch: Option<Box<TypedExpr>>,
    },
}

const MAX_INFERENCE_DEPTH: usize = 64;

struct FuncSig {
    name: String,
    params: Vec<(String, TypeId)>,
    annotated_return: Option<TypeId>,
}

enum CheckState {
    Unchecked,
    InProgress,
    Checked(TypedFunction),
}

struct FnRecord {
    sig: FuncSig,
    state: CheckState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UntypedKind {
    Int,
    Float,
    None,
}

struct FunctionScope {
    locals: Vec<TypedLocal>,
    scopes: Vec<HashMap<String, LocalId>>,
    expected_return: Option<TypeId>,
    inferred_return: Option<TypeId>,
    loop_breaks: Vec<bool>,
    untyped_cache: HashMap<Span, UntypedKind>,
}

impl FunctionScope {
    fn new(expected_return: Option<TypeId>) -> Self {
        Self {
            locals: Vec::new(),
            scopes: Vec::new(),
            expected_return,
            inferred_return: None,
            loop_breaks: Vec::new(),
            untyped_cache: HashMap::new(),
        }
    }

    fn untyped_kind(&mut self, expr: &Expr) -> UntypedKind {
        if let Some(&cached) = self.untyped_cache.get(&expr.span) {
            return cached;
        }
        let kind = match &expr.kind {
            ExprKind::IntLit(_) => UntypedKind::Int,
            ExprKind::FloatLit(_) => UntypedKind::Float,
            ExprKind::Grouping(inner) => self.untyped_kind(inner),
            ExprKind::Unary {
                op: UnaryOp::Neg | UnaryOp::Pos,
                operand,
            } => self.untyped_kind(operand),
            ExprKind::Binary {
                op:
                    op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem),
                lhs,
                rhs,
            } => {
                let lk = self.untyped_kind(lhs);
                if lk == UntypedKind::None
                    || (lk == UntypedKind::Float && *op == BinaryOp::Rem)
                    || self.untyped_kind(rhs) != lk
                {
                    UntypedKind::None
                } else {
                    lk
                }
            }
            _ => UntypedKind::None,
        };
        self.untyped_cache.insert(expr.span, kind);
        kind
    }

    fn is_untyped_numeric(&mut self, expr: &Expr) -> bool {
        self.untyped_kind(expr) != UntypedKind::None
    }

    fn block_tail_is_untyped_numeric(&mut self, block: &Block) -> bool {
        block
            .tail
            .as_deref()
            .is_some_and(|tail| self.is_untyped_numeric(tail))
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define_local(
        &mut self,
        name: &str,
        ty: TypeId,
        span: Span,
    ) -> Result<LocalId, CompileError> {
        let current = self.scopes.last_mut().expect("active lexical scope");
        if current.contains_key(name) {
            return Err(CompileError::new(
                format!("duplicate variable `{name}` in the same scope"),
                span,
            ));
        }
        let id = LocalId::new(self.locals.len() as u32);
        self.locals.push(TypedLocal {
            id,
            name: name.to_string(),
            ty,
        });
        current.insert(name.to_string(), id);
        Ok(id)
    }

    fn resolve_local(&self, name: &str, span: Span) -> Result<(LocalId, TypeId), CompileError> {
        if let Some((id, ty)) = self.lookup_local(name) {
            return Ok((id, ty));
        }
        Err(CompileError::new(
            format!("undefined variable `{name}`"),
            span,
        ))
    }

    fn lookup_local(&self, name: &str) -> Option<(LocalId, TypeId)> {
        for scope in self.scopes.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Some((id, self.locals[id.index()].ty));
            }
        }
        None
    }
}

pub fn check(program: &Program) -> Result<TypedProgram, CompileError> {
    let mut checker = Checker::new(program);
    checker.check_program()
}

struct Checker<'a> {
    program: &'a Program,
    types: TypeTable,
    functions_by_name: HashMap<String, FuncId>,
    functions: Vec<FnRecord>,
    inference_depth: usize,
}

impl<'a> Checker<'a> {
    fn new(program: &'a Program) -> Self {
        Self {
            program,
            types: TypeTable::new(),
            functions_by_name: HashMap::new(),
            functions: Vec::new(),
            inference_depth: 0,
        }
    }

    fn check_program(&mut self) -> Result<TypedProgram, CompileError> {
        // Pass 1: register all top-level function signatures and validate parameter lists.
        for func in &self.program.functions {
            if self.types.lookup_primitive(&func.name).is_some() {
                return Err(CompileError::new(
                    format!(
                        "cannot define function with primitive type name `{}`",
                        func.name
                    ),
                    func.name_span,
                ));
            }
            if self.functions_by_name.contains_key(&func.name) {
                return Err(CompileError::new(
                    format!("duplicate function `{}`", func.name),
                    func.name_span,
                ));
            }
            if func.name == "main" && !func.params.is_empty() {
                return Err(CompileError::new(
                    "`main` function cannot take parameters",
                    func.params[0].span,
                ));
            }

            let mut seen_params = HashSet::new();
            let mut params = Vec::with_capacity(func.params.len());
            for param in &func.params {
                if !seen_params.insert(param.name.as_str()) {
                    return Err(CompileError::new(
                        format!(
                            "duplicate parameter `{}` in function `{}`",
                            param.name, func.name
                        ),
                        param.name_span,
                    ));
                }
                let param_ty = self.resolve_type(&param.ty)?;
                params.push((param.name.clone(), param_ty));
            }

            let annotated_return = match &func.return_type {
                Some(ty) => Some(self.resolve_type(ty)?),
                None => None,
            };

            let id = FuncId::new(self.functions.len() as u32);
            self.functions_by_name.insert(func.name.clone(), id);
            self.functions.push(FnRecord {
                sig: FuncSig {
                    name: func.name.clone(),
                    params,
                    annotated_return,
                },
                state: CheckState::Unchecked,
            });
        }

        let main_id = self
            .functions_by_name
            .get("main")
            .copied()
            .ok_or_else(|| CompileError::without_span("missing `main` function"))?;

        // Pass 2: check all function bodies (on-demand for inferred return types).
        for idx in 0..self.program.functions.len() {
            let id = FuncId::new(idx as u32);
            self.check_function(id, self.program.functions[idx].name_span)?;
        }

        let main_ret = match &self.functions[main_id.index()].state {
            CheckState::Checked(func) => func.return_type,
            _ => unreachable!("main checked"),
        };
        if main_ret != TypeId::INT {
            let main_fn = &self.program.functions[main_id.index()];
            let span = main_fn
                .return_type
                .as_ref()
                .map_or(main_fn.body.span, |ty| ty.span);
            return Err(CompileError::new(
                format!(
                    "`main` function must return `int`, got `{}`",
                    self.types.get(main_ret)
                ),
                span,
            ));
        }

        let functions = self
            .functions
            .drain(..)
            .map(|record| match record.state {
                CheckState::Checked(func) => func,
                _ => unreachable!("all functions checked"),
            })
            .collect();

        Ok(TypedProgram {
            types: std::mem::take(&mut self.types),
            functions,
            main_id,
        })
    }

    fn check_function(&mut self, id: FuncId, trigger_span: Span) -> Result<TypeId, CompileError> {
        let idx = id.index();
        match &self.functions[idx].state {
            CheckState::Checked(func) => return Ok(func.return_type),
            CheckState::InProgress => {
                if let Some(annotated) = self.functions[idx].sig.annotated_return {
                    return Ok(annotated);
                }
                let name = &self.functions[idx].sig.name;
                return Err(CompileError::new(
                    format!(
                        "cannot infer return type of recursive function `{name}`; add an explicit return type"
                    ),
                    self.program.functions[idx].name_span,
                ));
            }
            CheckState::Unchecked => {}
        }

        self.inference_depth += 1;
        if self.inference_depth > MAX_INFERENCE_DEPTH {
            self.inference_depth -= 1;
            return Err(CompileError::new(
                "function return type inference depth limit exceeded; add an explicit return type",
                trigger_span,
            ));
        }

        self.functions[idx].state = CheckState::InProgress;
        let result = self.check_function_body(id);
        self.inference_depth -= 1;
        result
    }

    fn check_function_body(&mut self, id: FuncId) -> Result<TypeId, CompileError> {
        let idx = id.index();
        let func = &self.program.functions[idx];
        let annotated_return = self.functions[idx].sig.annotated_return;
        let mut fn_scope = FunctionScope::new(annotated_return);
        fn_scope.push_scope();

        let param_count = self.functions[idx].sig.params.len();
        for p_idx in 0..param_count {
            let (name, ty) = self.functions[idx].sig.params[p_idx].clone();
            let span = func.params[p_idx].name_span;
            fn_scope.define_local(&name, ty, span)?;
        }

        let body =
            self.check_block_body(&mut fn_scope, &func.body, annotated_return, true, true)?;
        fn_scope.pop_scope();

        let return_type = match annotated_return {
            Some(expected) => {
                if body.ty != expected && body.ty != TypeId::NEVER {
                    return Err(CompileError::new(
                        format!(
                            "function `{}` expects return type `{}`, got `{}`",
                            func.name,
                            self.types.get(expected),
                            self.types.get(body.ty),
                        ),
                        func.body.span,
                    ));
                }
                expected
            }
            None => match (fn_scope.inferred_return, body.ty) {
                (Some(inferred), TypeId::NEVER) => inferred,
                (Some(inferred), body_ty) => {
                    self.expect_type(body_ty, inferred, func.body.span)?;
                    inferred
                }
                (None, TypeId::NEVER) => TypeId::UNIT,
                (None, body_ty) => body_ty,
            },
        };

        let mut all_locals = fn_scope.locals;
        let local_count = all_locals.len() as u32;
        let locals = all_locals.split_off(param_count);
        let params = all_locals;

        self.functions[idx].state = CheckState::Checked(TypedFunction {
            id,
            name: func.name.clone(),
            params,
            return_type,
            locals,
            local_count,
            body,
        });

        Ok(return_type)
    }

    fn resolve_return_type(&mut self, id: FuncId, call_span: Span) -> Result<TypeId, CompileError> {
        let idx = id.index();
        if let Some(annotated) = self.functions[idx].sig.annotated_return {
            return Ok(annotated);
        }
        match &self.functions[idx].state {
            CheckState::Checked(func) => Ok(func.return_type),
            CheckState::Unchecked => self.check_function(id, call_span),
            CheckState::InProgress => {
                let name = &self.functions[idx].sig.name;
                Err(CompileError::new(
                    format!(
                        "cannot infer return type of recursive function `{name}`; add an explicit return type"
                    ),
                    call_span,
                ))
            }
        }
    }

    fn resolve_type(&self, ty: &TypeName) -> Result<TypeId, CompileError> {
        self.types
            .lookup_primitive(&ty.name)
            .ok_or_else(|| CompileError::new(format!("unknown type `{}`", ty.name), ty.span))
    }

    fn check_block(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedBlock, CompileError> {
        fn_scope.push_scope();
        let result = self.check_block_body(fn_scope, block, expected, false, reachable);
        fn_scope.pop_scope();
        result
    }

    fn check_block_body(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
        expected: Option<TypeId>,
        is_fn_body: bool,
        reachable: bool,
    ) -> Result<TypedBlock, CompileError> {
        let mut stmts = Vec::with_capacity(block.stmts.len());
        let mut diverged = false;
        for stmt in &block.stmts {
            let (typed_stmt, stmt_diverges) =
                self.check_stmt(fn_scope, stmt, reachable && !diverged)?;
            if stmt_diverges {
                diverged = true;
            }
            stmts.push(typed_stmt);
        }
        let tail_expected = if is_fn_body {
            expected.or(fn_scope.inferred_return)
        } else {
            expected
        };
        let (tail, ty) = match &block.tail {
            Some(expr) => {
                let typed =
                    self.check_expr(fn_scope, expr, tail_expected, reachable && !diverged)?;
                let ty = if diverged { TypeId::NEVER } else { typed.ty };
                (Some(Box::new(typed)), ty)
            }
            None => (
                None,
                if diverged {
                    TypeId::NEVER
                } else {
                    TypeId::UNIT
                },
            ),
        };
        Ok(TypedBlock { stmts, tail, ty })
    }

    fn check_stmt(
        &mut self,
        fn_scope: &mut FunctionScope,
        stmt: &Stmt,
        reachable: bool,
    ) -> Result<(TypedStmt, bool), CompileError> {
        match stmt {
            Stmt::Let {
                name,
                name_span,
                ty,
                value,
                ..
            } => {
                let declared_ty = self.resolve_type(ty)?;
                // Evaluate initializer before introducing the binding so `let x: int = x`
                // resolves against outer scopes (or errors if undefined).
                let typed_value = self.check_expr(fn_scope, value, Some(declared_ty), reachable)?;
                self.expect_type(typed_value.ty, declared_ty, value.span)?;
                let diverges = typed_value.ty == TypeId::NEVER;
                let local = fn_scope.define_local(name, declared_ty, *name_span)?;
                Ok((
                    TypedStmt::Init {
                        local,
                        value: typed_value,
                    },
                    diverges,
                ))
            }
            Stmt::Assign {
                name,
                name_span,
                op,
                value,
                ..
            } => {
                let (local, local_ty) = fn_scope.resolve_local(name, *name_span)?;
                let typed_value = self.check_expr(fn_scope, value, Some(local_ty), reachable)?;
                let diverges = typed_value.ty == TypeId::NEVER;
                let final_value = match op {
                    AssignOp::Assign => {
                        self.expect_type(typed_value.ty, local_ty, value.span)?;
                        typed_value
                    }
                    AssignOp::Add
                    | AssignOp::Sub
                    | AssignOp::Mul
                    | AssignOp::Div
                    | AssignOp::Rem => {
                        let local_type = *self.types.get(local_ty);
                        if *op == AssignOp::Rem {
                            if !local_type.is_int() {
                                return Err(CompileError::new(
                                    format!(
                                        "operator `%` requires integer type, found `{local_type}`"
                                    ),
                                    *name_span,
                                ));
                            }
                        } else if !local_type.is_numeric() {
                            return Err(CompileError::new(
                                format!("expected numeric type, found `{local_type}`"),
                                *name_span,
                            ));
                        }
                        self.expect_type(typed_value.ty, local_ty, value.span)?;
                        let bin_op = match op {
                            AssignOp::Add => TypedBinaryOp::Add,
                            AssignOp::Sub => TypedBinaryOp::Sub,
                            AssignOp::Mul => TypedBinaryOp::Mul,
                            AssignOp::Div => TypedBinaryOp::Div,
                            AssignOp::Rem => TypedBinaryOp::Rem,
                            AssignOp::Assign => unreachable!(),
                        };
                        TypedExpr {
                            kind: TypedExprKind::Binary {
                                op: bin_op,
                                lhs: Box::new(TypedExpr {
                                    kind: TypedExprKind::Local(local),
                                    ty: local_ty,
                                }),
                                rhs: Box::new(typed_value),
                            },
                            ty: local_ty,
                        }
                    }
                };
                Ok((
                    TypedStmt::Assign {
                        local,
                        value: final_value,
                    },
                    diverges,
                ))
            }
            Stmt::For { kind, body, .. } => match kind {
                ForKind::Infinite => {
                    fn_scope.loop_breaks.push(false);
                    let typed_body = self.check_block(fn_scope, body, None, reachable)?;
                    let broke = fn_scope.loop_breaks.pop().expect("loop break frame");
                    Ok((
                        TypedStmt::For {
                            kind: TypedForKind::Infinite,
                            body: typed_body,
                        },
                        !broke,
                    ))
                }
                ForKind::Cond(cond) => {
                    let typed_cond =
                        self.check_expr(fn_scope, cond, Some(TypeId::BLN), reachable)?;
                    self.expect_type(typed_cond.ty, TypeId::BLN, cond.span)?;
                    let cond_diverges = typed_cond.ty == TypeId::NEVER;
                    fn_scope.loop_breaks.push(false);
                    let typed_body =
                        self.check_block(fn_scope, body, None, reachable && !cond_diverges)?;
                    let _ = fn_scope.loop_breaks.pop();
                    Ok((
                        TypedStmt::For {
                            kind: TypedForKind::Cond(typed_cond),
                            body: typed_body,
                        },
                        cond_diverges,
                    ))
                }
                ForKind::Range {
                    var,
                    var_span,
                    ty,
                    start,
                    end,
                    inclusive,
                } => {
                    let declared_ty = self.resolve_type(ty)?;
                    let declared_type = *self.types.get(declared_ty);
                    if !declared_type.is_int() {
                        return Err(CompileError::new(
                            format!(
                                "range loop variable must be an integer type, found `{declared_type}`"
                            ),
                            ty.span,
                        ));
                    }
                    // Check range bounds in the outer scope before binding the loop variable.
                    let typed_start =
                        self.check_expr(fn_scope, start, Some(declared_ty), reachable)?;
                    self.expect_type(typed_start.ty, declared_ty, start.span)?;
                    let start_diverges = typed_start.ty == TypeId::NEVER;
                    let typed_end = self.check_expr(
                        fn_scope,
                        end,
                        Some(declared_ty),
                        reachable && !start_diverges,
                    )?;
                    self.expect_type(typed_end.ty, declared_ty, end.span)?;
                    let bounds_diverge = start_diverges || typed_end.ty == TypeId::NEVER;

                    fn_scope.push_scope();
                    let var_local = fn_scope.define_local(var, declared_ty, *var_span)?;
                    fn_scope.loop_breaks.push(false);
                    let body_result = self.check_block_body(
                        fn_scope,
                        body,
                        None,
                        false,
                        reachable && !bounds_diverge,
                    );
                    let _ = fn_scope.loop_breaks.pop();
                    fn_scope.pop_scope();
                    let typed_body = body_result?;

                    Ok((
                        TypedStmt::For {
                            kind: TypedForKind::Range {
                                var: var_local,
                                start: typed_start,
                                end: typed_end,
                                inclusive: *inclusive,
                            },
                            body: typed_body,
                        },
                        bounds_diverge,
                    ))
                }
            },
            Stmt::Break { span } => {
                let Some(broke) = fn_scope.loop_breaks.last_mut() else {
                    return Err(CompileError::new("`break` outside of a loop", *span));
                };
                if reachable {
                    *broke = true;
                }
                Ok((TypedStmt::Break, true))
            }
            Stmt::Cont { span } => {
                if fn_scope.loop_breaks.is_empty() {
                    return Err(CompileError::new("`cont` outside of a loop", *span));
                }
                Ok((TypedStmt::Cont, true))
            }
            Stmt::Ret { value, span } => {
                let ret_hint = fn_scope.expected_return.or(fn_scope.inferred_return);
                let (typed_value, ret_ty, ret_span) = match value {
                    Some(expr) => {
                        let typed = self.check_expr(fn_scope, expr, ret_hint, reachable)?;
                        let ty = typed.ty;
                        (Some(typed), ty, expr.span)
                    }
                    None => (None, TypeId::UNIT, *span),
                };

                if let Some(expected) = fn_scope.expected_return {
                    self.expect_type(ret_ty, expected, ret_span)?;
                } else if let Some(inferred) = fn_scope.inferred_return {
                    self.expect_type(ret_ty, inferred, ret_span)?;
                } else if ret_ty != TypeId::NEVER {
                    fn_scope.inferred_return = Some(ret_ty);
                }

                Ok((TypedStmt::Ret(typed_value), true))
            }
            Stmt::Expr(expr) => {
                let typed = self.check_expr(fn_scope, expr, None, reachable)?;
                let diverges = typed.ty == TypeId::NEVER;
                Ok((TypedStmt::Expr(typed), diverges))
            }
        }
    }

    fn check_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match &expr.kind {
            ExprKind::IntLit(value) => self.check_int_literal(*value, false, expected, expr.span),
            ExprKind::FloatLit(text) => self.check_float_literal(text, false, expected, expr.span),
            ExprKind::CharLit(value) => Ok(TypedExpr {
                kind: TypedExprKind::CharLit(*value as u32),
                ty: TypeId::CHR,
            }),
            ExprKind::StrLit(value) => Ok(TypedExpr {
                kind: TypedExprKind::StrLit(value.clone()),
                ty: TypeId::STR,
            }),
            ExprKind::BoolLit(value) => Ok(TypedExpr {
                kind: TypedExprKind::BoolLit(*value),
                ty: TypeId::BLN,
            }),
            ExprKind::UnitLit => Ok(TypedExpr {
                kind: TypedExprKind::UnitLit,
                ty: TypeId::UNIT,
            }),
            ExprKind::Ident(name) => {
                let (id, ty) = fn_scope.resolve_local(name, expr.span)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Local(id),
                    ty,
                })
            }
            ExprKind::Call {
                callee,
                callee_span,
                args,
            } => {
                if fn_scope.lookup_local(callee).is_some() {
                    return Err(CompileError::new(
                        format!("cannot call local variable `{callee}` as a function"),
                        *callee_span,
                    ));
                }

                if let Some(target_ty) = self.types.lookup_primitive(callee)
                    && target_ty != TypeId::UNIT
                {
                    return self
                        .check_conversion(fn_scope, callee, target_ty, args, expr.span, reachable);
                }

                let callee_id = self.functions_by_name.get(callee).copied().ok_or_else(|| {
                    CompileError::new(format!("undefined function `{callee}`"), *callee_span)
                })?;

                let expected_param_types: Vec<TypeId> = self.functions[callee_id.index()]
                    .sig
                    .params
                    .iter()
                    .map(|(_, ty)| *ty)
                    .collect();

                if args.len() != expected_param_types.len() {
                    return Err(CompileError::new(
                        format!(
                            "function `{callee}` expects {} argument(s), got {}",
                            expected_param_types.len(),
                            args.len()
                        ),
                        expr.span,
                    ));
                }

                let mut typed_args = Vec::with_capacity(args.len());
                let mut arg_diverges = false;
                for (arg, expected_ty) in args.iter().zip(expected_param_types) {
                    let typed_arg = self.check_expr(
                        fn_scope,
                        arg,
                        Some(expected_ty),
                        reachable && !arg_diverges,
                    )?;
                    self.expect_type(typed_arg.ty, expected_ty, arg.span)?;
                    if typed_arg.ty == TypeId::NEVER {
                        arg_diverges = true;
                    }
                    typed_args.push(typed_arg);
                }

                let return_ty = self.resolve_return_type(callee_id, expr.span)?;
                let ty = if arg_diverges {
                    TypeId::NEVER
                } else {
                    return_ty
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Call {
                        callee: callee_id,
                        args: typed_args,
                    },
                    ty,
                })
            }
            ExprKind::Unary { op, operand } => match op {
                UnaryOp::Neg => {
                    if let ExprKind::IntLit(value) = operand.kind {
                        return self.check_int_literal(value, true, expected, expr.span);
                    }
                    if let ExprKind::FloatLit(ref text) = operand.kind {
                        return self.check_float_literal(text, true, expected, expr.span);
                    }
                    let typed_operand = self.check_expr(fn_scope, operand, expected, reachable)?;
                    if typed_operand.ty == TypeId::NEVER {
                        return Ok(typed_operand);
                    }
                    let op_ty = *self.types.get(typed_operand.ty);
                    if op_ty.is_unsigned_int() {
                        return Err(CompileError::new(
                            format!("cannot apply unary `-` to unsigned type `{op_ty}`"),
                            expr.span,
                        ));
                    }
                    if !op_ty.is_signed_int() && !op_ty.is_float() {
                        return Err(CompileError::new(
                            format!("expected signed numeric type, found `{op_ty}`"),
                            operand.span,
                        ));
                    }
                    let ty = typed_operand.ty;
                    Ok(TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: TypedUnaryOp::Neg,
                            operand: Box::new(typed_operand),
                        },
                        ty,
                    })
                }
                UnaryOp::Pos => {
                    let typed_operand = self.check_expr(fn_scope, operand, expected, reachable)?;
                    if typed_operand.ty == TypeId::NEVER {
                        return Ok(typed_operand);
                    }
                    let op_ty = *self.types.get(typed_operand.ty);
                    if !op_ty.is_numeric() {
                        return Err(CompileError::new(
                            format!("expected numeric type, found `{op_ty}`"),
                            operand.span,
                        ));
                    }
                    Ok(typed_operand)
                }
                UnaryOp::Not => {
                    let typed_operand =
                        self.check_expr(fn_scope, operand, Some(TypeId::BLN), reachable)?;
                    self.expect_type(typed_operand.ty, TypeId::BLN, operand.span)?;
                    let ty = if typed_operand.ty == TypeId::NEVER {
                        TypeId::NEVER
                    } else {
                        TypeId::BLN
                    };
                    Ok(TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: TypedUnaryOp::Not,
                            operand: Box::new(typed_operand),
                        },
                        ty,
                    })
                }
            },
            ExprKind::Binary { op, lhs, rhs } => match op {
                BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                    let numeric_hint = expected.filter(|id| self.types.get(*id).is_numeric());
                    let (typed_lhs, typed_rhs) =
                        self.check_binary_pair(fn_scope, lhs, rhs, numeric_hint, reachable)?;
                    let ty = if typed_lhs.ty != TypeId::NEVER && typed_rhs.ty != TypeId::NEVER {
                        let lhs_type = *self.types.get(typed_lhs.ty);
                        if *op == BinaryOp::Rem {
                            if !lhs_type.is_int() {
                                return Err(CompileError::new(
                                    format!(
                                        "operator `%` requires integer type, found `{lhs_type}`"
                                    ),
                                    lhs.span,
                                ));
                            }
                        } else if !lhs_type.is_numeric() {
                            return Err(CompileError::new(
                                format!("expected numeric type, found `{lhs_type}`"),
                                lhs.span,
                            ));
                        }
                        self.expect_type(typed_rhs.ty, typed_lhs.ty, rhs.span)?;
                        typed_lhs.ty
                    } else {
                        for (side_ty, side_span) in
                            [(typed_lhs.ty, lhs.span), (typed_rhs.ty, rhs.span)]
                        {
                            if side_ty != TypeId::NEVER {
                                let side_type = *self.types.get(side_ty);
                                if *op == BinaryOp::Rem {
                                    if !side_type.is_int() {
                                        return Err(CompileError::new(
                                            format!(
                                                "operator `%` requires integer type, found `{side_type}`"
                                            ),
                                            side_span,
                                        ));
                                    }
                                } else if !side_type.is_numeric() {
                                    return Err(CompileError::new(
                                        format!("expected numeric type, found `{side_type}`"),
                                        side_span,
                                    ));
                                }
                            }
                        }
                        TypeId::NEVER
                    };
                    let typed_op = match op {
                        BinaryOp::Add => TypedBinaryOp::Add,
                        BinaryOp::Sub => TypedBinaryOp::Sub,
                        BinaryOp::Mul => TypedBinaryOp::Mul,
                        BinaryOp::Div => TypedBinaryOp::Div,
                        BinaryOp::Rem => TypedBinaryOp::Rem,
                        _ => unreachable!(),
                    };
                    Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: typed_op,
                            lhs: Box::new(typed_lhs),
                            rhs: Box::new(typed_rhs),
                        },
                        ty,
                    })
                }
                BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                    let (typed_lhs, typed_rhs) =
                        self.check_binary_pair(fn_scope, lhs, rhs, None, reachable)?;
                    let ty = if typed_lhs.ty != TypeId::NEVER && typed_rhs.ty != TypeId::NEVER {
                        let lhs_type = *self.types.get(typed_lhs.ty);
                        if !lhs_type.is_numeric() && typed_lhs.ty != TypeId::CHR {
                            return Err(CompileError::new(
                                format!("cannot order values of type `{lhs_type}`"),
                                lhs.span,
                            ));
                        }
                        self.expect_type(typed_rhs.ty, typed_lhs.ty, rhs.span)?;
                        TypeId::BLN
                    } else {
                        for (side_ty, side_span) in
                            [(typed_lhs.ty, lhs.span), (typed_rhs.ty, rhs.span)]
                        {
                            if side_ty != TypeId::NEVER {
                                let side_type = *self.types.get(side_ty);
                                if !side_type.is_numeric() && side_ty != TypeId::CHR {
                                    return Err(CompileError::new(
                                        format!("cannot order values of type `{side_type}`"),
                                        side_span,
                                    ));
                                }
                            }
                        }
                        TypeId::NEVER
                    };
                    let typed_op = match op {
                        BinaryOp::Lt => TypedBinaryOp::Lt,
                        BinaryOp::Le => TypedBinaryOp::Le,
                        BinaryOp::Gt => TypedBinaryOp::Gt,
                        BinaryOp::Ge => TypedBinaryOp::Ge,
                        _ => unreachable!(),
                    };
                    Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: typed_op,
                            lhs: Box::new(typed_lhs),
                            rhs: Box::new(typed_rhs),
                        },
                        ty,
                    })
                }
                BinaryOp::Eq | BinaryOp::Ne => {
                    let (typed_lhs, typed_rhs) =
                        self.check_binary_pair(fn_scope, lhs, rhs, None, reachable)?;
                    if typed_lhs.ty == TypeId::UNIT || typed_rhs.ty == TypeId::UNIT {
                        let span = if typed_lhs.ty == TypeId::UNIT {
                            lhs.span
                        } else {
                            rhs.span
                        };
                        return Err(CompileError::new(
                            "cannot compare values of type `[]`",
                            span,
                        ));
                    }
                    let ty = if typed_lhs.ty != TypeId::NEVER && typed_rhs.ty != TypeId::NEVER {
                        self.expect_type(typed_rhs.ty, typed_lhs.ty, rhs.span)?;
                        TypeId::BLN
                    } else {
                        TypeId::NEVER
                    };
                    let typed_op = match op {
                        BinaryOp::Eq => TypedBinaryOp::Eq,
                        BinaryOp::Ne => TypedBinaryOp::Ne,
                        _ => unreachable!(),
                    };
                    Ok(TypedExpr {
                        kind: TypedExprKind::Binary {
                            op: typed_op,
                            lhs: Box::new(typed_lhs),
                            rhs: Box::new(typed_rhs),
                        },
                        ty,
                    })
                }
                BinaryOp::And | BinaryOp::Or => {
                    let typed_lhs = self.check_expr(fn_scope, lhs, Some(TypeId::BLN), reachable)?;
                    let lhs_diverges = typed_lhs.ty == TypeId::NEVER;
                    let typed_rhs = self.check_expr(
                        fn_scope,
                        rhs,
                        Some(TypeId::BLN),
                        reachable && !lhs_diverges,
                    )?;
                    self.expect_type(typed_lhs.ty, TypeId::BLN, lhs.span)?;
                    self.expect_type(typed_rhs.ty, TypeId::BLN, rhs.span)?;
                    let typed_op = match op {
                        BinaryOp::And => TypedLogicalOp::And,
                        BinaryOp::Or => TypedLogicalOp::Or,
                        _ => unreachable!(),
                    };
                    let ty = if lhs_diverges {
                        TypeId::NEVER
                    } else {
                        TypeId::BLN
                    };
                    Ok(TypedExpr {
                        kind: TypedExprKind::Logical {
                            op: typed_op,
                            lhs: Box::new(typed_lhs),
                            rhs: Box::new(typed_rhs),
                        },
                        ty,
                    })
                }
            },
            ExprKind::Grouping(inner) => self.check_expr(fn_scope, inner, expected, reachable),
            ExprKind::Block(block) => {
                let typed_block = self.check_block(fn_scope, block, expected, reachable)?;
                let ty = typed_block.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Block(typed_block),
                    ty,
                })
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let typed_cond =
                    self.check_expr(fn_scope, condition, Some(TypeId::BLN), reachable)?;
                self.expect_type(typed_cond.ty, TypeId::BLN, condition.span)?;
                let cond_diverges = typed_cond.ty == TypeId::NEVER;
                let branch_reachable = reachable && !cond_diverges;
                match else_branch {
                    Some(else_expr) => {
                        let (typed_then, typed_else) = if expected.is_some() {
                            let t = self.check_block(
                                fn_scope,
                                then_branch,
                                expected,
                                branch_reachable,
                            )?;
                            let e =
                                self.check_expr(fn_scope, else_expr, expected, branch_reachable)?;
                            (t, e)
                        } else if fn_scope.block_tail_is_untyped_numeric(then_branch)
                            && !fn_scope.is_untyped_numeric(else_expr)
                        {
                            let e = self.check_expr(fn_scope, else_expr, None, branch_reachable)?;
                            let hint = (e.ty != TypeId::NEVER).then_some(e.ty);
                            let t =
                                self.check_block(fn_scope, then_branch, hint, branch_reachable)?;
                            (t, e)
                        } else {
                            let t =
                                self.check_block(fn_scope, then_branch, None, branch_reachable)?;
                            let hint = (t.ty != TypeId::NEVER).then_some(t.ty);
                            let e = self.check_expr(fn_scope, else_expr, hint, branch_reachable)?;
                            (t, e)
                        };
                        let ty = if typed_then.ty == TypeId::NEVER {
                            typed_else.ty
                        } else if typed_else.ty == TypeId::NEVER {
                            typed_then.ty
                        } else {
                            self.expect_type(typed_else.ty, typed_then.ty, else_expr.span)?;
                            typed_then.ty
                        };
                        let ty = if cond_diverges { TypeId::NEVER } else { ty };
                        Ok(TypedExpr {
                            kind: TypedExprKind::If {
                                condition: Box::new(typed_cond),
                                then_branch: typed_then,
                                else_branch: Some(Box::new(typed_else)),
                            },
                            ty,
                        })
                    }
                    None => {
                        let typed_then =
                            self.check_block(fn_scope, then_branch, None, branch_reachable)?;
                        if typed_then.ty != TypeId::UNIT && typed_then.ty != TypeId::NEVER {
                            return Err(CompileError::new(
                                format!(
                                    "`if` without `else` must evaluate to `[]`, found `{}`",
                                    self.types.get(typed_then.ty)
                                ),
                                then_branch.span,
                            ));
                        }
                        let ty = if cond_diverges {
                            TypeId::NEVER
                        } else {
                            TypeId::UNIT
                        };
                        Ok(TypedExpr {
                            kind: TypedExprKind::If {
                                condition: Box::new(typed_cond),
                                then_branch: typed_then,
                                else_branch: None,
                            },
                            ty,
                        })
                    }
                }
            }
        }
    }

    fn check_binary_pair(
        &mut self,
        fn_scope: &mut FunctionScope,
        lhs: &Expr,
        rhs: &Expr,
        hint: Option<TypeId>,
        reachable: bool,
    ) -> Result<(TypedExpr, TypedExpr), CompileError> {
        if hint.is_none() && fn_scope.is_untyped_numeric(lhs) && !fn_scope.is_untyped_numeric(rhs) {
            let typed_rhs = self.check_expr(fn_scope, rhs, None, reachable)?;
            let rhs_hint = (typed_rhs.ty != TypeId::NEVER).then_some(typed_rhs.ty);
            let typed_lhs = self.check_expr(fn_scope, lhs, rhs_hint, reachable)?;
            Ok((typed_lhs, typed_rhs))
        } else {
            let typed_lhs = self.check_expr(fn_scope, lhs, hint, reachable)?;
            let lhs_hint = if typed_lhs.ty != TypeId::NEVER {
                Some(typed_lhs.ty)
            } else {
                hint
            };
            let typed_rhs = self.check_expr(
                fn_scope,
                rhs,
                lhs_hint,
                reachable && typed_lhs.ty != TypeId::NEVER,
            )?;
            Ok((typed_lhs, typed_rhs))
        }
    }

    fn check_conversion(
        &mut self,
        fn_scope: &mut FunctionScope,
        target_name: &str,
        target_ty: TypeId,
        args: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        if args.len() != 1 {
            return Err(CompileError::new(
                format!(
                    "conversion to `{target_name}` expects 1 argument, got {}",
                    args.len()
                ),
                span,
            ));
        }
        let arg = &args[0];
        let dst_type = *self.types.get(target_ty);
        let arg_untyped = fn_scope.untyped_kind(arg);
        let arg_hint = if target_ty == TypeId::CHR && arg_untyped == UntypedKind::Int {
            Some(TypeId::UINT)
        } else if (dst_type.is_int() && arg_untyped == UntypedKind::Int)
            || (dst_type.is_float() && arg_untyped == UntypedKind::Float)
        {
            Some(target_ty)
        } else {
            None
        };
        let typed_arg = self.check_expr(fn_scope, arg, arg_hint, reachable)?;
        if typed_arg.ty == TypeId::NEVER {
            return Ok(typed_arg);
        }

        let src_ty = typed_arg.ty;
        let src_type = *self.types.get(src_ty);

        let allowed = src_ty == target_ty
            || (src_type.is_int() && dst_type.is_int())
            || (src_type.is_int() && dst_type.is_float())
            || (src_type.is_float() && dst_type.is_int())
            || (src_type.is_float() && dst_type.is_float())
            || (src_ty == TypeId::CHR && target_ty == TypeId::UINT)
            || (src_ty == TypeId::UINT && target_ty == TypeId::CHR);

        if !allowed {
            return Err(CompileError::new(
                format!("cannot convert `{src_type}` to `{dst_type}`"),
                span,
            ));
        }

        if src_ty == target_ty {
            return Ok(typed_arg);
        }

        Ok(TypedExpr {
            kind: TypedExprKind::Cast {
                expr: Box::new(typed_arg),
                target: target_ty,
            },
            ty: target_ty,
        })
    }

    fn check_int_literal(
        &self,
        value: u64,
        negated: bool,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<TypedExpr, CompileError> {
        let target_ty = match expected {
            Some(id) if self.types.get(id).is_int() => id,
            _ => TypeId::INT,
        };
        let target_type = *self.types.get(target_ty);
        if negated && target_type.is_unsigned_int() {
            return Err(CompileError::new(
                format!("cannot apply unary `-` to unsigned type `{target_type}`"),
                span,
            ));
        }
        let signed_val: i128 = if negated {
            -i128::from(value)
        } else {
            i128::from(value)
        };
        let (min, max) = target_type.int_bounds().expect("integer type has bounds");
        if signed_val < min || signed_val > max {
            return Err(CompileError::new(
                format!("integer literal `{signed_val}` out of range for `{target_type}`"),
                span,
            ));
        }
        Ok(TypedExpr {
            kind: TypedExprKind::IntLit(signed_val),
            ty: target_ty,
        })
    }

    fn check_float_literal(
        &self,
        text: &str,
        negated: bool,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<TypedExpr, CompileError> {
        let target_ty = match expected {
            Some(id) if self.types.get(id).is_float() => id,
            _ => TypeId::DBL,
        };
        let target_type = *self.types.get(target_ty);
        let full = if negated {
            format!("-{text}")
        } else {
            text.to_string()
        };
        let bits = match target_ty {
            TypeId::FLT => {
                let v = full.parse::<f32>().map_err(|_| {
                    CompileError::new(
                        format!("invalid float literal `{full}` for `{target_type}`"),
                        span,
                    )
                })?;
                if !v.is_finite() {
                    return Err(CompileError::new(
                        format!("float literal `{full}` out of range for `{target_type}`"),
                        span,
                    ));
                }
                u64::from(v.to_bits())
            }
            TypeId::DBL => {
                let v = full.parse::<f64>().map_err(|_| {
                    CompileError::new(
                        format!("invalid float literal `{full}` for `{target_type}`"),
                        span,
                    )
                })?;
                if !v.is_finite() {
                    return Err(CompileError::new(
                        format!("float literal `{full}` out of range for `{target_type}`"),
                        span,
                    ));
                }
                v.to_bits()
            }
            _ => unreachable!(),
        };
        Ok(TypedExpr {
            kind: TypedExprKind::FloatLit(bits),
            ty: target_ty,
        })
    }

    fn expect_type(&self, found: TypeId, expected: TypeId, span: Span) -> Result<(), CompileError> {
        if found == expected || found == TypeId::NEVER {
            Ok(())
        } else {
            Err(CompileError::new(
                format!(
                    "expected `{}`, found `{}`",
                    self.types.get(expected),
                    self.types.get(found)
                ),
                span,
            ))
        }
    }
}
