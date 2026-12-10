use std::env;
use std::ffi::OsStr;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub fn compile_to_executable(qbe_ir: &str, output: &Path) -> Result<(), String> {
    let qbe_bin = env::var("QBE").unwrap_or_else(|_| "qbe".to_string());
    let qbe_output = run_piped_command(
        &qbe_bin,
        &[],
        qbe_ir.as_bytes(),
        Some("install QBE and ensure it is in PATH"),
    )?;

    let cc_bin = env::var("CC").unwrap_or_else(|_| "cc".to_string());
    let safe_output = safe_cc_output_path(output);
    let cc_args = [
        OsStr::new("-x"),
        OsStr::new("assembler"),
        OsStr::new("-"),
        OsStr::new("-o"),
        safe_output.as_os_str(),
    ];
    let _ = run_piped_command(&cc_bin, &cc_args, &qbe_output.stdout, None)?;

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
