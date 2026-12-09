use crate::common::{FuncId, LocalId, TypeId, TypeTable};
use crate::frontend::sema::{
    TypedBinaryOp, TypedBlock, TypedExpr, TypedExprKind, TypedFunction, TypedProgram, TypedStmt,
    TypedUnaryOp,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrLocal {
    pub id: LocalId,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrFunction {
    pub id: FuncId,
    pub name: String,
    pub params: Vec<IrLocal>,
    pub return_type: TypeId,
    pub is_exported: bool,
    pub locals: Vec<IrLocal>,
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
    Load {
        dst: TempId,
        ty: TypeId,
        local: LocalId,
    },
    Store {
        ty: TypeId,
        value: IrValue,
        local: LocalId,
    },
    Call {
        dst: TempId,
        ty: TypeId,
        callee: FuncId,
        args: Vec<(TypeId, IrValue)>,
    },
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
    ConstBool(bool),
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
    let params = func
        .params
        .iter()
        .map(|param| IrLocal {
            id: param.id,
            ty: param.ty,
        })
        .collect();

    let locals = func
        .locals
        .iter()
        .map(|local| IrLocal {
            id: local.id,
            ty: local.ty,
        })
        .collect();

    let mut lowerer = FunctionLowerer::new();
    let result = lowerer.lower_block(&func.body);
    let entry = IrBlock {
        id: BlockId(0),
        label: "start".to_string(),
        instructions: lowerer.instructions,
        terminator: IrTerminator::Ret(result),
    };

    IrFunction {
        id: func.id,
        name: func.name.clone(),
        params,
        return_type: func.return_type,
        is_exported,
        locals,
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

    fn lower_block(&mut self, block: &TypedBlock) -> IrValue {
        for stmt in &block.stmts {
            self.lower_stmt(stmt);
        }
        self.lower_expr(&block.tail)
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        match stmt {
            TypedStmt::Init { local, value } | TypedStmt::Assign { local, value } => {
                let lowered = self.lower_expr(value);
                self.instructions.push(IrInst::Store {
                    ty: value.ty,
                    value: lowered,
                    local: *local,
                });
            }
            TypedStmt::Expr(expr) => {
                let _ = self.lower_expr(expr);
            }
        }
    }

    fn lower_expr(&mut self, expr: &TypedExpr) -> IrValue {
        match &expr.kind {
            TypedExprKind::IntLit(v) => IrValue::ConstInt(*v),
            TypedExprKind::BoolLit(v) => IrValue::ConstBool(*v),
            TypedExprKind::Local(local) => {
                let dst = self.alloc_temp();
                self.instructions.push(IrInst::Load {
                    dst,
                    ty: expr.ty,
                    local: *local,
                });
                IrValue::Temp(dst)
            }
            TypedExprKind::Call { callee, args } => {
                let lowered_args = args
                    .iter()
                    .map(|arg| (arg.ty, self.lower_expr(arg)))
                    .collect();
                let dst = self.alloc_temp();
                self.instructions.push(IrInst::Call {
                    dst,
                    ty: expr.ty,
                    callee: *callee,
                    args: lowered_args,
                });
                IrValue::Temp(dst)
            }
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
            TypedExprKind::Block(block) => self.lower_block(block),
        }
    }
}
