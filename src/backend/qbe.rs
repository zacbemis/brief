use std::ffi::OsStr;
use std::fmt::Write as _;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::common::{Type, TypeId, TypeTable};
use crate::ir::{
    BlockId, IrBinOp, IrConvOp, IrFunction, IrInst, IrLocal, IrProgram, IrTerminator, IrValue,
};

const STR_EQ_HELPER: &str = "\
function w $__brief_rt_str_eq(:str %a, :str %b) {
@start
    %al_ptr =l add %a, 8
    %al =l loadl %al_ptr
    %bl_ptr =l add %b, 8
    %bl =l loadl %bl_ptr
    %len_eq =w ceql %al, %bl
    jnz %len_eq, @init, @neq
@init
    %ap =l loadl %a
    %bp =l loadl %b
    jmp @cond
@cond
    %i =l phi @init 0, @step %ni
    %more =w cultl %i, %al
    jnz %more, @body, @eq
@body
    %pa =l add %ap, %i
    %ba =w loadub %pa
    %pb =l add %bp, %i
    %bb =w loadub %pb
    %beq =w ceqw %ba, %bb
    jnz %beq, @step, @neq
@step
    %ni =l add %i, 1
    jmp @cond
@eq
    ret 1
@neq
    ret 0
}
";

pub fn emit(program: &IrProgram) -> String {
    let mut out = String::new();

    if program.uses_str {
        out.push_str("type :str = { l, l }\n");
        for (idx, text) in program.strings.iter().enumerate() {
            emit_string_data(&mut out, idx, text);
        }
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
        if func.return_type == TypeId::UNIT {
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
                    if param.ty == TypeId::STR {
                        let src = format!("%p{p_idx}");
                        emit_str_copy(&mut out, &src, param.id.raw(), &mut aux_counter);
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

fn emit_func_symbol(out: &mut String, func: &IrFunction) {
    if func.is_exported {
        out.push_str(&func.name);
    } else {
        out.push_str("__brief_fn_");
        out.push_str(&func.name);
    }
}

fn emit_block_label(out: &mut String, id: BlockId) {
    if id.0 == 0 {
        out.push_str("start");
    } else {
        let _ = write!(out, "b{}", id.0);
    }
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

fn next_aux(aux: &mut u32) -> u32 {
    let id = *aux;
    *aux += 1;
    id
}

fn emit_str_copy(out: &mut String, src: &str, dst_local: u32, aux: &mut u32) {
    let ptr_val = next_aux(aux);
    let src_len_ptr = next_aux(aux);
    let len_val = next_aux(aux);
    let dst_len_ptr = next_aux(aux);
    let _ = writeln!(out, "    %_s{ptr_val} =l loadl {src}");
    let _ = writeln!(out, "    storel %_s{ptr_val}, %l{dst_local}");
    let _ = writeln!(out, "    %_s{src_len_ptr} =l add {src}, 8");
    let _ = writeln!(out, "    %_s{len_val} =l loadl %_s{src_len_ptr}");
    let _ = writeln!(out, "    %_s{dst_len_ptr} =l add %l{dst_local}, 8");
    let _ = writeln!(out, "    storel %_s{len_val}, %_s{dst_len_ptr}");
}

fn emit_alloc(out: &mut String, types: &TypeTable, local: IrLocal) {
    let ty = *types.get(local.ty);
    // QBE only provides alloc4, alloc8, and alloc16.
    let align = ty.align().max(4);
    let size = ty.size();
    let _ = writeln!(out, "    %l{} =l alloc{align} {size}", local.id.raw());
}

fn emit_inst(
    out: &mut String,
    types: &TypeTable,
    functions: &[IrFunction],
    inst: &IrInst,
    aux: &mut u32,
) {
    match inst {
        IrInst::Load { dst, ty, local } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let load_op = qbe_load_op(types, *ty);
            let _ = writeln!(out, "    %t{} ={qbe_ty} {load_op} %l{}", dst.0, local.raw());
        }
        IrInst::Store { ty, value, local } => {
            if *ty == TypeId::STR {
                let mut src = String::new();
                emit_value(&mut src, *value);
                emit_str_copy(out, &src, local.raw(), aux);
            } else {
                let store_op = qbe_store_op(types, *ty);
                let _ = write!(out, "    {store_op} ");
                emit_value(out, *value);
                let _ = writeln!(out, ", %l{}", local.raw());
            }
        }
        IrInst::InitStr {
            local,
            string_id,
            len,
        } => {
            let len_ptr = next_aux(aux);
            let _ = writeln!(
                out,
                "    storel $__brief_str_{string_id}, %l{}",
                local.raw()
            );
            let _ = writeln!(out, "    %_s{len_ptr} =l add %l{}, 8", local.raw());
            let _ = writeln!(out, "    storel {len}, %_s{len_ptr}");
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
            let target = &functions[callee.index()];
            debug_assert_eq!(target.id, *callee);
            match dst {
                Some(dst) => {
                    let qbe_ty = qbe_base_type(types, *ty);
                    let _ = write!(out, "    %t{} ={qbe_ty} call $", dst.0);
                }
                None => {
                    out.push_str("    call $");
                }
            }
            emit_func_symbol(out, target);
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
            let op_name = qbe_binary_op(*op, *types.get(*operand_ty));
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

fn qbe_binary_op(op: IrBinOp, operand_ty: Type) -> &'static str {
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
            Type::Lng | Type::Ulng => "ceql",
            Type::Flt => "ceqs",
            Type::Dbl => "ceqd",
            Type::Byt | Type::Bln | Type::Sht | Type::Usht | Type::Int | Type::Uint | Type::Chr => {
                "ceqw"
            }
            _ => unreachable!("invalid operand type `{operand_ty}` for eq"),
        },
        IrBinOp::Ne => match operand_ty {
            Type::Lng | Type::Ulng => "cnel",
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
            Type::Ulng => "cultl",
            Type::Flt => "clts",
            Type::Dbl => "cltd",
            _ => unreachable!("invalid operand type `{operand_ty}` for lt"),
        },
        IrBinOp::Le => match operand_ty {
            Type::Sht | Type::Int => "cslew",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "culew",
            Type::Lng => "cslel",
            Type::Ulng => "culel",
            Type::Flt => "cles",
            Type::Dbl => "cled",
            _ => unreachable!("invalid operand type `{operand_ty}` for le"),
        },
        IrBinOp::Gt => match operand_ty {
            Type::Sht | Type::Int => "csgtw",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "cugtw",
            Type::Lng => "csgtl",
            Type::Ulng => "cugtl",
            Type::Flt => "cgts",
            Type::Dbl => "cgtd",
            _ => unreachable!("invalid operand type `{operand_ty}` for gt"),
        },
        IrBinOp::Ge => match operand_ty {
            Type::Sht | Type::Int => "csgew",
            Type::Byt | Type::Usht | Type::Uint | Type::Chr => "cugew",
            Type::Lng => "csgel",
            Type::Ulng => "cugel",
            Type::Flt => "cges",
            Type::Dbl => "cged",
            _ => unreachable!("invalid operand type `{operand_ty}` for ge"),
        },
    }
}

fn emit_value(out: &mut String, value: IrValue) {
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

struct QbeTypeDesc {
    base: &'static str,
    abi: &'static str,
    load: Option<&'static str>,
    store: Option<&'static str>,
}

fn qbe_type_desc(types: &TypeTable, id: TypeId) -> QbeTypeDesc {
    match types.get(id) {
        Type::Byt | Type::Bln => QbeTypeDesc {
            base: "w",
            abi: "ub",
            load: Some("loadub"),
            store: Some("storeb"),
        },
        Type::Sht => QbeTypeDesc {
            base: "w",
            abi: "sh",
            load: Some("loadsh"),
            store: Some("storeh"),
        },
        Type::Usht => QbeTypeDesc {
            base: "w",
            abi: "uh",
            load: Some("loaduh"),
            store: Some("storeh"),
        },
        Type::Int | Type::Uint | Type::Chr => QbeTypeDesc {
            base: "w",
            abi: "w",
            load: Some("loadw"),
            store: Some("storew"),
        },
        Type::Lng | Type::Ulng => QbeTypeDesc {
            base: "l",
            abi: "l",
            load: Some("loadl"),
            store: Some("storel"),
        },
        Type::Flt => QbeTypeDesc {
            base: "s",
            abi: "s",
            load: Some("loads"),
            store: Some("stores"),
        },
        Type::Dbl => QbeTypeDesc {
            base: "d",
            abi: "d",
            load: Some("loadd"),
            store: Some("stored"),
        },
        Type::Str => QbeTypeDesc {
            base: ":str",
            abi: ":str",
            load: None,
            store: None,
        },
        Type::Unit | Type::Never => unreachable!("zero-sized type has no QBE representation"),
    }
}

fn qbe_base_type(types: &TypeTable, id: TypeId) -> &'static str {
    qbe_type_desc(types, id).base
}

fn qbe_abi_type(types: &TypeTable, id: TypeId) -> &'static str {
    qbe_type_desc(types, id).abi
}

fn qbe_load_op(types: &TypeTable, id: TypeId) -> &'static str {
    qbe_type_desc(types, id)
        .load
        .expect("aggregate types are not loaded with scalar load ops")
}

fn qbe_store_op(types: &TypeTable, id: TypeId) -> &'static str {
    qbe_type_desc(types, id)
        .store
        .expect("aggregate types are not stored with scalar store ops")
}

pub fn compile_to_executable(qbe_ir: &str, output: &Path) -> Result<(), String> {
    let qbe_output = run_piped_command(
        "qbe",
        &[],
        qbe_ir.as_bytes(),
        Some("install QBE and ensure it is in PATH"),
    )?;

    let safe_output = safe_cc_output_path(output);
    let cc_args = [
        OsStr::new("-x"),
        OsStr::new("assembler"),
        OsStr::new("-"),
        OsStr::new("-o"),
        safe_output.as_os_str(),
    ];
    let _ = run_piped_command("cc", &cc_args, &qbe_output.stdout, None)?;

    Ok(())
}

fn safe_cc_output_path(output: &Path) -> PathBuf {
    if output.is_relative()
        && output
            .as_os_str()
            .to_str()
            .is_some_and(|s| s.starts_with('-'))
    {
        Path::new(".").join(output)
    } else {
        output.to_path_buf()
    }
}

fn run_piped_command(
    program: &str,
    args: &[&OsStr],
    input: &[u8],
    not_found_hint: Option<&str>,
) -> Result<Output, String> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == ErrorKind::NotFound
                && let Some(hint) = not_found_hint
            {
                return format!("failed to run `{program}`: command not found ({hint})");
            }
            format!("failed to run `{program}`: {err}")
        })?;

    let mut stdin = child.stdin.take().expect("piped stdin");
    let (output, write_result) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(input));
        let output = child.wait_with_output();
        let write_result = writer.join().expect("stdin writer thread panicked");
        (output, write_result)
    });

    let output = output.map_err(|err| format!("failed to wait on `{program}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`{program}` failed:\n{stderr}"));
    }
    if let Err(err) = write_result
        && err.kind() != ErrorKind::BrokenPipe
    {
        return Err(format!("failed to write input to `{program}`: {err}"));
    }

    Ok(output)
}
