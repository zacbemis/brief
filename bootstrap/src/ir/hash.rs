use crate::ir::builder::FunctionLowerer;
use crate::ir::inst::{IrBinOp, IrConvOp, IrInst, IrValue};
use crate::types::TypeId;

// MurmurHash3's 64-bit finalizer: every input bit affects every output bit, so hash tables
// can index with the low bits even when callers combine hashes with plain arithmetic.
const MIX_MULTIPLIERS: [u64; 2] = [0xff51_afd7_ed55_8ccd, 0xc4ce_b9fe_1a85_ec53];

impl FunctionLowerer<'_> {
    pub(super) fn lower_hash(&mut self, value: IrValue, ty: TypeId) -> IrValue {
        let mut x = self.widen_hash_input(value, ty);
        for multiplier in MIX_MULTIPLIERS {
            x = self.xor_shift_right(x);
            x = self.ulng_binary(IrBinOp::Mul, x, IrValue::ConstInt(i128::from(multiplier)));
        }
        self.xor_shift_right(x)
    }

    fn widen_hash_input(&mut self, value: IrValue, ty: TypeId) -> IrValue {
        let op = match ty {
            TypeId::LNG | TypeId::ULNG => return value,
            TypeId::INT => IrConvOp::ExtSw,
            TypeId::UINT | TypeId::CHR | TypeId::BYT | TypeId::BLN | TypeId::SHT | TypeId::USHT => {
                // Sub-word values are already normalized in a `w` temp.
                IrConvOp::ExtUw
            }
            _ => unreachable!("sema only hashes integer-like primitives"),
        };
        let dst = self.alloc_temp();
        self.push_inst(IrInst::Convert {
            dst,
            dst_ty: TypeId::ULNG,
            op,
            value,
        });
        IrValue::Temp(dst)
    }

    fn xor_shift_right(&mut self, x: IrValue) -> IrValue {
        let shifted = self.ulng_binary(IrBinOp::Shr, x, IrValue::ConstInt(33));
        self.ulng_binary(IrBinOp::Xor, x, shifted)
    }

    fn ulng_binary(&mut self, op: IrBinOp, lhs: IrValue, rhs: IrValue) -> IrValue {
        let dst = self.alloc_temp();
        self.push_inst(IrInst::Binary {
            dst,
            ty: TypeId::ULNG,
            operand_ty: TypeId::ULNG,
            op,
            lhs,
            rhs,
        });
        IrValue::Temp(dst)
    }
}
