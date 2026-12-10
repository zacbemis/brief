use crate::ir::builder::FunctionLowerer;
use crate::ir::inst::{IrBinOp, IrConvOp, IrInst, IrTerminator, IrValue};
use crate::types::TypeId;

impl FunctionLowerer<'_> {
    pub(super) fn normalize_subword(&mut self, value: IrValue, ty: TypeId) -> IrValue {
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

    pub(super) fn normalize_extern_return(&mut self, value: IrValue, ty: TypeId) -> IrValue {
        // C SysV ABI leaves upper bits of %eax unspecified for sub-word return types
        // (`uint8_t`, `_Bool`, `int16_t`, `uint16_t`); extend to match Brief's normalized `w`.
        let op = match ty {
            TypeId::BYT | TypeId::BLN => IrConvOp::ExtUb,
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

    pub(super) fn emit_trap_unless(&mut self, cond: IrValue) {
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

    pub(super) fn lower_cast(&mut self, value: IrValue, src_ty: TypeId, dst_ty: TypeId) -> IrValue {
        if src_ty == dst_ty {
            return value;
        }
        let src_type = self.types.get(src_ty);
        let dst_type = self.types.get(dst_ty);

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
