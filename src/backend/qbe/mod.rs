mod driver;
mod inst;
mod runtime;
mod types;

use std::fmt::Write as _;

use crate::backend::qbe::inst::{
    emit_alloc, emit_block_label, emit_func_symbol, emit_inst, emit_value,
};
use crate::backend::qbe::runtime::STR_EQ_HELPER;
use crate::backend::qbe::types::{emit_struct_type, qbe_abi_type, qbe_store_op};
use crate::ir::{IrProgram, IrTerminator, IrValue};
use crate::types::Type;

pub use driver::compile_to_executable;

pub fn emit(program: &IrProgram) -> String {
    let mut out = String::with_capacity(program.functions.len() * 256 + 128);

    let mut emitted_header = false;
    if program.uses_str {
        out.push_str("type :str = { l, l }\n");
        emitted_header = true;
    }
    for &ty_id in program.types.struct_order() {
        let Type::Struct(st) = program.types.get(ty_id) else {
            continue;
        };
        if st.size == 0 {
            continue;
        }
        emit_struct_type(&mut out, &program.types, st);
        emitted_header = true;
    }
    for (idx, text) in program.strings.iter().enumerate() {
        emit_string_data(&mut out, idx, text);
        emitted_header = true;
    }
    if emitted_header {
        out.push('\n');
    }

    if program.uses_str_eq {
        out.push_str(STR_EQ_HELPER);
        out.push('\n');
    }

    for (idx, func) in program.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let mut aux_counter = 0u32;
        let linkage = if func.is_exported { "export " } else { "" };
        if program.types.is_zero_sized(func.return_type) {
            let _ = write!(out, "{linkage}function $");
        } else {
            let ret_ty = qbe_abi_type(&program.types, func.return_type);
            let _ = write!(out, "{linkage}function {ret_ty} $");
        }
        emit_func_symbol(&mut out, func);
        out.push('(');
        for (p_idx, param) in func.params.iter().enumerate() {
            if p_idx > 0 {
                out.push_str(", ");
            }
            let param_ty = qbe_abi_type(&program.types, param.ty);
            let _ = write!(out, "{param_ty} %p{p_idx}");
        }
        out.push_str(") {\n");

        for (block_idx, block) in func.blocks.iter().enumerate() {
            out.push('@');
            emit_block_label(&mut out, block.id);
            out.push('\n');
            // QBE requires stack allocations that can be promoted to SSA registers
            // to live in the function's entry block.
            if block_idx == 0 {
                for param in &func.params {
                    emit_alloc(&mut out, &program.types, *param);
                }
                for local in &func.locals {
                    emit_alloc(&mut out, &program.types, *local);
                }
                for (p_idx, param) in func.params.iter().enumerate() {
                    if program.types.is_aggregate(param.ty) {
                        let size = program.types.get(param.ty).size();
                        let _ = writeln!(out, "    blit %p{p_idx}, %l{}, {size}", param.id.raw());
                    } else {
                        let store_op = qbe_store_op(&program.types, param.ty);
                        let _ = writeln!(out, "    {store_op} %p{p_idx}, %l{}", param.id.raw());
                    }
                }
            }
            for inst in &block.instructions {
                emit_inst(
                    &mut out,
                    &program.types,
                    &program.extern_functions,
                    &program.functions,
                    inst,
                    &mut aux_counter,
                );
            }
            match block.terminator {
                IrTerminator::Ret(IrValue::Unit) => {
                    out.push_str("    ret\n");
                }
                IrTerminator::Ret(value) => {
                    out.push_str("    ret ");
                    emit_value(&mut out, value);
                    out.push('\n');
                }
                IrTerminator::Jmp(target) => {
                    out.push_str("    jmp @");
                    emit_block_label(&mut out, target);
                    out.push('\n');
                }
                IrTerminator::Jnz {
                    cond,
                    then_block,
                    else_block,
                } => {
                    out.push_str("    jnz ");
                    emit_value(&mut out, cond);
                    out.push_str(", @");
                    emit_block_label(&mut out, then_block);
                    out.push_str(", @");
                    emit_block_label(&mut out, else_block);
                    out.push('\n');
                }
                IrTerminator::Trap => {
                    out.push_str("    hlt\n");
                }
            }
        }
        out.push_str("}\n");
    }

    out
}

fn emit_string_data(out: &mut String, idx: usize, text: &str) {
    let _ = write!(out, "data $__brief_str_{idx} = align 1 {{ ");
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_graphic() || bytes[i] == b' ' {
            out.push_str("b \"");
            while i < bytes.len() && (bytes[i].is_ascii_graphic() || bytes[i] == b' ') {
                match bytes[i] {
                    b'\\' => out.push_str("\\\\"),
                    b'"' => out.push_str("\\\""),
                    b => out.push(char::from(b)),
                }
                i += 1;
            }
            out.push_str("\", ");
        } else {
            let _ = write!(out, "b {}, ", bytes[i]);
            i += 1;
        }
    }
    out.push_str("b 0 }\n");
}
