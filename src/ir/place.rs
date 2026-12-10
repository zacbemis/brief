use crate::ir::builder::{FunctionLowerer, dummy_value};
use crate::ir::inst::{IrBinOp, IrInst, IrValue};
use crate::sema::{TypedExpr, TypedExprKind, TypedPlace, TypedPlaceKind};
use crate::types::{LocalId, TypeId};

impl FunctionLowerer<'_> {
    pub(super) fn addr_at_offset(&mut self, base: IrValue, offset: u32) -> IrValue {
        if offset == 0 {
            base
        } else {
            let dst = self.alloc_temp();
            self.push_inst(IrInst::FieldAddr { dst, base, offset });
            IrValue::Temp(dst)
        }
    }

    pub(super) fn emit_store_addr(&mut self, ty: TypeId, value: IrValue, addr: IrValue) {
        if self.types.is_zero_sized(ty) {
            return;
        }
        if let IrValue::LocalAddr(local) = addr {
            self.push_inst(IrInst::Store { ty, value, local });
        } else {
            self.push_inst(IrInst::StorePtr { ty, value, addr });
        }
    }

    pub(super) fn emit_load_addr(&mut self, ty: TypeId, addr: IrValue) -> IrValue {
        if self.types.is_zero_sized(ty) {
            return IrValue::Unit;
        }
        if self.types.is_aggregate(ty) {
            return addr;
        }
        let dst = self.alloc_temp();
        if let IrValue::LocalAddr(local) = addr {
            self.push_inst(IrInst::Load { dst, ty, local });
        } else {
            self.push_inst(IrInst::LoadPtr { dst, ty, addr });
        }
        IrValue::Temp(dst)
    }

    pub(super) fn lower_place_addr(&mut self, place: &TypedPlace) -> IrValue {
        let (base_place, total_offset) = collect_place_chain(place);
        let base_addr = match &base_place.kind {
            TypedPlaceKind::Local(local) => IrValue::LocalAddr(*local),
            TypedPlaceKind::Deref(ptr_expr) => self.lower_expr(ptr_expr),
            TypedPlaceKind::Field { .. } => unreachable!("flattened by collect_place_chain"),
        };
        if self.is_terminated() {
            return IrValue::ConstInt(0);
        }
        self.addr_at_offset(base_addr, total_offset)
    }

    pub(super) fn lower_deref(
        &mut self,
        ptr_expr: &TypedExpr,
        result_ty: TypeId,
        copy_aggregate: bool,
    ) -> IrValue {
        let addr = self.lower_expr(ptr_expr);
        if self.is_terminated() {
            return dummy_value(result_ty);
        }
        if self.types.is_zero_sized(result_ty) {
            return IrValue::Unit;
        }
        if self.types.is_aggregate(result_ty) {
            if copy_aggregate {
                let copy_slot = self.alloc_local(result_ty);
                self.push_inst(IrInst::Store {
                    ty: result_ty,
                    value: addr,
                    local: copy_slot,
                });
                IrValue::LocalAddr(copy_slot)
            } else {
                addr
            }
        } else {
            let dst = self.alloc_temp();
            self.push_inst(IrInst::LoadPtr {
                dst,
                ty: result_ty,
                addr,
            });
            IrValue::Temp(dst)
        }
    }

    pub(super) fn lower_ptr_arith(
        &mut self,
        is_sub: bool,
        base: IrValue,
        offset: IrValue,
        offset_ty: TypeId,
        elem_size: u32,
        result_ty: TypeId,
    ) -> IrValue {
        let byte_delta = if let IrValue::ConstInt(v) = offset {
            let scaled = (v as i64).wrapping_mul(i64::from(elem_size));
            IrValue::ConstInt(i128::from(scaled))
        } else {
            let wide_ty = if self.types.get(offset_ty).is_signed_int() {
                TypeId::LNG
            } else {
                TypeId::ULNG
            };
            let wide_offset = self.lower_cast(offset, offset_ty, wide_ty);
            if elem_size == 1 {
                wide_offset
            } else {
                let scaled_dst = self.alloc_temp();
                self.push_inst(IrInst::Binary {
                    dst: scaled_dst,
                    ty: TypeId::LNG,
                    operand_ty: TypeId::LNG,
                    op: IrBinOp::Mul,
                    lhs: wide_offset,
                    rhs: IrValue::ConstInt(i128::from(elem_size)),
                });
                IrValue::Temp(scaled_dst)
            }
        };
        let dst = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst,
            ty: result_ty,
            operand_ty: TypeId::LNG,
            op: if is_sub { IrBinOp::Sub } else { IrBinOp::Add },
            lhs: base,
            rhs: byte_delta,
        });
        IrValue::Temp(dst)
    }

    pub(super) fn lower_struct_lit_into_addr(
        &mut self,
        struct_ty: TypeId,
        fields: &[TypedExpr],
        dst_addr: IrValue,
    ) {
        let mut lowered = Vec::with_capacity(fields.len());
        for (idx, field_expr) in fields.iter().enumerate() {
            let field = &self
                .types
                .get(struct_ty)
                .as_struct()
                .expect("struct literal has struct type")
                .fields[idx];
            let field_ty = field.ty;
            let field_offset = field.offset;
            let val = self.lower_expr(field_expr);
            if self.is_terminated() {
                return;
            }
            lowered.push((field_ty, field_offset, val));
        }

        if self.types.is_zero_sized(struct_ty) {
            return;
        }

        for (field_ty, field_offset, val) in lowered {
            let field_addr = self.addr_at_offset(dst_addr, field_offset);
            self.emit_store_addr(field_ty, val, field_addr);
        }
    }

    pub(super) fn lower_store_place(&mut self, target: &TypedPlace, value: &TypedExpr) {
        if self.types.is_aggregate(target.ty)
            && let Some((dst_local, dst_offset)) = local_place_chain(target)
            && let Some((src_local, src_offset)) = local_field_chain(value)
            && dst_local == src_local
            && dst_offset == src_offset
        {
            return;
        }

        let dst_addr = self.lower_place_addr(target);
        if self.is_terminated() {
            return;
        }

        if value.ty == TypeId::STR
            && let TypedExprKind::StrLit(s) = &value.kind
        {
            let string_id = self.intern_string(s);
            self.push_inst(IrInst::InitStr {
                addr: dst_addr,
                string_id,
                len: s.len() as u64,
            });
            return;
        }
        if let TypedExprKind::StructLit { ty, fields } = &value.kind {
            self.lower_struct_lit_into_addr(*ty, fields, dst_addr);
            return;
        }
        let lowered =
            if self.types.is_aggregate(target.ty) && may_alias_aggregate_store(target, value) {
                self.lower_expr(value)
            } else {
                self.lower_expr_no_alias(value)
            };
        if !self.is_terminated() && !self.types.is_zero_sized(target.ty) {
            self.emit_store_addr(target.ty, lowered, dst_addr);
        }
    }

    pub(super) fn lower_field_access(&mut self, expr: &TypedExpr, copy_aggregate: bool) -> IrValue {
        let (base_expr, total_offset) = collect_field_chain(expr);
        let base_val = self.lower_expr_no_alias(base_expr);
        if self.is_terminated() {
            return dummy_value(expr.ty);
        }
        if self.types.is_zero_sized(expr.ty) {
            return IrValue::Unit;
        }
        let field_addr = self.addr_at_offset(base_val, total_offset);
        if self.types.is_aggregate(expr.ty) {
            if copy_aggregate {
                let copy_slot = self.alloc_local(expr.ty);
                self.push_inst(IrInst::Store {
                    ty: expr.ty,
                    value: field_addr,
                    local: copy_slot,
                });
                IrValue::LocalAddr(copy_slot)
            } else {
                field_addr
            }
        } else if total_offset == 0
            && let IrValue::LocalAddr(local) = base_val
        {
            let dst = self.alloc_temp();
            self.push_inst(IrInst::Load {
                dst,
                ty: expr.ty,
                local,
            });
            IrValue::Temp(dst)
        } else {
            let dst = self.alloc_temp();
            self.push_inst(IrInst::LoadPtr {
                dst,
                ty: expr.ty,
                addr: field_addr,
            });
            IrValue::Temp(dst)
        }
    }
}

fn collect_place_chain(place: &TypedPlace) -> (&TypedPlace, u32) {
    let mut cur = place;
    let mut total_offset = 0u32;
    while let TypedPlaceKind::Field { base, offset } = &cur.kind {
        total_offset += *offset;
        cur = base;
    }
    (cur, total_offset)
}

fn local_place_chain(place: &TypedPlace) -> Option<(LocalId, u32)> {
    let (base, offset) = collect_place_chain(place);
    match base.kind {
        TypedPlaceKind::Local(local) => Some((local, offset)),
        _ => None,
    }
}

fn collect_field_chain(expr: &TypedExpr) -> (&TypedExpr, u32) {
    let mut cur = expr;
    let mut total_offset = 0u32;
    while let TypedExprKind::FieldAccess { target, offset } = &cur.kind {
        total_offset += *offset;
        cur = target;
    }
    (cur, total_offset)
}

fn local_field_chain(expr: &TypedExpr) -> Option<(LocalId, u32)> {
    let (base, offset) = collect_field_chain(expr);
    match base.kind {
        TypedExprKind::Local(local) => Some((local, offset)),
        _ => None,
    }
}

fn may_alias_aggregate_store(target: &TypedPlace, value: &TypedExpr) -> bool {
    let dst_is_deref = local_place_chain(target).is_none();
    let (src_base, _) = collect_field_chain(value);
    match src_base.kind {
        TypedExprKind::Deref(_) | TypedExprKind::CastPtr(_) => true,
        TypedExprKind::Local(_) => dst_is_deref,
        _ => false,
    }
}
