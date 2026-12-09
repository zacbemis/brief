use std::collections::HashMap;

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
    pub strings: Vec<String>,
    pub uses_str: bool,
    pub uses_str_eq: bool,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrConvOp {
    ExtUb,
    ExtSh,
    ExtUh,
    ExtSw,
    ExtUw,
    TruncLw,
    ExtS,
    TruncD,
    SwToF,
    UwToF,
    SlToF,
    UlToF,
    SToSi,
    SToUi,
    DToSi,
    DToUi,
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
    InitStr {
        local: LocalId,
        string_id: u32,
        len: u64,
    },
    StrEq {
        dst: TempId,
        lhs: IrValue,
        rhs: IrValue,
        negate: bool,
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
        operand_ty: TypeId,
        op: IrBinOp,
        lhs: IrValue,
        rhs: IrValue,
    },
    Convert {
        dst: TempId,
        dst_ty: TypeId,
        op: IrConvOp,
        value: IrValue,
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
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValue {
    ConstInt(i128),
    ConstFlt(u32),
    ConstDbl(u64),
    ConstChar(u32),
    ConstBool(bool),
    LocalAddr(LocalId),
    Unit,
    Temp(TempId),
}

pub fn lower(program: TypedProgram) -> IrProgram {
    let main_id = program.main_id;
    let types = program.types;
    let mut strings = Vec::new();
    let mut string_map = HashMap::new();
    let mut uses_str = false;
    let mut uses_str_eq = false;
    let functions = program
        .functions
        .iter()
        .map(|func| {
            lower_function(
                func,
                func.id == main_id,
                &types,
                &mut strings,
                &mut string_map,
                &mut uses_str,
                &mut uses_str_eq,
            )
        })
        .collect();

    IrProgram {
        types,
        strings,
        uses_str,
        uses_str_eq,
        functions,
    }
}

fn lower_function(
    func: &TypedFunction,
    is_exported: bool,
    types: &TypeTable,
    strings: &mut Vec<String>,
    string_map: &mut HashMap<String, u32>,
    uses_str: &mut bool,
    uses_str_eq: &mut bool,
) -> IrFunction {
    if func.return_type == TypeId::STR
        || func.params.iter().any(|p| p.ty == TypeId::STR)
        || func.locals.iter().any(|l| l.ty == TypeId::STR)
    {
        *uses_str = true;
    }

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

    let mut lowerer = FunctionLowerer::new(
        func.local_count,
        types,
        strings,
        string_map,
        uses_str,
        uses_str_eq,
    );
    let result = lowerer.lower_fn_body(&func.body);
    if !lowerer.is_terminated() {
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

struct OpenBlock {
    id: BlockId,
    instructions: Vec<IrInst>,
}

struct FunctionLowerer<'a> {
    types: &'a TypeTable,
    strings: &'a mut Vec<String>,
    string_map: &'a mut HashMap<String, u32>,
    uses_str: &'a mut bool,
    uses_str_eq: &'a mut bool,
    next_temp: u32,
    next_local: u32,
    next_block: u32,
    extra_locals: Vec<IrLocal>,
    blocks: Vec<IrBlock>,
    current: Option<OpenBlock>,
    loop_stack: Vec<LoopFrame>,
}

impl<'a> FunctionLowerer<'a> {
    fn new(
        next_local: u32,
        types: &'a TypeTable,
        strings: &'a mut Vec<String>,
        string_map: &'a mut HashMap<String, u32>,
        uses_str: &'a mut bool,
        uses_str_eq: &'a mut bool,
    ) -> Self {
        Self {
            types,
            strings,
            string_map,
            uses_str,
            uses_str_eq,
            next_temp: 0,
            next_local,
            next_block: 1,
            extra_locals: Vec::new(),
            blocks: Vec::new(),
            current: Some(OpenBlock {
                id: BlockId(0),
                instructions: Vec::new(),
            }),
            loop_stack: Vec::new(),
        }
    }

    fn is_terminated(&self) -> bool {
        self.current.is_none()
    }

    fn push_inst(&mut self, inst: IrInst) {
        if let Some(block) = &mut self.current {
            block.instructions.push(inst);
        }
    }

    fn intern_string(&mut self, value: &str) -> u32 {
        *self.uses_str = true;
        if let Some(&id) = self.string_map.get(value) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.strings.push(value.to_string());
        self.string_map.insert(value.to_string(), id);
        id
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

    fn alloc_block(&mut self) -> BlockId {
        let id = BlockId(self.next_block);
        self.next_block += 1;
        id
    }

    fn seal_block(&mut self, terminator: IrTerminator) {
        if let Some(block) = self.current.take() {
            self.blocks.push(IrBlock {
                id: block.id,
                instructions: block.instructions,
                terminator,
            });
        }
    }

    fn switch_block(&mut self, id: BlockId) {
        debug_assert!(
            self.current.is_none(),
            "switching away from an unsealed basic block"
        );
        self.current = Some(OpenBlock {
            id,
            instructions: Vec::new(),
        });
    }

    fn lower_fn_body(&mut self, block: &TypedBlock) -> IrValue {
        for stmt in &block.stmts {
            if self.is_terminated() {
                break;
            }
            self.lower_stmt(stmt);
        }
        if self.is_terminated() {
            return dummy_value(block.ty);
        }
        match &block.tail {
            Some(tail) => self.lower_expr_no_str_alias(tail),
            None => IrValue::Unit,
        }
    }

    fn lower_block(&mut self, block: &TypedBlock) -> IrValue {
        for stmt in &block.stmts {
            if self.is_terminated() {
                break;
            }
            self.lower_stmt(stmt);
        }
        if self.is_terminated() {
            return dummy_value(block.ty);
        }
        match &block.tail {
            Some(tail) => self.lower_expr(tail),
            None => IrValue::Unit,
        }
    }

    /// Lowers an expression when no subsequent evaluation can mutate a `str` local
    /// before the returned value is consumed (e.g. `ret s`, rhs of `==`, direct store).
    fn lower_expr_no_str_alias(&mut self, expr: &TypedExpr) -> IrValue {
        if self.is_terminated() {
            return dummy_value(expr.ty);
        }
        if let TypedExprKind::Local(local) = expr.kind
            && expr.ty == TypeId::STR
        {
            return IrValue::LocalAddr(local);
        }
        self.lower_expr(expr)
    }

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        if self.is_terminated() {
            return;
        }
        match stmt {
            TypedStmt::Init { local, value } | TypedStmt::Assign { local, value } => {
                if value.ty == TypeId::STR {
                    match &value.kind {
                        TypedExprKind::StrLit(s) => {
                            let string_id = self.intern_string(s);
                            self.push_inst(IrInst::InitStr {
                                local: *local,
                                string_id,
                                len: s.len() as u64,
                            });
                            return;
                        }
                        TypedExprKind::Local(src) => {
                            if src != local {
                                self.push_inst(IrInst::Store {
                                    ty: TypeId::STR,
                                    value: IrValue::LocalAddr(*src),
                                    local: *local,
                                });
                            }
                            return;
                        }
                        _ => {}
                    }
                }
                let lowered = self.lower_expr(value);
                if !self.is_terminated() && value.ty != TypeId::UNIT {
                    self.push_inst(IrInst::Store {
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
                    Some(expr) => self.lower_expr_no_str_alias(expr),
                    None => IrValue::Unit,
                };
                if !self.is_terminated() {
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
                let body_id = self.alloc_block();
                let exit_id = self.alloc_block();
                self.seal_block(IrTerminator::Jmp(body_id));

                self.loop_stack.push(LoopFrame {
                    continue_block: body_id,
                    break_block: exit_id,
                    broke: false,
                    continued: false,
                });

                self.switch_block(body_id);
                let _ = self.lower_block(body);
                if !self.is_terminated() {
                    self.seal_block(IrTerminator::Jmp(body_id));
                }

                let frame = self.loop_stack.pop().expect("active loop frame");
                if frame.broke {
                    self.switch_block(exit_id);
                }
            }
            TypedForKind::Cond(cond) => {
                let cond_id = self.alloc_block();
                let body_id = self.alloc_block();
                let exit_id = self.alloc_block();
                self.seal_block(IrTerminator::Jmp(cond_id));

                self.switch_block(cond_id);
                let cond_val = self.lower_expr(cond);
                let cond_reached_branch = !self.is_terminated();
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
                    self.switch_block(body_id);
                    let _ = self.lower_block(body);
                    if !self.is_terminated() {
                        self.seal_block(IrTerminator::Jmp(cond_id));
                    }
                }

                let frame = self.loop_stack.pop().expect("active loop frame");
                if cond_reached_branch || frame.broke {
                    self.switch_block(exit_id);
                }
            }
            TypedForKind::Range {
                var,
                start,
                end,
                inclusive,
            } => {
                let start_val = self.lower_expr(start);
                if self.is_terminated() {
                    return;
                }
                let end_val = self.lower_expr(end);
                if self.is_terminated() {
                    return;
                }

                let var_ty = start.ty;
                let end_local = self.alloc_local(var_ty);
                self.push_inst(IrInst::Store {
                    ty: var_ty,
                    value: start_val,
                    local: *var,
                });
                self.push_inst(IrInst::Store {
                    ty: var_ty,
                    value: end_val,
                    local: end_local,
                });

                if *inclusive {
                    // Pre-check `start <= end` once, then step checks `var < end` BEFORE
                    // adding 1 so inclusive ranges ending at the type's MAX never wrap/overflow.
                    let body_id = self.alloc_block();
                    let step_id = self.alloc_block();
                    let inc_id = self.alloc_block();
                    let exit_id = self.alloc_block();

                    let init_cmp = self.alloc_temp();
                    self.push_inst(IrInst::Binary {
                        dst: init_cmp,
                        ty: TypeId::BLN,
                        operand_ty: var_ty,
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

                    self.switch_block(body_id);
                    let _ = self.lower_block(body);
                    let body_fell_through = !self.is_terminated();
                    if body_fell_through {
                        self.seal_block(IrTerminator::Jmp(step_id));
                    }

                    let frame = self.loop_stack.pop().expect("active loop frame");
                    if body_fell_through || frame.continued {
                        self.switch_block(step_id);
                        let cur = self.alloc_temp();
                        self.push_inst(IrInst::Load {
                            dst: cur,
                            ty: var_ty,
                            local: *var,
                        });
                        let lim = self.alloc_temp();
                        self.push_inst(IrInst::Load {
                            dst: lim,
                            ty: var_ty,
                            local: end_local,
                        });
                        let has_next = self.alloc_temp();
                        self.push_inst(IrInst::Binary {
                            dst: has_next,
                            ty: TypeId::BLN,
                            operand_ty: var_ty,
                            op: IrBinOp::Lt,
                            lhs: IrValue::Temp(cur),
                            rhs: IrValue::Temp(lim),
                        });
                        self.seal_block(IrTerminator::Jnz {
                            cond: IrValue::Temp(has_next),
                            then_block: inc_id,
                            else_block: exit_id,
                        });

                        self.switch_block(inc_id);
                        let next_val = self.alloc_temp();
                        self.push_inst(IrInst::Binary {
                            dst: next_val,
                            ty: var_ty,
                            operand_ty: var_ty,
                            op: IrBinOp::Add,
                            lhs: IrValue::Temp(cur),
                            rhs: IrValue::ConstInt(1),
                        });
                        self.push_inst(IrInst::Store {
                            ty: var_ty,
                            value: IrValue::Temp(next_val),
                            local: *var,
                        });
                        self.seal_block(IrTerminator::Jmp(body_id));
                    }

                    self.switch_block(exit_id);
                } else {
                    let cond_id = self.alloc_block();
                    let body_id = self.alloc_block();
                    let step_id = self.alloc_block();
                    let exit_id = self.alloc_block();

                    self.seal_block(IrTerminator::Jmp(cond_id));

                    self.switch_block(cond_id);
                    let cur = self.alloc_temp();
                    self.push_inst(IrInst::Load {
                        dst: cur,
                        ty: var_ty,
                        local: *var,
                    });
                    let lim = self.alloc_temp();
                    self.push_inst(IrInst::Load {
                        dst: lim,
                        ty: var_ty,
                        local: end_local,
                    });
                    let cmp = self.alloc_temp();
                    self.push_inst(IrInst::Binary {
                        dst: cmp,
                        ty: TypeId::BLN,
                        operand_ty: var_ty,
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

                    self.switch_block(body_id);
                    let _ = self.lower_block(body);
                    let body_fell_through = !self.is_terminated();
                    if body_fell_through {
                        self.seal_block(IrTerminator::Jmp(step_id));
                    }

                    let frame = self.loop_stack.pop().expect("active loop frame");
                    if body_fell_through || frame.continued {
                        let inc_id = self.alloc_block();
                        self.switch_block(step_id);
                        let cur_step = self.alloc_temp();
                        self.push_inst(IrInst::Load {
                            dst: cur_step,
                            ty: var_ty,
                            local: *var,
                        });
                        let lim_step = self.alloc_temp();
                        self.push_inst(IrInst::Load {
                            dst: lim_step,
                            ty: var_ty,
                            local: end_local,
                        });
                        let can_inc = self.alloc_temp();
                        self.push_inst(IrInst::Binary {
                            dst: can_inc,
                            ty: TypeId::BLN,
                            operand_ty: var_ty,
                            op: IrBinOp::Lt,
                            lhs: IrValue::Temp(cur_step),
                            rhs: IrValue::Temp(lim_step),
                        });
                        self.seal_block(IrTerminator::Jnz {
                            cond: IrValue::Temp(can_inc),
                            then_block: inc_id,
                            else_block: exit_id,
                        });

                        self.switch_block(inc_id);
                        let next_val = self.alloc_temp();
                        self.push_inst(IrInst::Binary {
                            dst: next_val,
                            ty: var_ty,
                            operand_ty: var_ty,
                            op: IrBinOp::Add,
                            lhs: IrValue::Temp(cur_step),
                            rhs: IrValue::ConstInt(1),
                        });
                        self.push_inst(IrInst::Store {
                            ty: var_ty,
                            value: IrValue::Temp(next_val),
                            local: *var,
                        });
                        self.seal_block(IrTerminator::Jmp(cond_id));
                    }

                    self.switch_block(exit_id);
                }
            }
        }
    }

    fn lower_expr(&mut self, expr: &TypedExpr) -> IrValue {
        if self.is_terminated() {
            return dummy_value(expr.ty);
        }
        match &expr.kind {
            TypedExprKind::IntLit(v) => IrValue::ConstInt(*v),
            TypedExprKind::FloatLit(bits) => match expr.ty {
                TypeId::FLT => IrValue::ConstFlt(*bits as u32),
                TypeId::DBL => IrValue::ConstDbl(*bits),
                _ => unreachable!("float literal with non-float type"),
            },
            TypedExprKind::BoolLit(v) => IrValue::ConstBool(*v),
            TypedExprKind::CharLit(v) => IrValue::ConstChar(*v),
            TypedExprKind::StrLit(s) => {
                let string_id = self.intern_string(s);
                let slot = self.alloc_local(TypeId::STR);
                self.push_inst(IrInst::InitStr {
                    local: slot,
                    string_id,
                    len: s.len() as u64,
                });
                IrValue::LocalAddr(slot)
            }
            TypedExprKind::UnitLit => IrValue::Unit,
            TypedExprKind::Local(local) => {
                if expr.ty == TypeId::UNIT {
                    return IrValue::Unit;
                }
                if expr.ty == TypeId::STR {
                    // Copy the 16-byte string descriptor into a fresh slot so later mutations
                    // to the source local cannot alias this expression's value.
                    let copy_slot = self.alloc_local(TypeId::STR);
                    self.push_inst(IrInst::Store {
                        ty: TypeId::STR,
                        value: IrValue::LocalAddr(*local),
                        local: copy_slot,
                    });
                    return IrValue::LocalAddr(copy_slot);
                }
                let dst = self.alloc_temp();
                self.push_inst(IrInst::Load {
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
                    if self.is_terminated() {
                        return dummy_value(expr.ty);
                    }
                    if arg.ty != TypeId::UNIT {
                        lowered_args.push((arg.ty, value));
                    }
                }
                if expr.ty == TypeId::UNIT {
                    self.push_inst(IrInst::Call {
                        dst: None,
                        ty: expr.ty,
                        callee: *callee,
                        args: lowered_args,
                    });
                    IrValue::Unit
                } else {
                    let dst = self.alloc_temp();
                    self.push_inst(IrInst::Call {
                        dst: Some(dst),
                        ty: expr.ty,
                        callee: *callee,
                        args: lowered_args,
                    });
                    IrValue::Temp(dst)
                }
            }
            TypedExprKind::Cast {
                expr: inner,
                target,
            } => {
                let value = self.lower_expr(inner);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                self.lower_cast(value, inner.ty, *target)
            }
            TypedExprKind::Unary { op, operand } => {
                let value = self.lower_expr(operand);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                let dst = self.alloc_temp();
                match op {
                    TypedUnaryOp::Neg => {
                        self.push_inst(IrInst::Neg {
                            dst,
                            ty: expr.ty,
                            operand: value,
                        });
                        self.normalize_subword(IrValue::Temp(dst), expr.ty)
                    }
                    TypedUnaryOp::Not => {
                        self.push_inst(IrInst::Not {
                            dst,
                            ty: expr.ty,
                            operand: value,
                        });
                        IrValue::Temp(dst)
                    }
                }
            }
            TypedExprKind::Binary { op, lhs, rhs } => {
                if lhs.ty == TypeId::STR {
                    let lhs_val = if is_pure_str_operand(rhs) {
                        self.lower_expr_no_str_alias(lhs)
                    } else {
                        self.lower_expr(lhs)
                    };
                    if self.is_terminated() {
                        return dummy_value(expr.ty);
                    }
                    let rhs_val = self.lower_expr_no_str_alias(rhs);
                    if self.is_terminated() {
                        return dummy_value(expr.ty);
                    }
                    let negate = match op {
                        TypedBinaryOp::Eq => false,
                        TypedBinaryOp::Ne => true,
                        _ => unreachable!("unsupported binary op on `str`"),
                    };
                    *self.uses_str = true;
                    *self.uses_str_eq = true;
                    let dst = self.alloc_temp();
                    self.push_inst(IrInst::StrEq {
                        dst,
                        lhs: lhs_val,
                        rhs: rhs_val,
                        negate,
                    });
                    return IrValue::Temp(dst);
                }

                let lhs_val = self.lower_expr(lhs);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                let rhs_val = self.lower_expr(rhs);
                if self.is_terminated() {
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
                self.push_inst(IrInst::Binary {
                    dst,
                    ty: expr.ty,
                    operand_ty: lhs.ty,
                    op: ir_op,
                    lhs: lhs_val,
                    rhs: rhs_val,
                });
                let is_arith = matches!(
                    op,
                    TypedBinaryOp::Add
                        | TypedBinaryOp::Sub
                        | TypedBinaryOp::Mul
                        | TypedBinaryOp::Div
                        | TypedBinaryOp::Rem
                );
                if is_arith {
                    self.normalize_subword(IrValue::Temp(dst), expr.ty)
                } else {
                    IrValue::Temp(dst)
                }
            }
            TypedExprKind::Logical { op, lhs, rhs } => {
                let lhs_val = self.lower_expr(lhs);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }

                let result_slot = self.alloc_local(TypeId::BLN);
                let rhs_id = self.alloc_block();
                let end_id = self.alloc_block();

                self.push_inst(IrInst::Store {
                    ty: TypeId::BLN,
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

                self.switch_block(rhs_id);
                let rhs_val = self.lower_expr(rhs);
                if !self.is_terminated() {
                    self.push_inst(IrInst::Store {
                        ty: TypeId::BLN,
                        value: rhs_val,
                        local: result_slot,
                    });
                    self.seal_block(IrTerminator::Jmp(end_id));
                }

                self.switch_block(end_id);
                let dst = self.alloc_temp();
                self.push_inst(IrInst::Load {
                    dst,
                    ty: TypeId::BLN,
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
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }

                let needs_slot = expr.ty != TypeId::UNIT && expr.ty != TypeId::NEVER;
                let result_slot = needs_slot.then(|| self.alloc_local(expr.ty));
                let then_id = self.alloc_block();

                match else_branch {
                    Some(else_expr) => {
                        let else_id = self.alloc_block();
                        let end_id = self.alloc_block();
                        self.seal_block(IrTerminator::Jnz {
                            cond: cond_val,
                            then_block: then_id,
                            else_block: else_id,
                        });

                        let mut end_reachable = false;

                        self.switch_block(then_id);
                        let then_val = self.lower_block(then_branch);
                        if !self.is_terminated() {
                            if let Some(slot) = result_slot {
                                self.push_inst(IrInst::Store {
                                    ty: expr.ty,
                                    value: then_val,
                                    local: slot,
                                });
                            }
                            self.seal_block(IrTerminator::Jmp(end_id));
                            end_reachable = true;
                        }

                        self.switch_block(else_id);
                        let else_val = self.lower_expr(else_expr);
                        if !self.is_terminated() {
                            if let Some(slot) = result_slot {
                                self.push_inst(IrInst::Store {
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

                        self.switch_block(end_id);
                        if let Some(slot) = result_slot {
                            if expr.ty == TypeId::STR {
                                IrValue::LocalAddr(slot)
                            } else {
                                let dst = self.alloc_temp();
                                self.push_inst(IrInst::Load {
                                    dst,
                                    ty: expr.ty,
                                    local: slot,
                                });
                                IrValue::Temp(dst)
                            }
                        } else {
                            IrValue::Unit
                        }
                    }
                    None => {
                        let end_id = self.alloc_block();
                        self.seal_block(IrTerminator::Jnz {
                            cond: cond_val,
                            then_block: then_id,
                            else_block: end_id,
                        });

                        self.switch_block(then_id);
                        let _ = self.lower_block(then_branch);
                        if !self.is_terminated() {
                            self.seal_block(IrTerminator::Jmp(end_id));
                        }

                        self.switch_block(end_id);
                        IrValue::Unit
                    }
                }
            }
        }
    }

    fn normalize_subword(&mut self, value: IrValue, ty: TypeId) -> IrValue {
        let op = match ty {
            TypeId::BYT => IrConvOp::ExtUb,
            TypeId::SHT => IrConvOp::ExtSh,
            TypeId::USHT => IrConvOp::ExtUh,
            _ => return value,
        };
        let dst = self.alloc_temp();
        self.push_inst(IrInst::Convert {
            dst,
            dst_ty: ty,
            op,
            value,
        });
        IrValue::Temp(dst)
    }

    fn emit_trap_unless(&mut self, cond: IrValue) {
        let ok_id = self.alloc_block();
        let trap_id = self.alloc_block();
        self.seal_block(IrTerminator::Jnz {
            cond,
            then_block: ok_id,
            else_block: trap_id,
        });
        self.switch_block(trap_id);
        self.seal_block(IrTerminator::Trap);
        self.switch_block(ok_id);
    }

    fn lower_cast(&mut self, value: IrValue, src_ty: TypeId, dst_ty: TypeId) -> IrValue {
        if src_ty == dst_ty {
            return value;
        }
        let src_type = *self.types.get(src_ty);
        let dst_type = *self.types.get(dst_ty);

        // chr <-> uint
        if src_ty == TypeId::CHR && dst_ty == TypeId::UINT {
            return value;
        }
        if src_ty == TypeId::UINT && dst_ty == TypeId::CHR {
            let surr_id = self.alloc_block();
            let high_id = self.alloc_block();
            let ok_id = self.alloc_block();
            let trap_id = self.alloc_block();

            let le_max = self.alloc_temp();
            self.push_inst(IrInst::Binary {
                dst: le_max,
                ty: TypeId::BLN,
                operand_ty: TypeId::UINT,
                op: IrBinOp::Le,
                lhs: value,
                rhs: IrValue::ConstInt(0x10_FFFF),
            });
            self.seal_block(IrTerminator::Jnz {
                cond: IrValue::Temp(le_max),
                then_block: surr_id,
                else_block: trap_id,
            });

            self.switch_block(surr_id);
            let lt_surr = self.alloc_temp();
            self.push_inst(IrInst::Binary {
                dst: lt_surr,
                ty: TypeId::BLN,
                operand_ty: TypeId::UINT,
                op: IrBinOp::Lt,
                lhs: value,
                rhs: IrValue::ConstInt(0xD800),
            });
            self.seal_block(IrTerminator::Jnz {
                cond: IrValue::Temp(lt_surr),
                then_block: ok_id,
                else_block: high_id,
            });

            self.switch_block(high_id);
            let gt_surr = self.alloc_temp();
            self.push_inst(IrInst::Binary {
                dst: gt_surr,
                ty: TypeId::BLN,
                operand_ty: TypeId::UINT,
                op: IrBinOp::Gt,
                lhs: value,
                rhs: IrValue::ConstInt(0xDFFF),
            });
            self.seal_block(IrTerminator::Jnz {
                cond: IrValue::Temp(gt_surr),
                then_block: ok_id,
                else_block: trap_id,
            });

            self.switch_block(trap_id);
            self.seal_block(IrTerminator::Trap);

            self.switch_block(ok_id);
            return value;
        }

        // int -> int (checked narrowing + sign/zero extension)
        if src_type.is_int() && dst_type.is_int() {
            let (src_min, src_max) = src_type.int_bounds().expect("int bounds");
            let (dst_min, dst_max) = dst_type.int_bounds().expect("int bounds");
            if src_min < dst_min {
                let ok_min = self.alloc_temp();
                self.push_inst(IrInst::Binary {
                    dst: ok_min,
                    ty: TypeId::BLN,
                    operand_ty: src_ty,
                    op: IrBinOp::Ge,
                    lhs: value,
                    rhs: IrValue::ConstInt(dst_min),
                });
                self.emit_trap_unless(IrValue::Temp(ok_min));
            }
            if src_max > dst_max {
                let ok_max = self.alloc_temp();
                self.push_inst(IrInst::Binary {
                    dst: ok_max,
                    ty: TypeId::BLN,
                    operand_ty: src_ty,
                    op: IrBinOp::Le,
                    lhs: value,
                    rhs: IrValue::ConstInt(dst_max),
                });
                self.emit_trap_unless(IrValue::Temp(ok_max));
            }

            let src_is_64 = src_type.size() == 8;
            let dst_is_64 = dst_type.size() == 8;
            return match (src_is_64, dst_is_64) {
                (false, true) => {
                    let op = if src_type.is_signed_int() {
                        IrConvOp::ExtSw
                    } else {
                        IrConvOp::ExtUw
                    };
                    let dst = self.alloc_temp();
                    self.push_inst(IrInst::Convert {
                        dst,
                        dst_ty,
                        op,
                        value,
                    });
                    IrValue::Temp(dst)
                }
                (true, false) => {
                    let dst = self.alloc_temp();
                    self.push_inst(IrInst::Convert {
                        dst,
                        dst_ty,
                        op: IrConvOp::TruncLw,
                        value,
                    });
                    self.normalize_subword(IrValue::Temp(dst), dst_ty)
                }
                (true, true) | (false, false) => value,
            };
        }

        // float -> float
        if src_type.is_float() && dst_type.is_float() {
            let op = match (src_ty, dst_ty) {
                (TypeId::FLT, TypeId::DBL) => IrConvOp::ExtS,
                (TypeId::DBL, TypeId::FLT) => IrConvOp::TruncD,
                _ => unreachable!(),
            };
            let dst = self.alloc_temp();
            self.push_inst(IrInst::Convert {
                dst,
                dst_ty,
                op,
                value,
            });
            return IrValue::Temp(dst);
        }

        // int -> float
        if src_type.is_int() && dst_type.is_float() {
            let op = match (src_type.size() == 8, src_type.is_signed_int()) {
                (false, true) => IrConvOp::SwToF,
                (false, false) => IrConvOp::UwToF,
                (true, true) => IrConvOp::SlToF,
                (true, false) => IrConvOp::UlToF,
            };
            let dst = self.alloc_temp();
            self.push_inst(IrInst::Convert {
                dst,
                dst_ty,
                op,
                value,
            });
            return IrValue::Temp(dst);
        }

        // float -> int (truncate toward zero, check range & NaN)
        if src_type.is_float() && dst_type.is_int() {
            let (low_op, low_bound, high_bound) = float_to_int_bounds(src_ty, dst_ty);
            let low_val = float_const(src_ty, low_bound);
            let high_val = float_const(src_ty, high_bound);

            let ok_low = self.alloc_temp();
            self.push_inst(IrInst::Binary {
                dst: ok_low,
                ty: TypeId::BLN,
                operand_ty: src_ty,
                op: low_op,
                lhs: value,
                rhs: low_val,
            });
            self.emit_trap_unless(IrValue::Temp(ok_low));

            let ok_high = self.alloc_temp();
            self.push_inst(IrInst::Binary {
                dst: ok_high,
                ty: TypeId::BLN,
                operand_ty: src_ty,
                op: IrBinOp::Lt,
                lhs: value,
                rhs: high_val,
            });
            self.emit_trap_unless(IrValue::Temp(ok_high));

            let op = match (src_ty, dst_type.is_signed_int()) {
                (TypeId::FLT, true) => IrConvOp::SToSi,
                (TypeId::FLT, false) => IrConvOp::SToUi,
                (TypeId::DBL, true) => IrConvOp::DToSi,
                (TypeId::DBL, false) => IrConvOp::DToUi,
                _ => unreachable!(),
            };
            let dst = self.alloc_temp();
            self.push_inst(IrInst::Convert {
                dst,
                dst_ty,
                op,
                value,
            });
            return IrValue::Temp(dst);
        }

        unreachable!("sema rejected unsupported cast `{src_type}` -> `{dst_type}`")
    }
}

fn is_pure_str_operand(expr: &TypedExpr) -> bool {
    matches!(
        expr.kind,
        TypedExprKind::StrLit(_) | TypedExprKind::Local(_)
    )
}

fn float_to_int_bounds(src_ty: TypeId, dst_ty: TypeId) -> (IrBinOp, f64, f64) {
    match (src_ty, dst_ty) {
        (_, TypeId::BYT) => (IrBinOp::Gt, -1.0, 256.0),
        (_, TypeId::SHT) => (IrBinOp::Gt, -32769.0, 32768.0),
        (_, TypeId::USHT) => (IrBinOp::Gt, -1.0, 65536.0),
        (TypeId::FLT, TypeId::INT) => (IrBinOp::Ge, -2_147_483_648.0, 2_147_483_648.0),
        (TypeId::DBL, TypeId::INT) => (IrBinOp::Gt, -2_147_483_649.0, 2_147_483_648.0),
        (_, TypeId::UINT) => (IrBinOp::Gt, -1.0, 4_294_967_296.0),
        (_, TypeId::LNG) => (
            IrBinOp::Ge,
            -9_223_372_036_854_775_808.0,
            9_223_372_036_854_775_808.0,
        ),
        (_, TypeId::ULNG) => (IrBinOp::Gt, -1.0, 18_446_744_073_709_551_616.0),
        _ => unreachable!("unexpected float-to-int conversion"),
    }
}

fn float_const(ty: TypeId, value: f64) -> IrValue {
    match ty {
        TypeId::FLT => IrValue::ConstFlt((value as f32).to_bits()),
        TypeId::DBL => IrValue::ConstDbl(value.to_bits()),
        _ => unreachable!(),
    }
}

fn dummy_value(ty: TypeId) -> IrValue {
    match ty {
        TypeId::BYT
        | TypeId::SHT
        | TypeId::USHT
        | TypeId::INT
        | TypeId::UINT
        | TypeId::LNG
        | TypeId::ULNG => IrValue::ConstInt(0),
        TypeId::BLN => IrValue::ConstBool(false),
        TypeId::FLT => IrValue::ConstFlt(0),
        TypeId::DBL => IrValue::ConstDbl(0),
        TypeId::CHR => IrValue::ConstChar(0),
        _ => IrValue::Unit,
    }
}
