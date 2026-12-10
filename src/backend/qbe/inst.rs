use std::fmt::Write as _;

use crate::backend::qbe::types::{
    needs_generic_mangle, push_generic_mangled, push_mangled_segments, qbe_abi_type, qbe_base_type,
    qbe_load_op, qbe_store_op,
};
use crate::ir::{
    BlockId, IrBinOp, IrConvOp, IrExternFunction, IrFunction, IrInst, IrLocal, IrValue,
};
use crate::types::{Callee, Type, TypeTable};

pub(super) fn emit_func_symbol(out: &mut String, func: &IrFunction) {
    if func.is_exported {
        out.push_str(&func.name);
    } else if needs_generic_mangle(&func.name) {
        out.push_str("__brief_gfn_");
        push_generic_mangled(out, &func.name);
    } else if func.name.contains('.') {
        out.push_str("__brief_mfn_");
        push_mangled_segments(out, &func.name);
    } else {
        out.push_str("__brief_fn_");
        out.push_str(&func.name);
    }
}

pub(super) fn emit_block_label(out: &mut String, id: BlockId) {
    if id.0 == 0 {
        out.push_str("start");
    } else {
        let _ = write!(out, "b{}", id.0);
    }
}

pub(super) fn emit_alloc(out: &mut String, types: &TypeTable, local: IrLocal) {
    let ty = types.get(local.ty);
    let align = qbe_stack_align(ty.align());
    let size = ty.size();
    let _ = writeln!(out, "    %l{} =l alloc{align} {size}", local.id.raw());
}

fn qbe_stack_align(align: u32) -> u32 {
    match align {
        1..=4 => 4,
        8 => 8,
        16 => 16,
        other => unreachable!("unsupported QBE stack alignment {other}"),
    }
}

fn next_aux(aux: &mut u32) -> u32 {
    let id = *aux;
    *aux += 1;
    id
}

pub(super) fn emit_inst(
    out: &mut String,
    types: &TypeTable,
    extern_functions: &[IrExternFunction],
    functions: &[IrFunction],
    inst: &IrInst,
    aux: &mut u32,
) {
    match inst {
        IrInst::StackAlloc { dst, align, size } => {
            let align = qbe_stack_align(*align);
            let _ = write!(out, "    %t{} =l alloc{align} ", dst.0);
            emit_value(out, *size);
            out.push('\n');
        }
        IrInst::Load { dst, ty, local } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let load_op = qbe_load_op(types, *ty);
            let _ = writeln!(out, "    %t{} ={qbe_ty} {load_op} %l{}", dst.0, local.raw());
        }
        IrInst::Store { ty, value, local } => {
            if types.is_aggregate(*ty) {
                let size = types.get(*ty).size();
                out.push_str("    blit ");
                emit_value(out, *value);
                let _ = writeln!(out, ", %l{}, {size}", local.raw());
            } else {
                let store_op = qbe_store_op(types, *ty);
                let _ = write!(out, "    {store_op} ");
                emit_value(out, *value);
                let _ = writeln!(out, ", %l{}", local.raw());
            }
        }
        IrInst::InitStr {
            addr,
            string_id,
            len,
        } => {
            let len_ptr = next_aux(aux);
            let _ = write!(out, "    storel $__brief_str_{string_id}, ");
            emit_value(out, *addr);
            out.push('\n');
            let _ = write!(out, "    %_s{len_ptr} =l add ");
            emit_value(out, *addr);
            out.push_str(", 8\n");
            let _ = writeln!(out, "    storel {len}, %_s{len_ptr}");
        }
        IrInst::FieldAddr { dst, base, offset } => {
            let _ = write!(out, "    %t{} =l add ", dst.0);
            emit_value(out, *base);
            let _ = writeln!(out, ", {offset}");
        }
        IrInst::LoadPtr { dst, ty, addr } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let load_op = qbe_load_op(types, *ty);
            let _ = write!(out, "    %t{} ={qbe_ty} {load_op} ", dst.0);
            emit_value(out, *addr);
            out.push('\n');
        }
        IrInst::StorePtr { ty, value, addr } => {
            if types.is_aggregate(*ty) {
                let size = types.get(*ty).size();
                out.push_str("    blit ");
                emit_value(out, *value);
                out.push_str(", ");
                emit_value(out, *addr);
                let _ = writeln!(out, ", {size}");
            } else {
                let store_op = qbe_store_op(types, *ty);
                let _ = write!(out, "    {store_op} ");
                emit_value(out, *value);
                out.push_str(", ");
                emit_value(out, *addr);
                out.push('\n');
            }
        }
        IrInst::StrEq {
            dst,
            lhs,
            rhs,
            negate,
        } => {
            if *negate {
                let eq_tmp = next_aux(aux);
                let _ = write!(out, "    %_s{eq_tmp} =w call $__brief_rt_str_eq(:str ");
                emit_value(out, *lhs);
                out.push_str(", :str ");
                emit_value(out, *rhs);
                out.push_str(")\n");
                let _ = writeln!(out, "    %t{} =w ceqw %_s{eq_tmp}, 0", dst.0);
            } else {
                let _ = write!(out, "    %t{} =w call $__brief_rt_str_eq(:str ", dst.0);
                emit_value(out, *lhs);
                out.push_str(", :str ");
                emit_value(out, *rhs);
                out.push_str(")\n");
            }
        }
        IrInst::Call {
            dst,
            ty,
            callee,
            args,
        } => {
            match dst {
                Some(dst) => {
                    let qbe_ty = qbe_abi_type(types, *ty);
                    let _ = write!(out, "    %t{} ={qbe_ty} call $", dst.0);
                }
                None => {
                    out.push_str("    call $");
                }
            }
            match callee {
                Callee::Defined(id) => {
                    let target = &functions[id.index()];
                    debug_assert_eq!(target.id, *id);
                    emit_func_symbol(out, target);
                }
                Callee::Extern(id) => {
                    let target = &extern_functions[id.index()];
                    debug_assert_eq!(target.id, *id);
                    out.push_str(&target.name);
                }
            }
            out.push('(');
            for (idx, (arg_ty, arg_val)) in args.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                let arg_qbe_ty = qbe_abi_type(types, *arg_ty);
                let _ = write!(out, "{arg_qbe_ty} ");
                emit_value(out, *arg_val);
            }
            out.push_str(")\n");
        }
        IrInst::Binary {
            dst,
            ty,
            operand_ty,
            op,
            lhs,
            rhs,
        } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let op_name = qbe_binary_op(*op, types.get(*operand_ty));
            let _ = write!(out, "    %t{} ={qbe_ty} {op_name} ", dst.0);
            emit_value(out, *lhs);
            out.push_str(", ");
            emit_value(out, *rhs);
            out.push('\n');
        }
        IrInst::Convert {
            dst,
            dst_ty,
            op,
            value,
        } => {
            let qbe_ty = qbe_base_type(types, *dst_ty);
            let op_name = match op {
                IrConvOp::ExtUb => "extub",
                IrConvOp::ExtSh => "extsh",
                IrConvOp::ExtUh => "extuh",
                IrConvOp::ExtSw => "extsw",
                IrConvOp::ExtUw => "extuw",
                IrConvOp::TruncLw => "copy",
                IrConvOp::ExtS => "exts",
                IrConvOp::TruncD => "truncd",
                IrConvOp::SwToF => "swtof",
                IrConvOp::UwToF => "uwtof",
                IrConvOp::SlToF => "sltof",
                IrConvOp::UlToF => "ultof",
                IrConvOp::SToSi => "stosi",
                IrConvOp::SToUi => "stoui",
                IrConvOp::DToSi => "dtosi",
                IrConvOp::DToUi => "dtoui",
            };
            let _ = write!(out, "    %t{} ={qbe_ty} {op_name} ", dst.0);
            emit_value(out, *value);
            out.push('\n');
        }
        IrInst::Neg { dst, ty, operand } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let _ = write!(out, "    %t{} ={qbe_ty} neg ", dst.0);
            emit_value(out, *operand);
            out.push('\n');
        }
        IrInst::Not { dst, ty, operand } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let _ = write!(out, "    %t{} ={qbe_ty} ceqw ", dst.0);
            emit_value(out, *operand);
            out.push_str(", 0\n");
        }
    }
}

fn qbe_binary_op(op: IrBinOp, operand_ty: &Type) -> &'static str {
    match op {
        IrBinOp::Add => "add",
        IrBinOp::Sub => "sub",
        IrBinOp::Mul => "mul",
        IrBinOp::Div => match operand_ty {
            Type::Byt | Type::Usht | Type::Uint | Type::Ulng => "udiv",
            Type::Sht | Type::Int | Type::Lng | Type::Flt | Type::Dbl => "div",
            _ => unreachable!("invalid operand type `{operand_ty}` for div"),
        },
        IrBinOp::Rem => match operand_ty {
            Type::Byt | Type::Usht | Type::Uint | Type::Ulng => "urem",
            Type::Sht | Type::Int | Type::Lng => "rem",
            _ => unreachable!("invalid operand type `{operand_ty}` for rem"),
        },
        IrBinOp::Eq => match operand_ty {
            Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => "ceql",
            Type::Flt => "ceqs",
            Type::Dbl => "ceqd",
            Type::Byt | Type::Bln | Type::Sht | Type::Usht | Type::Int | Type::Uint | Type::Chr => {
                "ceqw"
            }
            _ => unreachable!("invalid operand type `{operand_ty}` for eq"),
        },
        IrBinOp::Ne => match operand_ty {
            Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => "cnel",
            Type::Flt => "cnes",
            Type::Dbl => "cned",
            Type::Byt | Type::Bln | Type::Sht | Type::Usht | Type::Int | Type::Uint | Type::Chr => {
                "cnew"
            }
            _ => unreachable!("invalid operand type `{operand_ty}` for ne"),
        },
        IrBinOp::Lt => match operand_ty {
            Type::Sht | Type::Int => "csltw",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "cultw",
            Type::Lng => "csltl",
            Type::Ulng | Type::Ref(_) | Type::Adr(_) => "cultl",
            Type::Flt => "clts",
            Type::Dbl => "cltd",
            _ => unreachable!("invalid operand type `{operand_ty}` for lt"),
        },
        IrBinOp::Le => match operand_ty {
            Type::Sht | Type::Int => "cslew",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "culew",
            Type::Lng => "cslel",
            Type::Ulng | Type::Ref(_) | Type::Adr(_) => "culel",
            Type::Flt => "cles",
            Type::Dbl => "cled",
            _ => unreachable!("invalid operand type `{operand_ty}` for le"),
        },
        IrBinOp::Gt => match operand_ty {
            Type::Sht | Type::Int => "csgtw",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "cugtw",
            Type::Lng => "csgtl",
            Type::Ulng | Type::Ref(_) | Type::Adr(_) => "cugtl",
            Type::Flt => "cgts",
            Type::Dbl => "cgtd",
            _ => unreachable!("invalid operand type `{operand_ty}` for gt"),
        },
        IrBinOp::Ge => match operand_ty {
            Type::Sht | Type::Int => "csgew",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "cugew",
            Type::Lng => "csgel",
            Type::Ulng | Type::Ref(_) | Type::Adr(_) => "cugel",
            Type::Flt => "cges",
            Type::Dbl => "cged",
            _ => unreachable!("invalid operand type `{operand_ty}` for ge"),
        },
    }
}

pub(super) fn emit_value(out: &mut String, value: IrValue) {
    match value {
        IrValue::ConstInt(v) => {
            let _ = write!(out, "{v}");
        }
        IrValue::ConstFlt(bits) => {
            let v = f32::from_bits(bits);
            let _ = write!(out, "s_{v:?}");
        }
        IrValue::ConstDbl(bits) => {
            let v = f64::from_bits(bits);
            let _ = write!(out, "d_{v:?}");
        }
        IrValue::ConstChar(v) => {
            let _ = write!(out, "{v}");
        }
        IrValue::ConstBool(v) => {
            let _ = write!(out, "{}", u8::from(v));
        }
        IrValue::LocalAddr(id) => {
            let _ = write!(out, "%l{}", id.raw());
        }
        IrValue::Unit => unreachable!("unit value cannot be emitted as a QBE operand"),
        IrValue::Temp(id) => {
            let _ = write!(out, "%t{}", id.0);
        }
    }
}
