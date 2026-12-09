use crate::common::{FuncId, LocalId, TypeId, TypeTable};
use crate::frontend::sema::{
    TypedBinaryOp, TypedBlock, TypedExpr, TypedExprKind, TypedFunction, TypedLogicalOp,
    TypedProgram, TypedStmt, TypedUnaryOp,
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
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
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
        dst: Option<TempId>,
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
    Not {
        dst: TempId,
        ty: TypeId,
        operand: IrValue,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrTerminator {
    Ret(IrValue),
    Jmp(BlockId),
    Jnz {
        cond: IrValue,
        then_block: BlockId,
        else_block: BlockId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValue {
    ConstInt(i32),
    ConstBool(bool),
    Unit,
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
    let params: Vec<IrLocal> = func
        .params
        .iter()
        .filter(|param| param.ty != TypeId::UNIT)
        .map(|param| IrLocal {
            id: param.id,
            ty: param.ty,
        })
        .collect();

    let mut locals: Vec<IrLocal> = func
        .locals
        .iter()
        .filter(|local| local.ty != TypeId::UNIT)
        .map(|local| IrLocal {
            id: local.id,
            ty: local.ty,
        })
        .collect();

    let next_local = (func.params.len() + func.locals.len()) as u32;
    let mut lowerer = FunctionLowerer::new(next_local);
    let result = lowerer.lower_block(&func.body);
    lowerer.seal_block(IrTerminator::Ret(result));
    locals.extend(lowerer.extra_locals);

    IrFunction {
        id: func.id,
        name: func.name.clone(),
        params,
        return_type: func.return_type,
        is_exported,
        locals,
        blocks: lowerer.blocks,
    }
}

struct FunctionLowerer {
    next_temp: u32,
    next_local: u32,
    next_block: u32,
    extra_locals: Vec<IrLocal>,
    blocks: Vec<IrBlock>,
    current_id: BlockId,
    current_label: String,
    current_insts: Vec<IrInst>,
}

impl FunctionLowerer {
    fn new(next_local: u32) -> Self {
        Self {
            next_temp: 0,
            next_local,
            next_block: 1,
            extra_locals: Vec::new(),
            blocks: Vec::new(),
            current_id: BlockId(0),
            current_label: "start".to_string(),
            current_insts: Vec::new(),
        }
    }

    fn alloc_temp(&mut self) -> TempId {
        let id = TempId(self.next_temp);
        self.next_temp += 1;
        id
    }

    fn alloc_local(&mut self, ty: TypeId) -> LocalId {
        let id = LocalId::new(self.next_local);
        self.next_local += 1;
        self.extra_locals.push(IrLocal { id, ty });
        id
    }

    fn alloc_block(&mut self) -> (BlockId, String) {
        let id = BlockId(self.next_block);
        self.next_block += 1;
        (id, format!("b{}", id.0))
    }

    fn seal_block(&mut self, terminator: IrTerminator) {
        self.blocks.push(IrBlock {
            id: self.current_id,
            label: std::mem::take(&mut self.current_label),
            instructions: std::mem::take(&mut self.current_insts),
            terminator,
        });
    }

    fn switch_block(&mut self, id: BlockId, label: String) {
        self.current_id = id;
        self.current_label = label;
    }

    fn lower_block(&mut self, block: &TypedBlock) -> IrValue {
        for stmt in &block.stmts {
            self.lower_stmt(stmt);
        }
        match &block.tail {
            Some(tail) => self.lower_expr(tail),
            None => IrValue::Unit,
        }
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        match stmt {
            TypedStmt::Init { local, value } | TypedStmt::Assign { local, value } => {
                let lowered = self.lower_expr(value);
                if value.ty != TypeId::UNIT {
                    self.current_insts.push(IrInst::Store {
                        ty: value.ty,
                        value: lowered,
                        local: *local,
                    });
                }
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
            TypedExprKind::UnitLit => IrValue::Unit,
            TypedExprKind::Local(local) => {
                if expr.ty == TypeId::UNIT {
                    return IrValue::Unit;
                }
                let dst = self.alloc_temp();
                self.current_insts.push(IrInst::Load {
                    dst,
                    ty: expr.ty,
                    local: *local,
                });
                IrValue::Temp(dst)
            }
            TypedExprKind::Call { callee, args } => {
                let mut lowered_args = Vec::new();
                for arg in args {
                    let value = self.lower_expr(arg);
                    if arg.ty != TypeId::UNIT {
                        lowered_args.push((arg.ty, value));
                    }
                }
                if expr.ty == TypeId::UNIT {
                    self.current_insts.push(IrInst::Call {
                        dst: None,
                        ty: expr.ty,
                        callee: *callee,
                        args: lowered_args,
                    });
                    IrValue::Unit
                } else {
                    let dst = self.alloc_temp();
                    self.current_insts.push(IrInst::Call {
                        dst: Some(dst),
                        ty: expr.ty,
                        callee: *callee,
                        args: lowered_args,
                    });
                    IrValue::Temp(dst)
                }
            }
            TypedExprKind::Unary { op, operand } => {
                let value = self.lower_expr(operand);
                let dst = self.alloc_temp();
                match op {
                    TypedUnaryOp::Neg => {
                        self.current_insts.push(IrInst::Neg {
                            dst,
                            ty: expr.ty,
                            operand: value,
                        });
                    }
                    TypedUnaryOp::Not => {
                        self.current_insts.push(IrInst::Not {
                            dst,
                            ty: expr.ty,
                            operand: value,
                        });
                    }
                }
                IrValue::Temp(dst)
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
                    TypedBinaryOp::Eq => IrBinOp::Eq,
                    TypedBinaryOp::Ne => IrBinOp::Ne,
                    TypedBinaryOp::Lt => IrBinOp::Lt,
                    TypedBinaryOp::Le => IrBinOp::Le,
                    TypedBinaryOp::Gt => IrBinOp::Gt,
                    TypedBinaryOp::Ge => IrBinOp::Ge,
                };
                let dst = self.alloc_temp();
                self.current_insts.push(IrInst::Binary {
                    dst,
                    ty: expr.ty,
                    op: ir_op,
                    lhs: lhs_val,
                    rhs: rhs_val,
                });
                IrValue::Temp(dst)
            }
            TypedExprKind::Logical { op, lhs, rhs } => {
                let result_slot = self.alloc_local(TypeId::BOOL);
                let (rhs_id, rhs_label) = self.alloc_block();
                let (end_id, end_label) = self.alloc_block();

                let lhs_val = self.lower_expr(lhs);
                self.current_insts.push(IrInst::Store {
                    ty: TypeId::BOOL,
                    value: lhs_val,
                    local: result_slot,
                });

                let branch = match op {
                    TypedLogicalOp::And => IrTerminator::Jnz {
                        cond: lhs_val,
                        then_block: rhs_id,
                        else_block: end_id,
                    },
                    TypedLogicalOp::Or => IrTerminator::Jnz {
                        cond: lhs_val,
                        then_block: end_id,
                        else_block: rhs_id,
                    },
                };
                self.seal_block(branch);

                self.switch_block(rhs_id, rhs_label);
                let rhs_val = self.lower_expr(rhs);
                self.current_insts.push(IrInst::Store {
                    ty: TypeId::BOOL,
                    value: rhs_val,
                    local: result_slot,
                });
                self.seal_block(IrTerminator::Jmp(end_id));

                self.switch_block(end_id, end_label);
                let dst = self.alloc_temp();
                self.current_insts.push(IrInst::Load {
                    dst,
                    ty: TypeId::BOOL,
                    local: result_slot,
                });
                IrValue::Temp(dst)
            }
            TypedExprKind::Block(block) => self.lower_block(block),
            TypedExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                if expr.ty == TypeId::UNIT {
                    let (then_id, then_label) = self.alloc_block();
                    let cond_val = self.lower_expr(condition);

                    match else_branch {
                        Some(else_expr) => {
                            let (else_id, else_label) = self.alloc_block();
                            let (end_id, end_label) = self.alloc_block();
                            self.seal_block(IrTerminator::Jnz {
                                cond: cond_val,
                                then_block: then_id,
                                else_block: else_id,
                            });

                            self.switch_block(then_id, then_label);
                            let _ = self.lower_block(then_branch);
                            self.seal_block(IrTerminator::Jmp(end_id));

                            self.switch_block(else_id, else_label);
                            let _ = self.lower_expr(else_expr);
                            self.seal_block(IrTerminator::Jmp(end_id));

                            self.switch_block(end_id, end_label);
                        }
                        None => {
                            let (end_id, end_label) = self.alloc_block();
                            self.seal_block(IrTerminator::Jnz {
                                cond: cond_val,
                                then_block: then_id,
                                else_block: end_id,
                            });

                            self.switch_block(then_id, then_label);
                            let _ = self.lower_block(then_branch);
                            self.seal_block(IrTerminator::Jmp(end_id));

                            self.switch_block(end_id, end_label);
                        }
                    }

                    return IrValue::Unit;
                }

                let else_expr = else_branch
                    .as_ref()
                    .expect("non-unit if expression has else branch");
                let result_slot = self.alloc_local(expr.ty);
                let (then_id, then_label) = self.alloc_block();
                let (else_id, else_label) = self.alloc_block();
                let (end_id, end_label) = self.alloc_block();

                let cond_val = self.lower_expr(condition);
                self.seal_block(IrTerminator::Jnz {
                    cond: cond_val,
                    then_block: then_id,
                    else_block: else_id,
                });

                self.switch_block(then_id, then_label);
                let then_val = self.lower_block(then_branch);
                self.current_insts.push(IrInst::Store {
                    ty: expr.ty,
                    value: then_val,
                    local: result_slot,
                });
                self.seal_block(IrTerminator::Jmp(end_id));

                self.switch_block(else_id, else_label);
                let else_val = self.lower_expr(else_expr);
                self.current_insts.push(IrInst::Store {
                    ty: expr.ty,
                    value: else_val,
                    local: result_slot,
                });
                self.seal_block(IrTerminator::Jmp(end_id));

                self.switch_block(end_id, end_label);
                let dst = self.alloc_temp();
                self.current_insts.push(IrInst::Load {
                    dst,
                    ty: expr.ty,
                    local: result_slot,
                });
                IrValue::Temp(dst)
            }
        }
    }
}
