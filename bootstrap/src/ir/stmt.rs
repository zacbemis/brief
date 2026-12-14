use crate::ir::builder::{FunctionLowerer, LoopFrame, dummy_value};
use crate::ir::inst::{IrBinOp, IrInst, IrTerminator, IrValue};
use crate::sema::{TypedAssignOp, TypedBlock, TypedForKind, TypedPlace, TypedPlaceKind, TypedStmt};
use crate::types::TypeId;

impl FunctionLowerer<'_> {
    pub(super) fn lower_fn_body(&mut self, block: &TypedBlock) -> IrValue {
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
            Some(tail) => self.lower_expr_no_alias(tail),
            None => IrValue::Unit,
        }
    }

    pub(super) fn lower_block(&mut self, block: &TypedBlock) -> IrValue {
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

    fn lower_stmt(&mut self, stmt: &TypedStmt) {
        if self.is_terminated() {
            return;
        }
        match stmt {
            TypedStmt::Init { local, ty, value } => {
                let place = TypedPlace {
                    kind: TypedPlaceKind::Local(*local),
                    ty: *ty,
                };
                self.lower_store_place(&place, value);
            }
            TypedStmt::Assign { target, op, value } => match op {
                TypedAssignOp::Assign => {
                    self.lower_store_place(target, value);
                }
                TypedAssignOp::Add
                | TypedAssignOp::Sub
                | TypedAssignOp::Mul
                | TypedAssignOp::Div
                | TypedAssignOp::Rem
                | TypedAssignOp::Bitwise(_) => {
                    let dst_addr = self.lower_place_addr(target);
                    if self.is_terminated() {
                        return;
                    }
                    let lhs_val = self.emit_load_addr(target.ty, dst_addr);
                    let rhs_val = self.lower_expr(value);
                    if self.is_terminated() {
                        return;
                    }
                    let res = if let TypedAssignOp::Bitwise(bitwise) = *op {
                        self.lower_bitwise(bitwise, target.ty, lhs_val, rhs_val, value.ty)
                    } else {
                        let ir_op = match op {
                            TypedAssignOp::Add => IrBinOp::Add,
                            TypedAssignOp::Sub => IrBinOp::Sub,
                            TypedAssignOp::Mul => IrBinOp::Mul,
                            TypedAssignOp::Div => IrBinOp::Div,
                            TypedAssignOp::Rem => IrBinOp::Rem,
                            _ => unreachable!(),
                        };
                        if matches!(ir_op, IrBinOp::Div | IrBinOp::Rem)
                            && self.types.get(target.ty).is_int()
                        {
                            self.lower_int_div_rem(ir_op, target.ty, lhs_val, rhs_val)
                        } else {
                            let dst = self.alloc_temp();
                            self.push_inst(IrInst::Binary {
                                dst,
                                ty: target.ty,
                                operand_ty: target.ty,
                                op: ir_op,
                                lhs: lhs_val,
                                rhs: rhs_val,
                            });
                            self.normalize_subword(IrValue::Temp(dst), target.ty)
                        }
                    };
                    if !self.is_terminated() {
                        self.emit_store_addr(target.ty, res, dst_addr);
                    }
                }
                TypedAssignOp::PtrAdd { elem_size } | TypedAssignOp::PtrSub { elem_size } => {
                    let dst_addr = self.lower_place_addr(target);
                    if self.is_terminated() {
                        return;
                    }
                    let base_ptr = self.emit_load_addr(target.ty, dst_addr);
                    let offset_val = self.lower_expr(value);
                    if self.is_terminated() {
                        return;
                    }
                    let is_sub = matches!(op, TypedAssignOp::PtrSub { .. });
                    let new_ptr = self.lower_ptr_arith(
                        is_sub, base_ptr, offset_val, value.ty, *elem_size, target.ty,
                    );
                    self.emit_store_addr(target.ty, new_ptr, dst_addr);
                }
            },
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
                    Some(expr) => self.lower_expr_no_alias(expr),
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
}
