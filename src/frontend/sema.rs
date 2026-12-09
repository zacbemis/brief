use std::collections::HashMap;

use crate::common::{CompileError, FuncId, LocalId, Span, TypeId, TypeTable};
use crate::frontend::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, Program, Stmt, TypeName, UnaryOp,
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
    pub return_type: TypeId,
    pub locals: Vec<TypedLocal>,
    pub body: TypedBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedBlock {
    pub stmts: Vec<TypedStmt>,
    pub tail: Box<TypedExpr>,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedStmt {
    Init { local: LocalId, value: TypedExpr },
    Assign { local: LocalId, value: TypedExpr },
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedBinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedExprKind {
    IntLit(i32),
    Local(LocalId),
    Unary {
        op: TypedUnaryOp,
        operand: Box<TypedExpr>,
    },
    Binary {
        op: TypedBinaryOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
    Block(TypedBlock),
}

struct FuncSig {
    id: FuncId,
    return_type: TypeId,
}

pub fn check(program: &Program) -> Result<TypedProgram, CompileError> {
    let mut checker = Checker::new();
    checker.check_program(program)
}

struct Checker {
    types: TypeTable,
    functions_by_name: HashMap<String, FuncId>,
    signatures: Vec<FuncSig>,
}

impl Checker {
    fn new() -> Self {
        Self {
            types: TypeTable::new(),
            functions_by_name: HashMap::new(),
            signatures: Vec::new(),
        }
    }

    fn check_program(&mut self, program: &Program) -> Result<TypedProgram, CompileError> {
        // Pass 1: register all top-level function signatures.
        for func in &program.functions {
            if self.functions_by_name.contains_key(&func.name) {
                return Err(CompileError::new(
                    format!("duplicate function `{}`", func.name),
                    func.name_span,
                ));
            }
            let return_type = self.resolve_type(&func.return_type)?;
            let id = FuncId::new(self.signatures.len() as u32);
            self.functions_by_name.insert(func.name.clone(), id);
            self.signatures.push(FuncSig { id, return_type });
        }

        let main_id = self
            .functions_by_name
            .get("main")
            .copied()
            .ok_or_else(|| CompileError::without_span("missing `main` function"))?;

        // Pass 2: check function bodies against registered signatures.
        let mut functions = Vec::with_capacity(program.functions.len());
        for (idx, func) in program.functions.iter().enumerate() {
            let sig = &self.signatures[idx];
            let mut fn_checker = FunctionChecker::new(&self.types);
            let body = fn_checker.check_block(&func.body)?;
            if body.ty != sig.return_type {
                return Err(CompileError::new(
                    format!(
                        "function `{}` expects return type `{}`, got `{}`",
                        func.name,
                        self.types.get(sig.return_type),
                        self.types.get(body.ty),
                    ),
                    func.body.span,
                ));
            }
            functions.push(TypedFunction {
                id: sig.id,
                name: func.name.clone(),
                return_type: sig.return_type,
                locals: fn_checker.locals,
                body,
            });
        }

        Ok(TypedProgram {
            types: std::mem::take(&mut self.types),
            functions,
            main_id,
        })
    }

    fn resolve_type(&self, ty: &TypeName) -> Result<TypeId, CompileError> {
        self.types
            .lookup_primitive(&ty.name)
            .ok_or_else(|| CompileError::new(format!("unknown type `{}`", ty.name), ty.span))
    }
}

struct FunctionChecker<'a> {
    types: &'a TypeTable,
    locals: Vec<TypedLocal>,
    scopes: Vec<HashMap<String, LocalId>>,
}

impl<'a> FunctionChecker<'a> {
    fn new(types: &'a TypeTable) -> Self {
        Self {
            types,
            locals: Vec::new(),
            scopes: Vec::new(),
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
        for scope in self.scopes.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Ok((id, self.locals[id.index()].ty));
            }
        }
        Err(CompileError::new(
            format!("undefined variable `{name}`"),
            span,
        ))
    }

    fn resolve_type(&self, ty: &TypeName) -> Result<TypeId, CompileError> {
        self.types
            .lookup_primitive(&ty.name)
            .ok_or_else(|| CompileError::new(format!("unknown type `{}`", ty.name), ty.span))
    }

    fn check_block(&mut self, block: &Block) -> Result<TypedBlock, CompileError> {
        self.push_scope();
        let result = self.check_block_body(block);
        self.pop_scope();
        result
    }

    fn check_block_body(&mut self, block: &Block) -> Result<TypedBlock, CompileError> {
        let mut stmts = Vec::with_capacity(block.stmts.len());
        for stmt in &block.stmts {
            stmts.push(self.check_stmt(stmt)?);
        }
        let tail = self.check_expr(&block.tail)?;
        let ty = tail.ty;
        Ok(TypedBlock {
            stmts,
            tail: Box::new(tail),
            ty,
        })
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<TypedStmt, CompileError> {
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
                let typed_value = self.check_expr(value)?;
                self.expect_type(typed_value.ty, declared_ty, value.span)?;
                let local = self.define_local(name, declared_ty, *name_span)?;
                Ok(TypedStmt::Init {
                    local,
                    value: typed_value,
                })
            }
            Stmt::Assign {
                name,
                name_span,
                op,
                value,
                ..
            } => {
                let (local, local_ty) = self.resolve_local(name, *name_span)?;
                let typed_value = self.check_expr(value)?;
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
                Ok(TypedStmt::Assign {
                    local,
                    value: final_value,
                })
            }
            Stmt::Expr(expr) => Ok(TypedStmt::Expr(self.check_expr(expr)?)),
        }
    }

    fn check_expr(&mut self, expr: &Expr) -> Result<TypedExpr, CompileError> {
        match &expr.kind {
            ExprKind::IntLit(value) => self.check_int_literal(*value, expr.span),
            ExprKind::Ident(name) => {
                let (id, ty) = self.resolve_local(name, expr.span)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Local(id),
                    ty,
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
                let typed_operand = self.check_expr(operand)?;
                self.expect_type(typed_operand.ty, TypeId::INT, operand.span)?;
                match op {
                    UnaryOp::Neg => Ok(TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: TypedUnaryOp::Neg,
                            operand: Box::new(typed_operand),
                        },
                        ty: TypeId::INT,
                    }),
                    UnaryOp::Pos => Ok(typed_operand),
                }
            }
            ExprKind::Binary { op, lhs, rhs } => {
                let typed_lhs = self.check_expr(lhs)?;
                let typed_rhs = self.check_expr(rhs)?;
                self.expect_type(typed_lhs.ty, TypeId::INT, lhs.span)?;
                self.expect_type(typed_rhs.ty, TypeId::INT, rhs.span)?;
                let typed_op = match op {
                    BinaryOp::Add => TypedBinaryOp::Add,
                    BinaryOp::Sub => TypedBinaryOp::Sub,
                    BinaryOp::Mul => TypedBinaryOp::Mul,
                    BinaryOp::Div => TypedBinaryOp::Div,
                    BinaryOp::Rem => TypedBinaryOp::Rem,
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
            ExprKind::Grouping(inner) => self.check_expr(inner),
            ExprKind::Block(block) => {
                let typed_block = self.check_block(block)?;
                let ty = typed_block.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Block(typed_block),
                    ty,
                })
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
        if found == expected {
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
