use crate::ir::builder::{FunctionLowerer, dummy_value};
use crate::ir::inst::{IrBinOp, IrInst, IrTerminator, IrValue};
use crate::sema::{
    TypedBinaryOp, TypedBlock, TypedExpr, TypedExprKind, TypedLogicalOp, TypedPlace,
    TypedPlaceKind, TypedPtrOp, TypedStmt, TypedUnaryOp,
};
use crate::types::{Callee, TypeId};

// QBE rejects constant allocation sizes of 0x7fff_fff0 bytes or more.
const MAX_STACK_ALLOC_BYTES: u64 = 2_147_483_631;

impl FunctionLowerer<'_> {
    /// Lowers an expression when no subsequent evaluation can mutate an aggregate local
    /// before the returned value is consumed (e.g. `ret x`, direct store, field base).
    pub(super) fn lower_expr_no_alias(&mut self, expr: &TypedExpr) -> IrValue {
        if self.is_terminated() {
            return dummy_value(expr.ty);
        }
        match &expr.kind {
            TypedExprKind::Local(local) if self.types.is_aggregate(expr.ty) => {
                IrValue::LocalAddr(*local)
            }
            TypedExprKind::FieldAccess { .. } => self.lower_field_access(expr, false),
            TypedExprKind::Deref(ptr_expr) => self.lower_deref(ptr_expr, expr.ty, false),
            TypedExprKind::CastPtr(inner) => self.lower_expr_no_alias(inner),
            _ => self.lower_expr(expr),
        }
    }

    pub(super) fn lower_expr(&mut self, expr: &TypedExpr) -> IrValue {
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
            TypedExprKind::StrLit { value, from_callee } => {
                let string_id = self.intern_string(value);
                let ref_byt = self
                    .types
                    .lookup_ref(TypeId::BYT)
                    .expect("string literal constructor takes ref byt");
                self.emit_call(
                    *from_callee,
                    expr.ty,
                    vec![
                        (ref_byt, IrValue::StringAddr(string_id)),
                        (TypeId::ULNG, IrValue::ConstInt(value.len() as i128)),
                    ],
                )
            }
            TypedExprKind::UnitLit => IrValue::Unit,
            TypedExprKind::NullLit => IrValue::ConstInt(0),
            TypedExprKind::Trap => {
                self.seal_block(IrTerminator::Trap);
                IrValue::Unit
            }
            TypedExprKind::StackAlloc { elem_ty, count } => {
                self.lower_stack_alloc(expr.ty, *elem_ty, count)
            }
            TypedExprKind::Local(local) => {
                if self.types.is_zero_sized(expr.ty) {
                    return IrValue::Unit;
                }
                if self.types.is_aggregate(expr.ty) {
                    // Copy the aggregate into a fresh slot so later mutations
                    // to the source local cannot alias this expression's value.
                    let copy_slot = self.alloc_local(expr.ty);
                    self.push_inst(IrInst::Store {
                        ty: expr.ty,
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
                let mut later_pure = true;
                let mut borrow_safe = vec![false; args.len()];
                for idx in (0..args.len()).rev() {
                    borrow_safe[idx] = later_pure;
                    later_pure &= expr_is_pure(&args[idx]);
                }
                let mut lowered_args = Vec::new();
                for (idx, arg) in args.iter().enumerate() {
                    let value = if borrow_safe[idx] {
                        self.lower_expr_no_alias(arg)
                    } else {
                        self.lower_expr(arg)
                    };
                    if self.is_terminated() {
                        return dummy_value(expr.ty);
                    }
                    if !self.types.is_zero_sized(arg.ty) {
                        lowered_args.push((arg.ty, value));
                    }
                }
                self.emit_call(*callee, expr.ty, lowered_args)
            }
            TypedExprKind::ListLit {
                elem_ty,
                elements,
                from_callee,
            } => self.lower_list_lit(expr.ty, *elem_ty, elements, *from_callee),
            TypedExprKind::StructLit { ty, fields } => {
                if self.types.is_zero_sized(*ty) {
                    for field_expr in fields {
                        let _ = self.lower_expr(field_expr);
                        if self.is_terminated() {
                            return dummy_value(expr.ty);
                        }
                    }
                    return IrValue::Unit;
                }
                let slot = self.alloc_local(*ty);
                self.lower_struct_lit_into_addr(*ty, fields, IrValue::LocalAddr(slot));
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                IrValue::LocalAddr(slot)
            }
            TypedExprKind::FieldAccess { .. } => self.lower_field_access(expr, true),
            TypedExprKind::AddrOf(place) => self.lower_place_addr(place),
            TypedExprKind::Deref(ptr_expr) => self.lower_deref(ptr_expr, expr.ty, true),
            TypedExprKind::CastPtr(inner) => self.lower_expr(inner),
            TypedExprKind::PtrArith {
                op,
                base,
                offset,
                elem_size,
            } => {
                let base_val = self.lower_expr(base);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                let offset_val = self.lower_expr(offset);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                self.lower_ptr_arith(
                    *op == TypedPtrOp::Sub,
                    base_val,
                    offset_val,
                    offset.ty,
                    *elem_size,
                    expr.ty,
                )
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
            TypedExprKind::Hash(operand) => {
                let value = self.lower_expr(operand);
                if self.is_terminated() {
                    return dummy_value(expr.ty);
                }
                self.lower_hash(value, operand.ty)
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
                    TypedUnaryOp::BitNot => {
                        self.push_inst(IrInst::Binary {
                            dst,
                            ty: expr.ty,
                            operand_ty: expr.ty,
                            op: IrBinOp::Xor,
                            lhs: value,
                            rhs: IrValue::ConstInt(-1),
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
                    TypedBinaryOp::Bitwise(bitwise) => {
                        return self.lower_bitwise(*bitwise, lhs.ty, lhs_val, rhs_val, rhs.ty);
                    }
                    TypedBinaryOp::Eq => IrBinOp::Eq,
                    TypedBinaryOp::Ne => IrBinOp::Ne,
                    TypedBinaryOp::Lt => IrBinOp::Lt,
                    TypedBinaryOp::Le => IrBinOp::Le,
                    TypedBinaryOp::Gt => IrBinOp::Gt,
                    TypedBinaryOp::Ge => IrBinOp::Ge,
                };
                if matches!(ir_op, IrBinOp::Div | IrBinOp::Rem) && self.types.get(expr.ty).is_int()
                {
                    return self.lower_int_div_rem(ir_op, expr.ty, lhs_val, rhs_val);
                }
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

                let needs_slot = !self.types.is_zero_sized(expr.ty);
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
                            if self.types.is_aggregate(expr.ty) {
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

    fn emit_call(&mut self, callee: Callee, ty: TypeId, args: Vec<(TypeId, IrValue)>) -> IrValue {
        let dst = (!self.types.is_zero_sized(ty)).then(|| self.alloc_temp());
        self.push_inst(IrInst::Call {
            dst,
            ty,
            callee,
            args,
        });
        match dst {
            None => IrValue::Unit,
            Some(dst) if matches!(callee, Callee::Extern(_)) => {
                self.normalize_extern_return(IrValue::Temp(dst), ty)
            }
            Some(dst) => IrValue::Temp(dst),
        }
    }

    fn lower_list_lit(
        &mut self,
        ty: TypeId,
        elem_ty: TypeId,
        elements: &[TypedExpr],
        from_callee: Callee,
    ) -> IrValue {
        let n = elements.len() as u64;
        let buf = if n == 0 {
            IrValue::ConstInt(0)
        } else {
            let elem = self.types.get(elem_ty);
            let elem_size = u64::from(elem.size());
            if n > MAX_STACK_ALLOC_BYTES / elem_size {
                self.seal_block(IrTerminator::Trap);
                return dummy_value(ty);
            }
            let buf =
                self.emit_stack_alloc(elem.align(), IrValue::ConstInt(i128::from(n * elem_size)));
            for (i, element) in elements.iter().enumerate() {
                let value = self.lower_expr_no_alias(element);
                if self.is_terminated() {
                    return dummy_value(ty);
                }
                let addr = self.addr_at_offset(buf, (i as u64 * elem_size) as u32);
                self.emit_store_addr(elem_ty, value, addr);
            }
            buf
        };
        let ref_ty = self
            .types
            .lookup_ref(elem_ty)
            .expect("list constructor parameter type");
        self.emit_call(
            from_callee,
            ty,
            vec![
                (ref_ty, buf),
                (TypeId::ULNG, IrValue::ConstInt(i128::from(n))),
            ],
        )
    }

    fn lower_stack_alloc(&mut self, ty: TypeId, elem_ty: TypeId, count: &TypedExpr) -> IrValue {
        let elem = self.types.get(elem_ty);
        let elem_size = u64::from(elem.size());
        let align = elem.align();
        let max_count = MAX_STACK_ALLOC_BYTES / elem_size;

        if let TypedExprKind::IntLit(n) = count.kind {
            let n = n as u64;
            if n == 0 {
                return IrValue::ConstInt(0);
            }
            if n > max_count {
                self.seal_block(IrTerminator::Trap);
                return dummy_value(ty);
            }
            return self.emit_stack_alloc(align, IrValue::ConstInt(i128::from(n * elem_size)));
        }

        let count = self.lower_expr(count);
        if self.is_terminated() {
            return dummy_value(ty);
        }

        let result_slot = self.alloc_local(ty);
        let zero_id = self.alloc_block();
        let nonzero_id = self.alloc_block();
        let trap_id = self.alloc_block();
        let ok_id = self.alloc_block();
        let done_id = self.alloc_block();

        let is_zero = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst: is_zero,
            ty: TypeId::BLN,
            operand_ty: TypeId::ULNG,
            op: IrBinOp::Eq,
            lhs: count,
            rhs: IrValue::ConstInt(0),
        });
        self.seal_block(IrTerminator::Jnz {
            cond: IrValue::Temp(is_zero),
            then_block: zero_id,
            else_block: nonzero_id,
        });

        self.switch_block(zero_id);
        self.push_inst(IrInst::Store {
            ty,
            value: IrValue::ConstInt(0),
            local: result_slot,
        });
        self.seal_block(IrTerminator::Jmp(done_id));

        self.switch_block(nonzero_id);
        let too_large = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst: too_large,
            ty: TypeId::BLN,
            operand_ty: TypeId::ULNG,
            op: IrBinOp::Gt,
            lhs: count,
            rhs: IrValue::ConstInt(i128::from(max_count)),
        });
        self.seal_block(IrTerminator::Jnz {
            cond: IrValue::Temp(too_large),
            then_block: trap_id,
            else_block: ok_id,
        });

        self.switch_block(trap_id);
        self.seal_block(IrTerminator::Trap);

        self.switch_block(ok_id);
        let size = if elem_size == 1 {
            count
        } else {
            let dst = self.alloc_temp();
            self.push_inst(IrInst::Binary {
                dst,
                ty: TypeId::ULNG,
                operand_ty: TypeId::ULNG,
                op: IrBinOp::Mul,
                lhs: count,
                rhs: IrValue::ConstInt(i128::from(elem_size)),
            });
            IrValue::Temp(dst)
        };
        let addr = self.emit_stack_alloc(align, size);
        self.push_inst(IrInst::Store {
            ty,
            value: addr,
            local: result_slot,
        });
        self.seal_block(IrTerminator::Jmp(done_id));

        self.switch_block(done_id);
        let dst = self.alloc_temp();
        self.push_inst(IrInst::Load {
            dst,
            ty,
            local: result_slot,
        });
        IrValue::Temp(dst)
    }

    fn emit_stack_alloc(&mut self, align: u32, size: IrValue) -> IrValue {
        let dst = self.alloc_temp();
        self.push_inst(IrInst::StackAlloc { dst, align, size });
        IrValue::Temp(dst)
    }

    pub(super) fn lower_int_div_rem(
        &mut self,
        op: IrBinOp,
        ty: TypeId,
        lhs: IrValue,
        rhs: IrValue,
    ) -> IrValue {
        match rhs {
            IrValue::ConstInt(0) => {
                self.seal_block(IrTerminator::Trap);
                return dummy_value(ty);
            }
            IrValue::ConstInt(_) => {}
            _ => {
                let nz = self.alloc_temp();
                self.push_inst(IrInst::Binary {
                    dst: nz,
                    ty: TypeId::BLN,
                    operand_ty: ty,
                    op: IrBinOp::Ne,
                    lhs: rhs,
                    rhs: IrValue::ConstInt(0),
                });
                self.emit_trap_unless(IrValue::Temp(nz));
            }
        }

        if self.types.get(ty).is_signed_int() {
            let min_val = match ty {
                TypeId::SHT => i128::from(i16::MIN),
                TypeId::INT => i128::from(i32::MIN),
                TypeId::LNG => i128::from(i64::MIN),
                _ => unreachable!("unexpected signed integer type"),
            };
            match rhs {
                IrValue::ConstInt(c) if c != -1 => {}
                IrValue::ConstInt(_) => {
                    if lhs == IrValue::ConstInt(min_val) {
                        self.seal_block(IrTerminator::Trap);
                        return dummy_value(ty);
                    }
                    let not_min = self.alloc_temp();
                    self.push_inst(IrInst::Binary {
                        dst: not_min,
                        ty: TypeId::BLN,
                        operand_ty: ty,
                        op: IrBinOp::Ne,
                        lhs,
                        rhs: IrValue::ConstInt(min_val),
                    });
                    self.emit_trap_unless(IrValue::Temp(not_min));
                }
                _ => {
                    let check_min_id = self.alloc_block();
                    let ok_id = self.alloc_block();
                    let trap_id = self.alloc_block();

                    let is_neg_one = self.alloc_temp();
                    self.push_inst(IrInst::Binary {
                        dst: is_neg_one,
                        ty: TypeId::BLN,
                        operand_ty: ty,
                        op: IrBinOp::Eq,
                        lhs: rhs,
                        rhs: IrValue::ConstInt(-1),
                    });
                    self.seal_block(IrTerminator::Jnz {
                        cond: IrValue::Temp(is_neg_one),
                        then_block: check_min_id,
                        else_block: ok_id,
                    });

                    self.switch_block(check_min_id);
                    let not_min = self.alloc_temp();
                    self.push_inst(IrInst::Binary {
                        dst: not_min,
                        ty: TypeId::BLN,
                        operand_ty: ty,
                        op: IrBinOp::Ne,
                        lhs,
                        rhs: IrValue::ConstInt(min_val),
                    });
                    self.seal_block(IrTerminator::Jnz {
                        cond: IrValue::Temp(not_min),
                        then_block: ok_id,
                        else_block: trap_id,
                    });

                    self.switch_block(trap_id);
                    self.seal_block(IrTerminator::Trap);
                    self.switch_block(ok_id);
                }
            }
        }

        let dst = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst,
            ty,
            operand_ty: ty,
            op,
            lhs,
            rhs,
        });
        self.normalize_subword(IrValue::Temp(dst), ty)
    }
}

fn expr_is_pure(expr: &TypedExpr) -> bool {
    match &expr.kind {
        TypedExprKind::IntLit(_)
        | TypedExprKind::FloatLit(_)
        | TypedExprKind::CharLit(_)
        | TypedExprKind::BoolLit(_)
        | TypedExprKind::UnitLit
        | TypedExprKind::NullLit
        | TypedExprKind::Local(_)
        | TypedExprKind::Trap => true,
        TypedExprKind::StrLit { .. }
        | TypedExprKind::Call { .. }
        | TypedExprKind::ListLit { .. } => false,
        TypedExprKind::StackAlloc { count, .. } => expr_is_pure(count),
        TypedExprKind::AddrOf(place) => place_is_pure(place),
        TypedExprKind::Deref(inner)
        | TypedExprKind::CastPtr(inner)
        | TypedExprKind::Cast { expr: inner, .. }
        | TypedExprKind::Hash(inner)
        | TypedExprKind::Unary { operand: inner, .. } => expr_is_pure(inner),
        TypedExprKind::PtrArith { base, offset, .. } => expr_is_pure(base) && expr_is_pure(offset),
        TypedExprKind::StructLit { fields, .. } => fields.iter().all(expr_is_pure),
        TypedExprKind::FieldAccess { target, .. } => expr_is_pure(target),
        TypedExprKind::Binary { lhs, rhs, .. } | TypedExprKind::Logical { lhs, rhs, .. } => {
            expr_is_pure(lhs) && expr_is_pure(rhs)
        }
        TypedExprKind::Block(block) => block_is_pure(block),
        TypedExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_is_pure(condition)
                && block_is_pure(then_branch)
                && else_branch.as_deref().is_none_or(expr_is_pure)
        }
    }
}

fn place_is_pure(place: &TypedPlace) -> bool {
    match &place.kind {
        TypedPlaceKind::Local(_) => true,
        TypedPlaceKind::Deref(ptr) => expr_is_pure(ptr),
        TypedPlaceKind::Field { base, .. } => place_is_pure(base),
    }
}

fn block_is_pure(block: &TypedBlock) -> bool {
    block
        .stmts
        .iter()
        .all(|stmt| matches!(stmt, TypedStmt::Expr(expr) if expr_is_pure(expr)))
        && block.tail.as_deref().is_none_or(expr_is_pure)
}
