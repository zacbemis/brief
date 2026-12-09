use crate::common::Type;
use crate::frontend::sema::{TypedExpr, TypedFunction, TypedProgram};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrProgram {
    pub functions: Vec<IrFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrFunction {
    pub name: String,
    pub return_type: Type,
    pub blocks: Vec<IrBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrBlock {
    pub label: String,
    pub terminator: IrTerminator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrTerminator {
    Ret(IrValue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValue {
    ConstInt(i32),
}

pub fn lower(program: &TypedProgram) -> IrProgram {
    let functions = program.functions.iter().map(lower_function).collect();
    IrProgram { functions }
}

fn lower_function(func: &TypedFunction) -> IrFunction {
    let value = match func.body {
        TypedExpr::IntLit(v) => IrValue::ConstInt(v),
    };

    IrFunction {
        name: func.name.clone(),
        return_type: func.return_type,
        blocks: vec![IrBlock {
            label: "start".to_string(),
            terminator: IrTerminator::Ret(value),
        }],
    }
}
