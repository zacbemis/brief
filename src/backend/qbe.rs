use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::common::{Type, TypeId, TypeTable};
use crate::ir::{
    BlockId, IrBinOp, IrBlock, IrFunction, IrInst, IrLocal, IrProgram, IrTerminator, IrValue,
};

static TEMP_FILE_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn emit(program: &IrProgram) -> String {
    let mut out = String::new();

    for (idx, func) in program.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let linkage = if func.is_exported { "export " } else { "" };
        if func.return_type == TypeId::UNIT {
            let _ = write!(out, "{linkage}function ${}(", func.name);
        } else {
            let ret_ty = qbe_abi_type(&program.types, func.return_type);
            let _ = write!(out, "{linkage}function {ret_ty} ${}(", func.name);
        }
        for (p_idx, param) in func.params.iter().enumerate() {
            if p_idx > 0 {
                out.push_str(", ");
            }
            let param_ty = qbe_abi_type(&program.types, param.ty);
            let _ = write!(out, "{param_ty} %p{p_idx}");
        }
        out.push_str(") {\n");

        for (block_idx, block) in func.blocks.iter().enumerate() {
            let _ = writeln!(out, "@{}", block.label);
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
                    let store_op = qbe_store_op(&program.types, param.ty);
                    let _ = writeln!(out, "    {store_op} %p{p_idx}, %l{}", param.id.raw());
                }
            }
            for inst in &block.instructions {
                emit_inst(&mut out, &program.types, &program.functions, inst);
            }
            match block.terminator {
                IrTerminator::Ret(IrValue::Unit) => {
                    out.push_str("    ret\n");
                }
                IrTerminator::Ret(value) => {
                    let _ = write!(out, "    ret ");
                    emit_value(&mut out, value);
                    out.push('\n');
                }
                IrTerminator::Jmp(target) => {
                    let label = block_label(&func.blocks, target);
                    let _ = writeln!(out, "    jmp @{label}");
                }
                IrTerminator::Jnz {
                    cond,
                    then_block,
                    else_block,
                } => {
                    let then_label = block_label(&func.blocks, then_block);
                    let else_label = block_label(&func.blocks, else_block);
                    let _ = write!(out, "    jnz ");
                    emit_value(&mut out, cond);
                    let _ = writeln!(out, ", @{then_label}, @{else_label}");
                }
            }
        }
        out.push_str("}\n");
    }

    out
}

fn emit_alloc(out: &mut String, types: &TypeTable, local: IrLocal) {
    let ty = *types.get(local.ty);
    // QBE only provides alloc4, alloc8, and alloc16.
    let align = ty.align().max(4);
    let size = ty.size();
    let _ = writeln!(out, "    %l{} =l alloc{align} {size}", local.id.raw());
}

fn emit_inst(out: &mut String, types: &TypeTable, functions: &[IrFunction], inst: &IrInst) {
    match inst {
        IrInst::Load { dst, ty, local } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let load_op = qbe_load_op(types, *ty);
            let _ = writeln!(out, "    %t{} ={qbe_ty} {load_op} %l{}", dst.0, local.raw());
        }
        IrInst::Store { ty, value, local } => {
            let store_op = qbe_store_op(types, *ty);
            let _ = write!(out, "    {store_op} ");
            emit_value(out, *value);
            let _ = writeln!(out, ", %l{}", local.raw());
        }
        IrInst::Call {
            dst,
            ty,
            callee,
            args,
        } => {
            let callee_name = &functions[callee.index()].name;
            match dst {
                Some(dst) => {
                    let qbe_ty = qbe_base_type(types, *ty);
                    let _ = write!(out, "    %t{} ={qbe_ty} call ${callee_name}(", dst.0);
                }
                None => {
                    let _ = write!(out, "    call ${callee_name}(");
                }
            }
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
            op,
            lhs,
            rhs,
        } => {
            let qbe_ty = qbe_base_type(types, *ty);
            let op_name = match op {
                IrBinOp::Add => "add",
                IrBinOp::Sub => "sub",
                IrBinOp::Mul => "mul",
                IrBinOp::Div => "div",
                IrBinOp::Rem => "rem",
                IrBinOp::Eq => "ceqw",
                IrBinOp::Ne => "cnew",
                IrBinOp::Lt => "csltw",
                IrBinOp::Le => "cslew",
                IrBinOp::Gt => "csgtw",
                IrBinOp::Ge => "csgew",
            };
            let _ = write!(out, "    %t{} ={qbe_ty} {op_name} ", dst.0);
            emit_value(out, *lhs);
            out.push_str(", ");
            emit_value(out, *rhs);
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

fn block_label(blocks: &[IrBlock], id: BlockId) -> &str {
    blocks
        .iter()
        .find(|block| block.id == id)
        .expect("valid block id")
        .label
        .as_str()
}

fn emit_value(out: &mut String, value: IrValue) {
    match value {
        IrValue::ConstInt(v) => {
            let _ = write!(out, "{v}");
        }
        IrValue::ConstBool(v) => {
            let _ = write!(out, "{}", u8::from(v));
        }
        IrValue::Unit => unreachable!("unit value cannot be emitted as a QBE operand"),
        IrValue::Temp(id) => {
            let _ = write!(out, "%t{}", id.0);
        }
    }
}

fn qbe_base_type(types: &TypeTable, id: TypeId) -> &'static str {
    match types.get(id) {
        Type::Int | Type::Bool => "w",
        Type::Unit | Type::Never => unreachable!("zero-sized type has no QBE base type"),
    }
}

fn qbe_abi_type(types: &TypeTable, id: TypeId) -> &'static str {
    match types.get(id) {
        Type::Int => "w",
        Type::Bool => "ub",
        Type::Unit | Type::Never => unreachable!("zero-sized type has no QBE ABI type"),
    }
}

fn qbe_load_op(types: &TypeTable, id: TypeId) -> &'static str {
    match types.get(id) {
        Type::Int => "loadw",
        Type::Bool => "loadub",
        Type::Unit | Type::Never => unreachable!("zero-sized type cannot be loaded"),
    }
}

fn qbe_store_op(types: &TypeTable, id: TypeId) -> &'static str {
    match types.get(id) {
        Type::Int => "storew",
        Type::Bool => "storeb",
        Type::Unit | Type::Never => unreachable!("zero-sized type cannot be stored"),
    }
}

pub fn compile_to_executable(qbe_ir: &str, output: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let seq = TEMP_FILE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let temp_dir = std::env::temp_dir();
    let ssa_path = temp_dir.join(format!("brief_{pid}_{seq}.ssa"));
    let asm_path = temp_dir.join(format!("brief_{pid}_{seq}.s"));

    fs::write(&ssa_path, qbe_ir)
        .map_err(|err| format!("failed to write temporary QBE IR: {err}"))?;

    let result = run_qbe_and_link(&ssa_path, &asm_path, output);

    let _ = fs::remove_file(&ssa_path);
    let _ = fs::remove_file(&asm_path);

    result
}

fn run_qbe_and_link(ssa_path: &PathBuf, asm_path: &PathBuf, output: &Path) -> Result<(), String> {
    let qbe_output = Command::new("qbe")
        .arg("-o")
        .arg(asm_path)
        .arg(ssa_path)
        .output()
        .map_err(|err| {
            if err.kind() == ErrorKind::NotFound {
                "failed to run `qbe`: command not found (install QBE and ensure it is in PATH)"
                    .to_string()
            } else {
                format!("failed to run `qbe`: {err}")
            }
        })?;

    if !qbe_output.status.success() {
        let stderr = String::from_utf8_lossy(&qbe_output.stderr);
        return Err(format!("`qbe` failed:\n{stderr}"));
    }

    let cc_output = Command::new("cc")
        .arg(asm_path)
        .arg("-o")
        .arg(output)
        .output()
        .map_err(|err| format!("failed to run `cc`: {err}"))?;

    if !cc_output.status.success() {
        let stderr = String::from_utf8_lossy(&cc_output.stderr);
        return Err(format!("`cc` failed:\n{stderr}"));
    }

    Ok(())
}
