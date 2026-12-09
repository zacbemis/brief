use std::collections::HashMap;

use crate::common::{CompileError, FuncId, Span, TypeId, TypeTable};
use crate::frontend::ast::{BinaryOp, Expr, ExprKind, Program, TypeName, UnaryOp};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub functions: Vec<TypedFunction>,
    pub main_id: FuncId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedFunction {
    pub id: FuncId,
    pub name: String,
    pub return_type: TypeId,
    pub body: TypedExpr,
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
    Unary {
        op: TypedUnaryOp,
        operand: Box<TypedExpr>,
    },
    Binary {
        op: TypedBinaryOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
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
            let body = self.check_expr(&func.body.tail)?;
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

    fn check_expr(&self, expr: &Expr) -> Result<TypedExpr, CompileError> {
        match &expr.kind {
            ExprKind::IntLit(value) => self.check_int_literal(*value, expr.span),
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
            ExprKind::Block(block) => self.check_expr(&block.tail),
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
