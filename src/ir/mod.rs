use crate::common::{FuncId, TypeId, TypeTable};
use crate::frontend::sema::{
    TypedBinaryOp, TypedExpr, TypedExprKind, TypedFunction, TypedProgram, TypedUnaryOp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TempId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrProgram {
    pub types: TypeTable,
    pub functions: Vec<IrFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrFunction {
    pub id: FuncId,
    pub name: String,
    pub return_type: TypeId,
    pub is_exported: bool,
    pub blocks: Vec<IrBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrBlock {
    pub id: BlockId,
    pub label: String,
    pub instructions: Vec<IrInst>,
    pub terminator: IrTerminator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrInst {
    Binary {
        dst: TempId,
        ty: TypeId,
        op: IrBinOp,
        lhs: IrValue,
        rhs: IrValue,
    },
    Neg {
        dst: TempId,
        ty: TypeId,
        operand: IrValue,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrTerminator {
    Ret(IrValue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValue {
    ConstInt(i32),
    Temp(TempId),
}

pub fn lower(program: TypedProgram) -> IrProgram {
    let main_id = program.main_id;
    let functions = program
        .functions
        .iter()
        .map(|func| lower_function(func, func.id == main_id))
        .collect();

    IrProgram {
        types: program.types,
        functions,
    }
}

fn lower_function(func: &TypedFunction, is_exported: bool) -> IrFunction {
    let mut lowerer = FunctionLowerer::new();
    let result = lowerer.lower_expr(&func.body);
    let entry = IrBlock {
        id: BlockId(0),
        label: "start".to_string(),
        instructions: lowerer.instructions,
        terminator: IrTerminator::Ret(result),
    };

    IrFunction {
        id: func.id,
        name: func.name.clone(),
        return_type: func.return_type,
        is_exported,
        blocks: vec![entry],
    }
}

struct FunctionLowerer {
    next_temp: u32,
    instructions: Vec<IrInst>,
}

impl FunctionLowerer {
    fn new() -> Self {
        Self {
            next_temp: 0,
            instructions: Vec::new(),
        }
    }

    fn alloc_temp(&mut self) -> TempId {
        let id = TempId(self.next_temp);
        self.next_temp += 1;
        id
    }

    fn lower_expr(&mut self, expr: &TypedExpr) -> IrValue {
        match &expr.kind {
            TypedExprKind::IntLit(v) => IrValue::ConstInt(*v),
            TypedExprKind::Unary { op, operand } => {
                let value = self.lower_expr(operand);
                match op {
                    TypedUnaryOp::Neg => {
                        let dst = self.alloc_temp();
                        self.instructions.push(IrInst::Neg {
                            dst,
                            ty: expr.ty,
                            operand: value,
                        });
                        IrValue::Temp(dst)
                    }
                }
            }
            TypedExprKind::Binary { op, lhs, rhs } => {
                let lhs_val = self.lower_expr(lhs);
                let rhs_val = self.lower_expr(rhs);
                let ir_op = match op {
                    TypedBinaryOp::Add => IrBinOp::Add,
                    TypedBinaryOp::Sub => IrBinOp::Sub,
                    TypedBinaryOp::Mul => IrBinOp::Mul,
                    TypedBinaryOp::Div => IrBinOp::Div,
                    TypedBinaryOp::Rem => IrBinOp::Rem,
                };
                let dst = self.alloc_temp();
                self.instructions.push(IrInst::Binary {
                    dst,
                    ty: expr.ty,
                    op: ir_op,
                    lhs: lhs_val,
                    rhs: rhs_val,
                });
                IrValue::Temp(dst)
            }
        }
    }
}
