use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::harness::{REPO_ROOT, VENDORED_QBE};

use super::{assert_ok, build_eval_wrapper, build_stage1};

fn stage_two_sources(root: &Path) -> Vec<PathBuf> {
    let mut sources: Vec<PathBuf> = include_str!("../../../compiler/sources.txt")
        .lines()
        .map(|name| root.join("compiler").join(name))
        .collect();
    // Stage 1 does not load the standard library automatically, so the
    // self-host build supplies exactly the modules the compiler references.
    for rel in [
        "std/str.brf",
        "std/mem/memory.brf",
        "std/collections/arr.brf",
        "std/collections/vec.brf",
        "std/collections/hash.brf",
        "std/io/io.brf",
        "std/io/file.brf",
        "std/sys/libc.brf",
        "std/sys/c_string.brf",
        "std/num.brf",
    ] {
        sources.push(root.join(rel));
    }
    let errno = if cfg!(any(target_os = "macos", target_os = "freebsd")) {
        "std/sys/errno_bsd.brf"
    } else {
        "std/sys/errno_linux.brf"
    };
    sources.push(root.join(errno));
    sources
}

#[test]
fn stage_two_compiles_itself_and_matches_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_stage2_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create stage-2 test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);

    // Stage 2 is the compiler's own sources built by stage 1. Everything it
    // prints (type layouts, strings, wrappers) is stage-1 output.
    let mut emit = Command::new(&stage1);
    for source in stage_two_sources(Path::new(REPO_ROOT)) {
        emit.arg(source);
    }
    let emitted = assert_ok(&mut emit);
    let il = dir.join("stage2.ssa");
    let asm = dir.join("stage2.s");
    let stage2 = dir.join("brief-stage2");
    fs::write(&il, emitted.stdout).expect("write stage-2 QBE IL");
    assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
    assert_ok(Command::new("cc").arg(&asm).arg("-o").arg(&stage2));

    // The rebuilt compiler must compile the shared example like stage 0.
    let wrapper = build_eval_wrapper(&dir);
    let example = Path::new(REPO_ROOT).join("examples/bootstrap.brf");
    let emitted = assert_ok(Command::new(&stage2).arg(&example));
    let il = dir.join("example.ssa");
    let asm = dir.join("example.s");
    let exe = dir.join("example");
    let text = String::from_utf8(emitted.stdout).expect("UTF-8 QBE IL");
    fs::write(&il, text.replace("$main(", "$eval(")).expect("write example QBE IL");
    assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
    assert_ok(
        Command::new("cc")
            .arg(&asm)
            .arg(&wrapper)
            .arg("-o")
            .arg(&exe),
    );
    let output = Command::new(&exe).output().expect("run stage-2 example");
    assert!(output.status.success());
    assert_eq!(output.stdout, b"42\n");

    // Native programs (no wrapper) also compile and run.
    let addition = Path::new(REPO_ROOT).join("examples/add.brf");
    let emitted = assert_ok(Command::new(&stage2).arg(&addition));
    let il = dir.join("addition.ssa");
    let asm = dir.join("addition.s");
    let exe = dir.join("addition");
    fs::write(&il, emitted.stdout).expect("write addition QBE IL");
    assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
    assert_ok(Command::new("cc").arg(&asm).arg("-o").arg(&exe));
    assert_eq!(
        Command::new(&exe)
            .status()
            .expect("run compiled program")
            .code(),
        Some(2)
    );
    fs::remove_dir_all(&dir).expect("remove stage-2 test directory");
}
