use std::fs;
use std::process::Command;

use crate::harness::{compile_source_expect_err, compile_with_str_and_run};

#[test]
fn cli_flags_errors_and_large_piped_qbe() {
    // `--help` exits 0 and prints usage to stdout.
    let help = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--help")
        .output()
        .expect("run brief --help");
    assert!(help.status.success(), "help should exit 0");
    assert!(
        String::from_utf8_lossy(&help.stdout).contains("usage: brief"),
        "help should print usage to stdout"
    );
    assert!(help.stderr.is_empty(), "help should not write to stderr");

    // Missing input file reports a clean read error.
    let missing_path =
        std::env::temp_dir().join(format!("brief_nonexistent_{}.brf", std::process::id()));
    let missing = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&missing_path)
        .output()
        .expect("run brief on missing file");
    assert!(!missing.status.success());
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(stderr.contains("failed to read"), "got: {stderr}");

    // Compile failure exits non-zero, reports diagnostic to stderr, and produces no output binary.
    let err = compile_source_expect_err("cli_compile_err", "fn main(): int { 1 + true }\n");
    assert!(
        err.contains("expected `int`, found `bln`"),
        "unexpected stderr: {err}"
    );

    // `--emit-qbe` writes QBE IL to stdout without needing a linker.
    let emit_src = std::env::temp_dir().join(format!("brief_cli_emit_{}.brf", std::process::id()));
    fs::write(&emit_src, "fn main(): int { 42 }\n").expect("write temp source");
    let emit = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&emit_src)
        .arg("--emit-qbe")
        .output()
        .expect("run brief --emit-qbe");
    let _ = fs::remove_file(&emit_src);
    assert!(emit.status.success(), "emit-qbe should succeed");
    assert!(
        String::from_utf8_lossy(&emit.stdout).contains("export function w $main()"),
        "unexpected emit-qbe stdout: {}",
        String::from_utf8_lossy(&emit.stdout)
    );

    // Large program (>128 KB QBE IL) exercises piped `qbe` -> `cc` streaming without pipe deadlock.
    let mut big = String::from("use std.Str\nfn main(): int {\n    let acc: int = 0\n");
    for i in 0..600 {
        big.push_str(&format!(
            "    if Str.eq(\"str_literal_payload_{i:04}\", \"str_literal_payload_{i:04}\") {{ acc += 1 }}\n"
        ));
    }
    big.push_str("    if acc == 600 { 0 } else { 1 }\n}\n");
    assert_eq!(compile_with_str_and_run("large_piped_qbe_il", &big), 0);

    // Extensionless input in CWD passed via absolute path must not be overwritten by default output.
    let dir = std::env::temp_dir().join(format!("brief_cli_abs_guard_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    let src_path = dir.join("plain");
    let src_text = "fn main(): int { 7 }\n";
    fs::write(&src_path, src_text).expect("write extensionless input");

    let build = Command::new(env!("CARGO_BIN_EXE_brief"))
        .current_dir(&dir)
        .arg(&src_path)
        .output()
        .expect("run brief on absolute extensionless input");
    assert!(
        build.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert_eq!(
        fs::read_to_string(&src_path).expect("read original source"),
        src_text,
        "source file was overwritten"
    );
    assert!(
        dir.join("plain.out").exists(),
        "expected fallback output plain.out"
    );
    let _ = fs::remove_dir_all(&dir);
}
