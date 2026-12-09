use std::collections::HashSet;

use crate::common::{CompileError, Type};
use crate::frontend::ast::{Expr, Program, TypeName};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedProgram {
    pub functions: Vec<TypedFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedFunction {
    pub name: String,
    pub return_type: Type,
    pub body: TypedExpr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedExpr {
    IntLit(i32),
}

pub fn check(program: &Program) -> Result<TypedProgram, CompileError> {
    let mut seen_names = HashSet::new();
    let mut functions = Vec::with_capacity(program.functions.len());
    let mut has_main = false;

    for func in &program.functions {
        if !seen_names.insert(func.name.as_str()) {
            return Err(CompileError::new(
                format!("duplicate function `{}`", func.name),
                func.name_span,
            ));
        }

        let return_type = resolve_type(&func.return_type)?;
        let (body, body_type) = check_expr(&func.body);

        if body_type != return_type {
            return Err(CompileError::new(
                format!(
                    "function `{}` expects return type {:?}, got {:?}",
                    func.name, return_type, body_type
                ),
                func.name_span,
            ));
        }

        if func.name == "main" {
            has_main = true;
        }

        functions.push(TypedFunction {
            name: func.name.clone(),
            return_type,
            body,
        });
    }

    if !has_main {
        return Err(CompileError::without_span("missing `main` function"));
    }

    Ok(TypedProgram { functions })
}

fn resolve_type(ty: &TypeName) -> Result<Type, CompileError> {
    match ty.name.as_str() {
        "int" => Ok(Type::Int),
        other => Err(CompileError::new(
            format!("unknown type `{other}`"),
            ty.span,
        )),
    }
}

fn check_expr(expr: &Expr) -> (TypedExpr, Type) {
    match expr {
        Expr::IntLit { value, .. } => (TypedExpr::IntLit(*value), Type::Int),
    }
}
