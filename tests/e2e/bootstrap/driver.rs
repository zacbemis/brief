use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::{REPO_ROOT, VENDORED_QBE};

use super::{assert_failure, build_stage1};

#[test]
fn stage_one_driver_matches_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_driver_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create driver test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("program.brf");

    // Auto-loading: no std files are passed, only `use` declarations. The IL
    // uses strings, lists, and a std module with its own dependencies.
    fs::write(
        &source,
        r#"
use std.Arr
use std.Str
use std.Ulng
fn main(): int {
    let text: Str = "hello"
    let values: Arr(int) = [40, 2]
    let digits: Str = Ulng.to_str(@convert(ulng, values.0))
    if text.length != 5 || values.0 != 40 || !digits.eq("40") { ret 1 }
    values.(1)
}
"#,
    )
    .unwrap();
    let stage0_exe = dir.join("stage0-out");
    let stage1_exe = dir.join("stage1-out");
    let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source)
        .arg("-o")
        .arg(&stage0_exe)
        .status()
        .expect("run stage 0 driver");
    let stage1_status = Command::new(&stage1)
        .arg(&source)
        .arg("-o")
        .arg(&stage1_exe)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .status()
        .expect("run stage 1 driver");
    assert!(stage0.success());
    assert!(stage1_status.success());
    assert_eq!(Command::new(&stage0_exe).status().unwrap().code(), Some(2));
    assert_eq!(Command::new(&stage1_exe).status().unwrap().code(), Some(2));

    // Every numeric module declared by num.brf is reachable by name, so both
    // stages resolve `std.Int`, `std.Sht`, `std.Flt`, and the rest alike.
    let numeric = dir.join("numeric.brf");
    fs::write(
        &numeric,
        r#"
use std.Arr
use std.Flt
use std.Int
use std.Sht
use std.Str

fn main(): int {
    if !Int.to_str(Int.parse("-7")).eq("-7") { ret 1 }
    if Sht.parse("12") != 12 { ret 2 }
    if Flt.parse("2.5") != 2.5 { ret 3 }
    0
}
"#,
    )
    .unwrap();
    let numeric0 = dir.join("numeric0");
    let numeric1 = dir.join("numeric1");
    let status0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&numeric)
        .arg("-o")
        .arg(&numeric0)
        .status()
        .expect("run stage 0 numeric program");
    let status1 = Command::new(&stage1)
        .arg(&numeric)
        .arg("-o")
        .arg(&numeric1)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .status()
        .expect("run stage 1 numeric program");
    assert!(status0.success());
    assert!(status1.success());
    assert_eq!(Command::new(&numeric0).status().unwrap().code(), Some(0));
    assert_eq!(Command::new(&numeric1).status().unwrap().code(), Some(0));

    // `--emit-qbe -o` writes IL to the file and nothing to stdout.
    let il = dir.join("program.ssa");
    let emitted = Command::new(&stage1)
        .args(["--emit-qbe", "-o"])
        .arg(&il)
        .arg(&source)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .output()
        .expect("emit QBE to file");
    assert!(emitted.status.success());
    assert!(emitted.stdout.is_empty());
    let text = fs::read_to_string(&il).expect("read emitted IL");
    assert!(text.contains("function"), "{text}");

    // Without `-o`, the default output is the first input's stem.
    let status = Command::new(&stage1)
        .current_dir(&dir)
        .arg("program.brf")
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .status()
        .expect("run stage 1 with a default output");
    assert!(status.success());
    assert_eq!(
        Command::new(dir.join("program")).status().unwrap().code(),
        Some(2)
    );

    // `--no-std` rejects std imports the same way stage 0 does.
    let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .args(["--emit-qbe", "--no-std"])
        .arg(&source)
        .output()
        .expect("run stage 0 without std");
    assert!(!stage0.status.success());
    assert_failure(
        Command::new(&stage1)
            .args(["--emit-qbe", "--no-std"])
            .arg(&source),
        None,
        "unknown module `std`",
    );

    // CLI shape: help succeeds, unknown options fail with a message.
    let help = Command::new(&stage1)
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("usage:"));
    let unknown = Command::new(&stage1)
        .arg("--bogus")
        .output()
        .expect("run unknown option");
    assert_eq!(unknown.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown option"));
    fs::remove_dir_all(&dir).expect("remove driver test directory");
}
