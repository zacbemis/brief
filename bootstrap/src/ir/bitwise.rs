use crate::ir::builder::{FunctionLowerer, dummy_value};
use crate::ir::inst::{IrBinOp, IrConvOp, IrInst, IrTerminator, IrValue};
use crate::ops::BitwiseOp;
use crate::types::TypeId;

impl FunctionLowerer<'_> {
    pub(super) fn lower_bitwise(
        &mut self,
        op: BitwiseOp,
        ty: TypeId,
        lhs: IrValue,
        rhs: IrValue,
        rhs_ty: TypeId,
    ) -> IrValue {
        let rhs = if op.is_shift() {
            let width = i128::from(self.types.get(ty).size() * 8);
            let Some(count) = self.checked_shift_count(rhs, rhs_ty, width) else {
                return dummy_value(ty);
            };
            count
        } else {
            rhs
        };
        let ir_op = match op {
            BitwiseOp::And => IrBinOp::And,
            BitwiseOp::Or => IrBinOp::Or,
            BitwiseOp::Xor => IrBinOp::Xor,
            BitwiseOp::Shl => IrBinOp::Shl,
            BitwiseOp::Shr if self.types.get(ty).is_signed_int() => IrBinOp::Sar,
            BitwiseOp::Shr => IrBinOp::Shr,
        };
        let dst = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst,
            ty,
            operand_ty: ty,
            op: ir_op,
            lhs,
            rhs,
        });
        self.normalize_subword(IrValue::Temp(dst), ty)
    }

    fn checked_shift_count(&mut self, count: IrValue, ty: TypeId, width: i128) -> Option<IrValue> {
        if let IrValue::ConstInt(value) = count {
            if (0..width).contains(&value) {
                return Some(count);
            }
            self.seal_block(IrTerminator::Trap);
            return None;
        }

        // Check the full count before converting it to QBE's word-sized shift
        // operand. An unsigned comparison also rejects sign-extended negatives.
        let wide = self.types.get(ty).size() == 8;
        let valid = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst: valid,
            ty: TypeId::BLN,
            operand_ty: if wide { TypeId::ULNG } else { TypeId::UINT },
            op: IrBinOp::Lt,
            lhs: count,
            rhs: IrValue::ConstInt(width),
        });
        self.emit_trap_unless(IrValue::Temp(valid));
        if wide {
            let dst = self.alloc_temp();
            self.push_inst(IrInst::Convert {
                dst,
                dst_ty: TypeId::UINT,
                op: IrConvOp::TruncLw,
                value: count,
            });
            Some(IrValue::Temp(dst))
        } else {
            Some(count)
        }
    }
}
