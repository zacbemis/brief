use crate::common::{FuncId, LocalId, TypeId, TypeTable};
use crate::frontend::sema::{
    TypedBinaryOp, TypedBlock, TypedExpr, TypedExprKind, TypedForKind, TypedFunction,
    TypedLogicalOp, TypedProgram, TypedStmt, TypedUnaryOp,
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
    if !lowerer.current_terminated {
        lowerer.seal_block(IrTerminator::Ret(result));
    }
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

struct LoopFrame {
    continue_block: BlockId,
    break_block: BlockId,
    broke: bool,
    continued: bool,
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
    current_terminated: bool,
    loop_stack: Vec<LoopFrame>,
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
            current_terminated: false,
            loop_stack: Vec::new(),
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
        if self.current_terminated {
            return;
        }
        self.blocks.push(IrBlock {
            id: self.current_id,
            label: std::mem::take(&mut self.current_label),
            instructions: std::mem::take(&mut self.current_insts),
            terminator,
        });
        self.current_terminated = true;
    }

    fn switch_block(&mut self, id: BlockId, label: String) {
        self.current_id = id;
        self.current_label = label;
        self.current_insts.clear();
        self.current_terminated = false;
    }

    fn lower_block(&mut self, block: &TypedBlock) -> IrValue {
        for stmt in &block.stmts {
            if self.current_terminated {
                break;
            }
            self.lower_stmt(stmt);
        }
        if self.current_terminated {
            return dummy_value(block.ty);
        }
        match &block.tail {
            Some(tail) => self.lower_expr(tail),
            None => IrValue::Unit,
        }
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        if self.current_terminated {
            return;
        }
        match stmt {
            TypedStmt::Init { local, value } | TypedStmt::Assign { local, value } => {
                let lowered = self.lower_expr(value);
                if !self.current_terminated && value.ty != TypeId::UNIT {
                    self.current_insts.push(IrInst::Store {
                        ty: value.ty,
                        value: lowered,
                        local: *local,
                    });
                }
            }
            TypedStmt::For { kind, body } => self.lower_for(kind, body),
            TypedStmt::Break => {
                let frame = self
                    .loop_stack
                    .last_mut()
                    .expect("break inside active loop");
                frame.broke = true;
                let target = frame.break_block;
                self.seal_block(IrTerminator::Jmp(target));
            }
            TypedStmt::Cont => {
                let frame = self.loop_stack.last_mut().expect("cont inside active loop");
                frame.continued = true;
                let target = frame.continue_block;
                self.seal_block(IrTerminator::Jmp(target));
            }
            TypedStmt::Ret(value) => {
                let ret_val = match value {
                    Some(expr) => self.lower_expr(expr),
                    None => IrValue::Unit,
                };
                if !self.current_terminated {
                    self.seal_block(IrTerminator::Ret(ret_val));
                }
            }
            TypedStmt::Expr(expr) => {
                let _ = self.lower_expr(expr);
            }
        }
    }

    fn lower_for(&mut self, kind: &TypedForKind, body: &TypedBlock) {
        match kind {
            TypedForKind::Infinite => {
                let (body_id, body_label) = self.alloc_block();
                let (exit_id, exit_label) = self.alloc_block();
                self.seal_block(IrTerminator::Jmp(body_id));

                self.loop_stack.push(LoopFrame {
                    continue_block: body_id,
                    break_block: exit_id,
                    broke: false,
                    continued: false,
                });

                self.switch_block(body_id, body_label);
                let _ = self.lower_block(body);
                if !self.current_terminated {
                    self.seal_block(IrTerminator::Jmp(body_id));
                }

                let frame = self.loop_stack.pop().expect("active loop frame");
                if frame.broke {
                    self.switch_block(exit_id, exit_label);
                }
            }
            TypedForKind::Cond(cond) => {
                let (cond_id, cond_label) = self.alloc_block();
                let (body_id, body_label) = self.alloc_block();
                let (exit_id, exit_label) = self.alloc_block();
                self.seal_block(IrTerminator::Jmp(cond_id));

                self.switch_block(cond_id, cond_label);
                let cond_val = self.lower_expr(cond);
                let cond_reached_branch = !self.current_terminated;
                if cond_reached_branch {
                    self.seal_block(IrTerminator::Jnz {
                        cond: cond_val,
                        then_block: body_id,
                        else_block: exit_id,
                    });
                }

                self.loop_stack.push(LoopFrame {
                    continue_block: cond_id,
                    break_block: exit_id,
                    broke: false,
                    continued: false,
                });

                if cond_reached_branch {
                    self.switch_block(body_id, body_label);
                    let _ = self.lower_block(body);
                    if !self.current_terminated {
                        self.seal_block(IrTerminator::Jmp(cond_id));
                    }
                }

                let frame = self.loop_stack.pop().expect("active loop frame");
                if cond_reached_branch || frame.broke {
                    self.switch_block(exit_id, exit_label);
                }
            }
            TypedForKind::Range {
                var,
                start,
                end,
                inclusive,
            } => {
                let start_val = self.lower_expr(start);
                if self.current_terminated {
                    return;
                }
                let end_val = self.lower_expr(end);
                if self.current_terminated {
                    return;
                }

                let end_local = self.alloc_local(TypeId::INT);
                self.current_insts.push(IrInst::Store {
                    ty: TypeId::INT,
                    value: start_val,
                    local: *var,
                });
                self.current_insts.push(IrInst::Store {
                    ty: TypeId::INT,
                    value: end_val,
                    local: end_local,
                });

                if *inclusive {
                    // Pre-check `start <= end` once, then step checks `var < end` BEFORE
                    // adding 1 so inclusive ranges ending at `i32::MAX` never wrap/overflow.
                    let (body_id, body_label) = self.alloc_block();
                    let (step_id, step_label) = self.alloc_block();
                    let (inc_id, inc_label) = self.alloc_block();
                    let (exit_id, exit_label) = self.alloc_block();

                    let init_cmp = self.alloc_temp();
                    self.current_insts.push(IrInst::Binary {
                        dst: init_cmp,
                        ty: TypeId::BOOL,
                        op: IrBinOp::Le,
                        lhs: start_val,
                        rhs: end_val,
                    });
                    self.seal_block(IrTerminator::Jnz {
                        cond: IrValue::Temp(init_cmp),
                        then_block: body_id,
                        else_block: exit_id,
                    });

                    self.loop_stack.push(LoopFrame {
                        continue_block: step_id,
                        break_block: exit_id,
                        broke: false,
                        continued: false,
                    });

                    self.switch_block(body_id, body_label);
                    let _ = self.lower_block(body);
                    let body_fell_through = !self.current_terminated;
                    if body_fell_through {
                        self.seal_block(IrTerminator::Jmp(step_id));
                    }

                    let frame = self.loop_stack.pop().expect("active loop frame");
                    if body_fell_through || frame.continued {
                        self.switch_block(step_id, step_label);
                        let cur = self.alloc_temp();
                        self.current_insts.push(IrInst::Load {
                            dst: cur,
                            ty: TypeId::INT,
                            local: *var,
                        });
                        let lim = self.alloc_temp();
                        self.current_insts.push(IrInst::Load {
                            dst: lim,
                            ty: TypeId::INT,
                            local: end_local,
                        });
                        let has_next = self.alloc_temp();
                        self.current_insts.push(IrInst::Binary {
                            dst: has_next,
                            ty: TypeId::BOOL,
                            op: IrBinOp::Lt,
                            lhs: IrValue::Temp(cur),
                            rhs: IrValue::Temp(lim),
                        });
                        self.seal_block(IrTerminator::Jnz {
                            cond: IrValue::Temp(has_next),
                            then_block: inc_id,
                            else_block: exit_id,
                        });

                        self.switch_block(inc_id, inc_label);
                        let next_val = self.alloc_temp();
                        self.current_insts.push(IrInst::Binary {
                            dst: next_val,
                            ty: TypeId::INT,
                            op: IrBinOp::Add,
                            lhs: IrValue::Temp(cur),
                            rhs: IrValue::ConstInt(1),
                        });
                        self.current_insts.push(IrInst::Store {
                            ty: TypeId::INT,
                            value: IrValue::Temp(next_val),
                            local: *var,
                        });
                        self.seal_block(IrTerminator::Jmp(body_id));
                    }

                    self.switch_block(exit_id, exit_label);
                } else {
                    let (cond_id, cond_label) = self.alloc_block();
                    let (body_id, body_label) = self.alloc_block();
                    let (step_id, step_label) = self.alloc_block();
                    let (exit_id, exit_label) = self.alloc_block();

                    self.seal_block(IrTerminator::Jmp(cond_id));

                    self.switch_block(cond_id, cond_label);
                    let cur = self.alloc_temp();
                    self.current_insts.push(IrInst::Load {
                        dst: cur,
                        ty: TypeId::INT,
                        local: *var,
                    });
                    let lim = self.alloc_temp();
                    self.current_insts.push(IrInst::Load {
                        dst: lim,
                        ty: TypeId::INT,
                        local: end_local,
                    });
                    let cmp = self.alloc_temp();
                    self.current_insts.push(IrInst::Binary {
                        dst: cmp,
                        ty: TypeId::BOOL,
                        op: IrBinOp::Lt,
                        lhs: IrValue::Temp(cur),
                        rhs: IrValue::Temp(lim),
                    });
                    self.seal_block(IrTerminator::Jnz {
                        cond: IrValue::Temp(cmp),
                        then_block: body_id,
                        else_block: exit_id,
                    });

                    self.loop_stack.push(LoopFrame {
                        continue_block: step_id,
                        break_block: exit_id,
                        broke: false,
                        continued: false,
                    });

                    self.switch_block(body_id, body_label);
                    let _ = self.lower_block(body);
                    let body_fell_through = !self.current_terminated;
                    if body_fell_through {
                        self.seal_block(IrTerminator::Jmp(step_id));
                    }

                    let frame = self.loop_stack.pop().expect("active loop frame");
                    if body_fell_through || frame.continued {
                        let (inc_id, inc_label) = self.alloc_block();
                        self.switch_block(step_id, step_label);
                        let cur_step = self.alloc_temp();
                        self.current_insts.push(IrInst::Load {
                            dst: cur_step,
                            ty: TypeId::INT,
                            local: *var,
                        });
                        let lim_step = self.alloc_temp();
                        self.current_insts.push(IrInst::Load {
                            dst: lim_step,
                            ty: TypeId::INT,
                            local: end_local,
                        });
                        let can_inc = self.alloc_temp();
                        self.current_insts.push(IrInst::Binary {
                            dst: can_inc,
                            ty: TypeId::BOOL,
                            op: IrBinOp::Lt,
                            lhs: IrValue::Temp(cur_step),
                            rhs: IrValue::Temp(lim_step),
                        });
                        self.seal_block(IrTerminator::Jnz {
                            cond: IrValue::Temp(can_inc),
                            then_block: inc_id,
                            else_block: exit_id,
                        });

                        self.switch_block(inc_id, inc_label);
                        let next_val = self.alloc_temp();
                        self.current_insts.push(IrInst::Binary {
                            dst: next_val,
                            ty: TypeId::INT,
                            op: IrBinOp::Add,
                            lhs: IrValue::Temp(cur_step),
                            rhs: IrValue::ConstInt(1),
                        });
                        self.current_insts.push(IrInst::Store {
                            ty: TypeId::INT,
                            value: IrValue::Temp(next_val),
                            local: *var,
                        });
                        self.seal_block(IrTerminator::Jmp(cond_id));
                    }

                    self.switch_block(exit_id, exit_label);
                }
            }
        }
    }

    fn lower_expr(&mut self, expr: &TypedExpr) -> IrValue {
        if self.current_terminated {
            return dummy_value(expr.ty);
        }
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
                    if self.current_terminated {
                        return dummy_value(expr.ty);
                    }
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
                if self.current_terminated {
                    return dummy_value(expr.ty);
                }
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
                if self.current_terminated {
                    return dummy_value(expr.ty);
                }
                let rhs_val = self.lower_expr(rhs);
                if self.current_terminated {
                    return dummy_value(expr.ty);
                }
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
                let lhs_val = self.lower_expr(lhs);
                if self.current_terminated {
                    return dummy_value(expr.ty);
                }

                let result_slot = self.alloc_local(TypeId::BOOL);
                let (rhs_id, rhs_label) = self.alloc_block();
                let (end_id, end_label) = self.alloc_block();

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
                if !self.current_terminated {
                    self.current_insts.push(IrInst::Store {
                        ty: TypeId::BOOL,
                        value: rhs_val,
                        local: result_slot,
                    });
                    self.seal_block(IrTerminator::Jmp(end_id));
                }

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
                let cond_val = self.lower_expr(condition);
                if self.current_terminated {
                    return dummy_value(expr.ty);
                }

                let needs_slot = expr.ty != TypeId::UNIT && expr.ty != TypeId::NEVER;
                let result_slot = needs_slot.then(|| self.alloc_local(expr.ty));
                let (then_id, then_label) = self.alloc_block();

                match else_branch {
                    Some(else_expr) => {
                        let (else_id, else_label) = self.alloc_block();
                        let (end_id, end_label) = self.alloc_block();
                        self.seal_block(IrTerminator::Jnz {
                            cond: cond_val,
                            then_block: then_id,
                            else_block: else_id,
                        });

                        let mut end_reachable = false;

                        self.switch_block(then_id, then_label);
                        let then_val = self.lower_block(then_branch);
                        if !self.current_terminated {
                            if let Some(slot) = result_slot {
                                self.current_insts.push(IrInst::Store {
                                    ty: expr.ty,
                                    value: then_val,
                                    local: slot,
                                });
                            }
                            self.seal_block(IrTerminator::Jmp(end_id));
                            end_reachable = true;
                        }

                        self.switch_block(else_id, else_label);
                        let else_val = self.lower_expr(else_expr);
                        if !self.current_terminated {
                            if let Some(slot) = result_slot {
                                self.current_insts.push(IrInst::Store {
                                    ty: expr.ty,
                                    value: else_val,
                                    local: slot,
                                });
                            }
                            self.seal_block(IrTerminator::Jmp(end_id));
                            end_reachable = true;
                        }

                        if !end_reachable {
                            return dummy_value(expr.ty);
                        }

                        self.switch_block(end_id, end_label);
                        if let Some(slot) = result_slot {
                            let dst = self.alloc_temp();
                            self.current_insts.push(IrInst::Load {
                                dst,
                                ty: expr.ty,
                                local: slot,
                            });
                            IrValue::Temp(dst)
                        } else {
                            IrValue::Unit
                        }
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
                        if !self.current_terminated {
                            self.seal_block(IrTerminator::Jmp(end_id));
                        }

                        self.switch_block(end_id, end_label);
                        IrValue::Unit
                    }
                }
            }
        }
    }
}

fn dummy_value(ty: TypeId) -> IrValue {
    match ty {
        TypeId::INT => IrValue::ConstInt(0),
        TypeId::BOOL => IrValue::ConstBool(false),
        _ => IrValue::Unit,
    }
}
