use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::{ARR_SOURCE, REPO_ROOT, STR_SOURCE, VENDORED_QBE};

use super::{assert_failure, assert_ok, build_stage1};

fn build_and_run(dir: &Path, stage1: &Path, stage0: bool, sources: &[&Path], args: &[&str]) -> i32 {
    let il = dir.join("args.ssa");
    let asm = dir.join("args.s");
    let exe = dir.join("args");
    let mut command = if stage0 {
        let mut command = Command::new(env!("CARGO_BIN_EXE_brief"));
        command.arg("--emit-qbe");
        command
    } else {
        let mut command = Command::new(stage1);
        command.arg("--emit-qbe");
        command
    };
    let emitted = assert_ok(command.args(sources));
    fs::write(&il, emitted.stdout).expect("write QBE IL");
    assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
    assert_ok(Command::new("cc").arg(&asm).arg("-o").arg(&exe));
    Command::new(&exe)
        .args(args)
        .status()
        .expect("run argument program")
        .code()
        .expect("program exited by signal")
}

#[test]
fn main_arguments_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_args_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create main-args test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("args.brf");

    fs::write(
        &source,
        r#"
use std.Arr
use std.Str
fn main(args: Arr(Str)): int {
    if args.length != 4 { ret 1 }
    if args.(0).length == 0 { ret 2 }
    if args.(1) != "alpha" { ret 3 }
    if args.(2) != "beta" { ret 4 }
    if args.(3) != "" { ret 5 }
    @convert(int, args.length) + 38
}
"#,
    )
    .unwrap();
    let inputs = [
        source.as_path(),
        Path::new(STR_SOURCE),
        Path::new(ARR_SOURCE),
    ];
    for args in [
        &["alpha", "beta", ""][..],
        &[][..],
        &["alpha", "beta", "", "extra"][..],
    ] {
        let stage0 = build_and_run(&dir, &stage1, true, &inputs, args);
        let stage1 = build_and_run(&dir, &stage1, false, &inputs, args);
        assert_eq!(stage0, stage1, "arguments {args:?}");
    }
    assert_eq!(
        build_and_run(&dir, &stage1, false, &inputs, &["alpha", "beta", ""]),
        42
    );
    assert_eq!(build_and_run(&dir, &stage1, false, &inputs, &[]), 1);

    // The wrapper builds `Arr(Str)` from `argv`, so whitespace and Unicode
    // survive without copying the bytes.
    fs::write(
        &source,
        r#"
use std.Arr
use std.Str
fn main(args: Arr(Str)): int {
    if args.(1) != "a b" || args.(2) != "\u{1F680}" || args.(3) != "" { ret 1 }
    if args.(1).(1) != ' ' { ret 2 }
    42
}
"#,
    )
    .unwrap();
    assert_eq!(
        build_and_run(&dir, &stage1, false, &inputs, &["a b", "\u{1F680}", ""]),
        42
    );
    assert_eq!(
        build_and_run(&dir, &stage1, true, &inputs, &["a b", "\u{1F680}", ""]),
        42
    );

    for (input, diagnostic) in [
        (
            "fn main(x: int): int { 0 }",
            "`main` parameter must have type `Arr(Str)`, got `int`",
        ),
        (
            "fn main(a: int, b: int): int { 0 }",
            "`main` function can take at most 1 parameter",
        ),
        (
            "fn main(x: []): int { 0 }",
            "`main` parameter must have type `Arr(Str)`",
        ),
    ] {
        fs::write(&source, input).unwrap();
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {input}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    // The wrong array constructor must be rejected even when std is loaded.
    fs::write(&source, "use std.Arr\nfn main(args: Arr(int)): int { 0 }").unwrap();
    let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--emit-qbe")
        .args([&source, Path::new(STR_SOURCE), Path::new(ARR_SOURCE)])
        .output()
        .expect("run stage 0");
    assert!(!stage0.status.success());
    assert_failure(
        Command::new(&stage1).args([&source, Path::new(STR_SOURCE), Path::new(ARR_SOURCE)]),
        None,
        "`main` parameter must have type `Arr(Str)`",
    );
    fs::remove_dir_all(&dir).expect("remove main-args test directory");
}
