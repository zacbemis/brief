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

#[test]
fn bundled_qbe_and_auto_loaded_std_work_standalone() {
    let dir = std::env::temp_dir().join(format!("brief_cli_standalone_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let fake_bin = dir.join("bin");
    let cache_dir = dir.join("cache");
    fs::create_dir_all(&fake_bin).expect("create fake bin dir");
    fs::create_dir_all(&cache_dir).expect("create cache dir");

    // Put a failing `qbe` ahead in PATH to verify `brief` uses its bundled QBE by default.
    let poisoned_qbe = fake_bin.join("qbe");
    fs::write(&poisoned_qbe, "#!/bin/sh\necho poisoned >&2\nexit 99\n")
        .expect("write poisoned qbe");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&poisoned_qbe, fs::Permissions::from_mode(0o755))
            .expect("chmod poisoned qbe");
    }

    let path_env = match std::env::var_os("PATH") {
        Some(existing) => {
            let mut combined = fake_bin.as_os_str().to_os_string();
            combined.push(":");
            combined.push(existing);
            combined
        }
        None => fake_bin.as_os_str().to_os_string(),
    };

    // Exercises transitive auto-loading: `std.Vec` -> `std.memory`, `std.IO` -> `std.Str` + `std.Sys.LibC`,
    // plus qualified `std.Arr` without a `use` statement.
    let src_path = dir.join("standalone.brf");
    let out_bin = dir.join("standalone");
    fs::write(
        &src_path,
        r#"
use std.IO
use std.Vec

fn main(): int {
    let v: Vec(int) = [10, 20, 30]
    v.add(40)
    let a: std.Arr(int) = [1, 2, 3]
    let label: std.Str = "ok"
    if v.len() == 4 && v.3 == 40 && a.2 == 3 && label == "ok" {
        IO.print(label)
        IO.flush()
        v.free()
        0
    } else {
        v.free()
        1
    }
}
"#,
    )
    .expect("write standalone.brf");

    let build = Command::new(env!("CARGO_BIN_EXE_brief"))
        .current_dir(&dir)
        .env("PATH", &path_env)
        .env("XDG_CACHE_HOME", &cache_dir)
        .env_remove("QBE")
        .arg(&src_path)
        .arg("-o")
        .arg(&out_bin)
        .output()
        .expect("run standalone brief");
    assert!(
        build.status.success(),
        "standalone build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr),
    );

    let run = Command::new(&out_bin)
        .output()
        .expect("run standalone binary");
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(run.stdout, b"ok");

    // Explicit `QBE` env override still takes precedence over bundled QBE.
    let override_build = Command::new(env!("CARGO_BIN_EXE_brief"))
        .current_dir(&dir)
        .env("QBE", &poisoned_qbe)
        .arg(&src_path)
        .arg("-o")
        .arg(dir.join("should_fail"))
        .output()
        .expect("run brief with QBE override");
    assert!(!override_build.status.success());
    assert!(
        String::from_utf8_lossy(&override_build.stderr).contains("poisoned"),
        "expected poisoned QBE error, got: {}",
        String::from_utf8_lossy(&override_build.stderr)
    );

    // `--no-std` disables embedded std auto-loading.
    let no_std = Command::new(env!("CARGO_BIN_EXE_brief"))
        .current_dir(&dir)
        .arg("--no-std")
        .arg(&src_path)
        .arg("--emit-qbe")
        .output()
        .expect("run brief --no-std");
    assert!(!no_std.status.success());
    assert!(
        String::from_utf8_lossy(&no_std.stderr).contains("unknown module `std`"),
        "expected missing std error under --no-std, got: {}",
        String::from_utf8_lossy(&no_std.stderr)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn main_receives_cli_args_as_arr_of_str() {
    use std::ffi::OsStr;

    use crate::harness::compile_sources_with_args;

    // 1. Echo all args (including argv[0], empty arg "", UTF-8 arg, and numbers).
    let echo_src = r#"
use std.Arr
use std.IO
use std.Str

fn main(args: Arr(Str)): int {
    for i: ulng in 0..args.len() {
        IO.println(args.(i))
    }
    0
}
"#;
    let out = compile_sources_with_args(
        "cli_args_echo",
        echo_src,
        &[],
        &[
            OsStr::new("hello"),
            OsStr::new(""),
            OsStr::new("café 🚀"),
            OsStr::new("123"),
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8(out.stdout).expect("valid utf8");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 5, "stdout:\n{stdout}");
    assert!(lines[0].contains("cli_args_echo"), "argv[0]: {}", lines[0]);
    assert_eq!(&lines[1..], &["hello", "", "café 🚀", "123"]);

    // 2. Zero extra arguments (only argv[0]) + qualified `std.Arr(std.Str)` without `use`.
    let no_args_src = r#"
fn main(args: std.Arr(std.Str)): int {
    if args.len() == 1 && !args.0.is_empty() { 0 } else { 1 }
}
"#;
    let out_none = compile_sources_with_args("cli_args_none", no_args_src, &[], &[]);
    assert_eq!(out_none.status.code(), Some(0));

    // 3. Parsing numeric CLI arguments + recursive call to `main(args.slice(...))`.
    let sum_src = r#"
use std.Arr
use std.Int
use std.Str

fn main(args: Arr(Str)): int {
    if args.len() <= 1 {
        ret 0
    }
    Int.parse(args.1) + main(args.slice(1, args.len()))
}
"#;
    let out_sum = compile_sources_with_args(
        "cli_args_sum_recursive",
        sum_src,
        &[],
        &[OsStr::new("10"), OsStr::new("25"), OsStr::new("7")],
    );
    assert_eq!(out_sum.status.code(), Some(42));

    // 4. Invalid UTF-8 in argv traps cleanly via `Str.from`.
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        use std::os::unix::process::ExitStatusExt as _;

        let trap_signal = crate::harness::compile_source_expect_signal(
            "cli_args_trap",
            "fn main(): int { @trap() }",
        );
        let bad = OsStr::from_bytes(&[0xff, 0xfe]);
        let out_bad = compile_sources_with_args("cli_args_invalid_utf8", echo_src, &[], &[bad]);
        assert_eq!(out_bad.status.signal(), Some(trap_signal));
    }
}

#[test]
fn release_flag_builds_smaller_working_binaries() {
    let dir = std::env::temp_dir().join(format!("brief_cli_release_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create release test directory");
    let source = dir.join("hello.brf");
    fs::write(&source, "fn main(): int { 42 }\n").expect("write release source");
    let dev = dir.join("dev");
    let release = dir.join("release");

    let dev_build = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source)
        .arg("-o")
        .arg(&dev)
        .output()
        .expect("run stage 0 dev build");
    assert!(
        dev_build.status.success(),
        "stage 0 dev build failed:\n{}",
        String::from_utf8_lossy(&dev_build.stderr)
    );
    let release_build = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--release")
        .arg(&source)
        .arg("-o")
        .arg(&release)
        .output()
        .expect("run stage 0 release build");
    assert!(
        release_build.status.success(),
        "stage 0 release build failed:\n{}",
        String::from_utf8_lossy(&release_build.stderr)
    );
    assert_eq!(Command::new(&dev).output().unwrap().status.code(), Some(42));
    assert_eq!(
        Command::new(&release).output().unwrap().status.code(),
        Some(42)
    );
    if cfg!(target_os = "linux") {
        let dev_size = fs::metadata(&dev).unwrap().len();
        let release_size = fs::metadata(&release).unwrap().len();
        assert!(
            release_size < dev_size,
            "release ({release_size}) should be smaller than dev ({dev_size})"
        );
    }

    let help = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--help")
        .output()
        .expect("run brief --help");
    assert!(help.status.success());
    assert!(
        String::from_utf8_lossy(&help.stdout).contains("[--release]"),
        "usage should advertise --release"
    );
    fs::remove_dir_all(&dir).expect("remove release test directory");
}
