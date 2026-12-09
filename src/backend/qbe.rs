use std::fmt::Write as _;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::common::Type;
use crate::ir::{IrProgram, IrTerminator, IrValue};

pub fn emit(program: &IrProgram) -> String {
    let mut out = String::new();

    for (idx, func) in program.functions.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let ret_ty = qbe_type(func.return_type);
        let linkage = if func.name == "main" { "export " } else { "" };
        let _ = writeln!(out, "{linkage}function {ret_ty} ${}() {{", func.name);
        for block in &func.blocks {
            let _ = writeln!(out, "@{}", block.label);
            match block.terminator {
                IrTerminator::Ret(IrValue::ConstInt(v)) => {
                    let _ = writeln!(out, "    ret {v}");
                }
            }
        }
        out.push_str("}\n");
    }

    out
}

fn qbe_type(ty: Type) -> &'static str {
    match ty {
        Type::Int => "w",
    }
}

pub fn compile_to_executable(qbe_ir: &str, output: &Path) -> Result<(), String> {
    let pid = std::process::id();
    let temp_dir = std::env::temp_dir();
    let ssa_path = temp_dir.join(format!("brief_{pid}.ssa"));
    let asm_path = temp_dir.join(format!("brief_{pid}.s"));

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
