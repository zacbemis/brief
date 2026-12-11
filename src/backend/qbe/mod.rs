mod driver;
mod inst;
mod types;

use std::fmt::Write as _;

use crate::backend::qbe::inst::{
    emit_alloc, emit_block_label, emit_func_symbol, emit_inst, emit_value,
};
use crate::backend::qbe::types::{emit_struct_type, qbe_abi_type, qbe_store_op};
use crate::ir::{IrProgram, IrTerminator, IrValue};
use crate::sema::MainArgsSpec;
use crate::types::Type;

pub use driver::compile_to_executable;

pub fn emit(program: &IrProgram) -> String {
    let mut out = String::with_capacity(program.functions.len() * 256 + 128);

    let mut emitted_header = false;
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

    for (idx, func) in program.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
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

    if let Some(spec) = program.main_args {
        if !program.functions.is_empty() {
            out.push('\n');
        }
        emit_main_args_wrapper(&mut out, program, spec);
    }

    out
}

fn emit_main_args_wrapper(out: &mut String, program: &IrProgram, spec: MainArgsSpec) {
    let str_abi = qbe_abi_type(&program.types, spec.str_ty);
    let str_size = program.types.get(spec.str_ty).size();
    let arr_abi = qbe_abi_type(&program.types, spec.arr_str_ty);

    let mut str_from_sym = String::new();
    emit_func_symbol(&mut str_from_sym, &program.functions[spec.str_from.index()]);
    let mut arr_from_sym = String::new();
    emit_func_symbol(&mut arr_from_sym, &program.functions[spec.arr_from.index()]);
    let mut main_sym = String::new();
    emit_func_symbol(&mut main_sym, &program.functions[program.main_id.index()]);

    let _ = write!(
        out,
        "\
export function w $main(w %argc, l %argv) {{
@start
    %buf_slot =l alloc8 8
    %len_slot =l alloc8 8
    %i_slot =l alloc8 8
    storel 0, %buf_slot
    storel 0, %len_slot
    %argc_pos =w csgtw %argc, 0
    jnz %argc_pos, @check_argv, @call_main
@check_argv
    %argv_nz =w cnel %argv, 0
    jnz %argv_nz, @alloc_buf, @call_main
@alloc_buf
    %n =l extsw %argc
    %bytes =l mul %n, {str_size}
    %buf =l call $malloc(l %bytes)
    %buf_nz =w cnel %buf, 0
    jnz %buf_nz, @init_loop, @oom
@oom
    hlt
@init_loop
    storel %buf, %buf_slot
    storel %n, %len_slot
    storel 0, %i_slot
    jmp @loop_cond
@loop_cond
    %i =l loadl %i_slot
    %n_cur =l loadl %len_slot
    %more =w cultl %i, %n_cur
    jnz %more, @loop_body, @call_main
@loop_body
    %arg_off =l mul %i, 8
    %arg_ptr =l add %argv, %arg_off
    %cstr =l loadl %arg_ptr
    %cstr_nz =w cnel %cstr, 0
    jnz %cstr_nz, @measure, @empty_arg
@measure
    %slen =l call $strlen(l %cstr)
    %s_nonempty ={str_abi} call ${str_from_sym}(l %cstr, l %slen)
    %buf_cur1 =l loadl %buf_slot
    %dst_off1 =l mul %i, {str_size}
    %dst1 =l add %buf_cur1, %dst_off1
    blit %s_nonempty, %dst1, {str_size}
    jmp @loop_next
@empty_arg
    %s_empty ={str_abi} call ${str_from_sym}(l 0, l 0)
    %buf_cur2 =l loadl %buf_slot
    %dst_off2 =l mul %i, {str_size}
    %dst2 =l add %buf_cur2, %dst_off2
    blit %s_empty, %dst2, {str_size}
    jmp @loop_next
@loop_next
    %i_next =l add %i, 1
    storel %i_next, %i_slot
    jmp @loop_cond
@call_main
    %final_buf =l loadl %buf_slot
    %final_len =l loadl %len_slot
    %args ={arr_abi} call ${arr_from_sym}(l %final_buf, l %final_len)
    %rc =w call ${main_sym}({arr_abi} %args)
    %free_nz =w cnel %final_buf, 0
    jnz %free_nz, @do_free, @done
@do_free
    call $free(l %final_buf)
    jmp @done
@done
    ret %rc
}}
"
    );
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
