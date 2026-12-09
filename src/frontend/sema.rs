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
    IntLit(i32),
    BoolLit(bool),
    UnitLit,
    Local(LocalId),
    Call {
        callee: FuncId,
        args: Vec<TypedExpr>,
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

struct FuncSig {
    name: String,
    params: Vec<(String, TypeId)>,
    annotated_return: Option<TypeId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckState {
    Unchecked,
    InProgress,
    Checked(TypeId),
}

struct FunctionScope {
    locals: Vec<TypedLocal>,
    scopes: Vec<HashMap<String, LocalId>>,
    expected_return: Option<TypeId>,
    inferred_return: Option<TypeId>,
    loop_breaks: Vec<bool>,
}

impl FunctionScope {
    fn new(expected_return: Option<TypeId>) -> Self {
        Self {
            locals: Vec::new(),
            scopes: Vec::new(),
            expected_return,
            inferred_return: None,
            loop_breaks: Vec::new(),
        }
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
    signatures: Vec<FuncSig>,
    states: Vec<CheckState>,
    typed_functions: Vec<Option<TypedFunction>>,
}

impl<'a> Checker<'a> {
    fn new(program: &'a Program) -> Self {
        Self {
            program,
            types: TypeTable::new(),
            functions_by_name: HashMap::new(),
            signatures: Vec::new(),
            states: Vec::new(),
            typed_functions: Vec::new(),
        }
    }

    fn check_program(&mut self) -> Result<TypedProgram, CompileError> {
        // Pass 1: register all top-level function signatures and validate parameter lists.
        for func in &self.program.functions {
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

            let id = FuncId::new(self.signatures.len() as u32);
            self.functions_by_name.insert(func.name.clone(), id);
            self.signatures.push(FuncSig {
                name: func.name.clone(),
                params,
                annotated_return,
            });
            self.states.push(CheckState::Unchecked);
            self.typed_functions.push(None);
        }

        let main_id = self
            .functions_by_name
            .get("main")
            .copied()
            .ok_or_else(|| CompileError::without_span("missing `main` function"))?;

        // Pass 2: check all function bodies (on-demand for inferred return types).
        for idx in 0..self.program.functions.len() {
            let id = FuncId::new(idx as u32);
            self.check_function(id)?;
        }

        let main_ret = self.typed_functions[main_id.index()]
            .as_ref()
            .expect("main checked")
            .return_type;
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
            .typed_functions
            .drain(..)
            .map(|func| func.expect("all functions checked"))
            .collect();

        Ok(TypedProgram {
            types: std::mem::take(&mut self.types),
            functions,
            main_id,
        })
    }

    fn check_function(&mut self, id: FuncId) -> Result<TypeId, CompileError> {
        let idx = id.index();
        match self.states[idx] {
            CheckState::Checked(ty) => return Ok(ty),
            CheckState::InProgress => {
                if let Some(annotated) = self.signatures[idx].annotated_return {
                    return Ok(annotated);
                }
                let name = &self.signatures[idx].name;
                return Err(CompileError::new(
                    format!(
                        "cannot infer return type of recursive function `{name}`; add an explicit return type"
                    ),
                    self.program.functions[idx].name_span,
                ));
            }
            CheckState::Unchecked => {}
        }

        self.states[idx] = CheckState::InProgress;

        let func = &self.program.functions[idx];
        let mut fn_scope = FunctionScope::new(self.signatures[idx].annotated_return);
        fn_scope.push_scope();

        let param_count = self.signatures[idx].params.len();
        for p_idx in 0..param_count {
            let (name, ty) = self.signatures[idx].params[p_idx].clone();
            let span = func.params[p_idx].name_span;
            fn_scope.define_local(&name, ty, span)?;
        }

        let body = self.check_block_body(&mut fn_scope, &func.body)?;
        fn_scope.pop_scope();

        let return_type = match self.signatures[idx].annotated_return {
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
        let locals = all_locals.split_off(param_count);
        let params = all_locals;

        self.states[idx] = CheckState::Checked(return_type);
        self.typed_functions[idx] = Some(TypedFunction {
            id,
            name: func.name.clone(),
            params,
            return_type,
            locals,
            body,
        });

        Ok(return_type)
    }

    fn resolve_return_type(&mut self, id: FuncId, call_span: Span) -> Result<TypeId, CompileError> {
        let idx = id.index();
        if let Some(annotated) = self.signatures[idx].annotated_return {
            return Ok(annotated);
        }
        match self.states[idx] {
            CheckState::Checked(ty) => Ok(ty),
            CheckState::Unchecked => self.check_function(id),
            CheckState::InProgress => {
                let name = &self.signatures[idx].name;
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
    ) -> Result<TypedBlock, CompileError> {
        fn_scope.push_scope();
        let result = self.check_block_body(fn_scope, block);
        fn_scope.pop_scope();
        result
    }

    fn check_block_body(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
    ) -> Result<TypedBlock, CompileError> {
        let mut stmts = Vec::with_capacity(block.stmts.len());
        let mut diverged = false;
        for stmt in &block.stmts {
            let (typed_stmt, stmt_diverges) = self.check_stmt(fn_scope, stmt)?;
            if stmt_diverges {
                diverged = true;
            }
            stmts.push(typed_stmt);
        }
        let (tail, ty) = match &block.tail {
            Some(expr) => {
                let typed = self.check_expr(fn_scope, expr)?;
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
                let typed_value = self.check_expr(fn_scope, value)?;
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
                let typed_value = self.check_expr(fn_scope, value)?;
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
                        self.expect_type(local_ty, TypeId::INT, *name_span)?;
                        self.expect_type(typed_value.ty, TypeId::INT, value.span)?;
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
                            ty: TypeId::INT,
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
                    let typed_body = self.check_block(fn_scope, body)?;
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
                    let typed_cond = self.check_expr(fn_scope, cond)?;
                    self.expect_type(typed_cond.ty, TypeId::BOOL, cond.span)?;
                    let cond_diverges = typed_cond.ty == TypeId::NEVER;
                    fn_scope.loop_breaks.push(false);
                    let typed_body = self.check_block(fn_scope, body)?;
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
                    self.expect_type(declared_ty, TypeId::INT, ty.span)?;
                    // Check range bounds in the outer scope before binding the loop variable.
                    let typed_start = self.check_expr(fn_scope, start)?;
                    self.expect_type(typed_start.ty, TypeId::INT, start.span)?;
                    let typed_end = self.check_expr(fn_scope, end)?;
                    self.expect_type(typed_end.ty, TypeId::INT, end.span)?;
                    let bounds_diverge =
                        typed_start.ty == TypeId::NEVER || typed_end.ty == TypeId::NEVER;

                    fn_scope.push_scope();
                    let var_local = fn_scope.define_local(var, declared_ty, *var_span)?;
                    fn_scope.loop_breaks.push(false);
                    let body_result = self.check_block_body(fn_scope, body);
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
                *broke = true;
                Ok((TypedStmt::Break, true))
            }
            Stmt::Cont { span } => {
                if fn_scope.loop_breaks.is_empty() {
                    return Err(CompileError::new("`cont` outside of a loop", *span));
                }
                Ok((TypedStmt::Cont, true))
            }
            Stmt::Ret { value, span } => {
                let (typed_value, ret_ty, ret_span) = match value {
                    Some(expr) => {
                        let typed = self.check_expr(fn_scope, expr)?;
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
                let typed = self.check_expr(fn_scope, expr)?;
                let diverges = typed.ty == TypeId::NEVER;
                Ok((TypedStmt::Expr(typed), diverges))
            }
        }
    }

    fn check_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
    ) -> Result<TypedExpr, CompileError> {
        match &expr.kind {
            ExprKind::IntLit(value) => self.check_int_literal(*value, expr.span),
            ExprKind::BoolLit(value) => Ok(TypedExpr {
                kind: TypedExprKind::BoolLit(*value),
                ty: TypeId::BOOL,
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

                let callee_id = self.functions_by_name.get(callee).copied().ok_or_else(|| {
                    CompileError::new(format!("undefined function `{callee}`"), *callee_span)
                })?;

                let expected_param_types: Vec<TypeId> = self.signatures[callee_id.index()]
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
                for (arg, expected_ty) in args.iter().zip(expected_param_types) {
                    let typed_arg = self.check_expr(fn_scope, arg)?;
                    self.expect_type(typed_arg.ty, expected_ty, arg.span)?;
                    typed_args.push(typed_arg);
                }

                let return_ty = self.resolve_return_type(callee_id, expr.span)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Call {
                        callee: callee_id,
                        args: typed_args,
                    },
                    ty: return_ty,
                })
            }
            ExprKind::Unary { op, operand } => {
                if *op == UnaryOp::Neg
                    && let ExprKind::IntLit(value) = operand.kind
                    && value == i32::MIN.unsigned_abs() as u64
                {
                    return Ok(TypedExpr {
                        kind: TypedExprKind::IntLit(i32::MIN),
                        ty: TypeId::INT,
                    });
                }
                let typed_operand = self.check_expr(fn_scope, operand)?;
                match op {
                    UnaryOp::Neg => {
                        self.expect_type(typed_operand.ty, TypeId::INT, operand.span)?;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: TypedUnaryOp::Neg,
                                operand: Box::new(typed_operand),
                            },
                            ty: TypeId::INT,
                        })
                    }
                    UnaryOp::Pos => {
                        self.expect_type(typed_operand.ty, TypeId::INT, operand.span)?;
                        Ok(typed_operand)
                    }
                    UnaryOp::Not => {
                        self.expect_type(typed_operand.ty, TypeId::BOOL, operand.span)?;
                        Ok(TypedExpr {
                            kind: TypedExprKind::Unary {
                                op: TypedUnaryOp::Not,
                                operand: Box::new(typed_operand),
                            },
                            ty: TypeId::BOOL,
                        })
                    }
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let typed_lhs = self.check_expr(fn_scope, lhs)?;
                let typed_rhs = self.check_expr(fn_scope, rhs)?;
                match op {
                    BinaryOp::Add
                    | BinaryOp::Sub
                    | BinaryOp::Mul
                    | BinaryOp::Div
                    | BinaryOp::Rem => {
                        self.expect_type(typed_lhs.ty, TypeId::INT, lhs.span)?;
                        self.expect_type(typed_rhs.ty, TypeId::INT, rhs.span)?;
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
                            ty: TypeId::INT,
                        })
                    }
                    BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                        self.expect_type(typed_lhs.ty, TypeId::INT, lhs.span)?;
                        self.expect_type(typed_rhs.ty, TypeId::INT, rhs.span)?;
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
                            ty: TypeId::BOOL,
                        })
                    }
                    BinaryOp::Eq | BinaryOp::Ne => {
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
                        if typed_lhs.ty != TypeId::NEVER {
                            self.expect_type(typed_rhs.ty, typed_lhs.ty, rhs.span)?;
                        }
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
                            ty: TypeId::BOOL,
                        })
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        self.expect_type(typed_lhs.ty, TypeId::BOOL, lhs.span)?;
                        self.expect_type(typed_rhs.ty, TypeId::BOOL, rhs.span)?;
                        let typed_op = match op {
                            BinaryOp::And => TypedLogicalOp::And,
                            BinaryOp::Or => TypedLogicalOp::Or,
                            _ => unreachable!(),
                        };
                        Ok(TypedExpr {
                            kind: TypedExprKind::Logical {
                                op: typed_op,
                                lhs: Box::new(typed_lhs),
                                rhs: Box::new(typed_rhs),
                            },
                            ty: TypeId::BOOL,
                        })
                    }
                }
            }
            ExprKind::Grouping(inner) => self.check_expr(fn_scope, inner),
            ExprKind::Block(block) => {
                let typed_block = self.check_block(fn_scope, block)?;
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
                let typed_cond = self.check_expr(fn_scope, condition)?;
                self.expect_type(typed_cond.ty, TypeId::BOOL, condition.span)?;
                let typed_then = self.check_block(fn_scope, then_branch)?;
                match else_branch {
                    Some(else_expr) => {
                        let typed_else = self.check_expr(fn_scope, else_expr)?;
                        let ty = if typed_then.ty == TypeId::NEVER {
                            typed_else.ty
                        } else if typed_else.ty == TypeId::NEVER {
                            typed_then.ty
                        } else {
                            self.expect_type(typed_else.ty, typed_then.ty, else_expr.span)?;
                            typed_then.ty
                        };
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
                        if typed_then.ty != TypeId::UNIT && typed_then.ty != TypeId::NEVER {
                            return Err(CompileError::new(
                                format!(
                                    "`if` without `else` must evaluate to `[]`, found `{}`",
                                    self.types.get(typed_then.ty)
                                ),
                                then_branch.span,
                            ));
                        }
                        Ok(TypedExpr {
                            kind: TypedExprKind::If {
                                condition: Box::new(typed_cond),
                                then_branch: typed_then,
                                else_branch: None,
                            },
                            ty: TypeId::UNIT,
                        })
                    }
                }
            }
        }
    }

    fn check_int_literal(&self, value: u64, span: Span) -> Result<TypedExpr, CompileError> {
        let int_value = i32::try_from(value).map_err(|_| {
            CompileError::new(
                format!("integer literal `{value}` out of range for `int`"),
                span,
            )
        })?;
        Ok(TypedExpr {
            kind: TypedExprKind::IntLit(int_value),
            ty: TypeId::INT,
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
