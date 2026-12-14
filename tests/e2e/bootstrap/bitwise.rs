use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn bitwise_operators_match_stage_zero() {
    let root = Path::new(REPO_ROOT);
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_bitwise_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create bitwise test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(root, &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("bitwise.brf");

    let sample = root.join("examples/bitwise.brf");
    for output in run_both(&dir, &stage1, &sample, &wrapper) {
        assert!(
            output.status.success(),
            "{}: {}",
            sample.display(),
            output.status
        );
        assert_eq!(output.stdout, b"42\n");
    }

    // Ported from the stage-0 bitwise tests, using the stage-1 subset of Brief.
    for body in [
        r#"
    ((37 & 15) == 5 && (37 | 10) == 47 && (37 ^ 7) == 34
        && (~1 + 2) == 0 && (8 >> 1 + 1) == 2 && (24 >> 1 >> 2) == 3
        && (1 << 2 | 3) == 7 && (1 | 1 ^ 1) == 1 && (1 ^ 1 & 0) == 1
        && 1 << 2 < 5 && (2 + 3 << 1) == 10) || { ret 0 }
    ret 42
"#,
        r#"
    let b: byt = 129
    let s: sht = -32768
    let h: usht = 32768
    let one: sht = 1
    let shift: lng = 7
    let mask: byt = ~(1 << shift)
    (~b == 126 && b << 1 == 2 && b >> 7 == 1 && (b << 4) >> 4 == 1
        && ~s == 32767 && s << 1 == 0 && s >> 15 == -1 && (one << 15) >> 15 == -1
        && ~h == 32767 && h >> 15 == 1 && mask == 127) || { ret 0 }
    ret 42
"#,
        r#"
    let u: uint = 1 << 31
    let ul: ulng = 1 << 63
    let sl: lng = -9223372036854775808
    let count: ulng = 63
    let count32: sht = 31
    (u >> count32 == 1 && ul >> count == 1 && sl >> count == -1
        && (1 << count32) == u && (1 << count) == ul && (u >> 0) == u
        && (~ul & ul) == 0) || { ret 0 }
    ret 42
"#,
        r#"
    let x: int = 6
    x &= {
        x = 0
        3
    }
    x |= 1 << 5
    x ^= 8
    x <<= 1
    x >>= 1
    let ticks: int = 0
    let masked: int = 0 & {
        ticks += 1
        2
    }
    (ticks == 1 && masked == 0 && !(false && (1 << -1) == 0)) || { ret 0 }
    ret x
"#,
        "let n: lng = (4294967296 << { ret 42 }) & 7\n0",
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n")).expect("write bitwise case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{body}");
        }
    }

    for (body, diagnostic) in [
        ("~true", "expected integer type, found `bln`"),
        ("'a' | 'b'", "expected integer type, found `chr`"),
        ("1.0 ^ 2.0", "expected integer type, found `dbl`"),
        ("1 << false", "expected integer type, found `bln`"),
        (
            "let a: int = 1\nlet b: uint = 2\na ^ b",
            "expected `int`, found `uint`",
        ),
        (
            "let a: int = 1\na <<= false\na",
            "expected integer type, found `bln`",
        ),
        (
            "let a: bln = true\na &= false\n0",
            "expected integer type, found `bln`",
        ),
        (
            "let a: int = 1\na < < = 2\na",
            "expected an arithmetic expression",
        ),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid bitwise case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    #[cfg(unix)]
    for body in [
        "1 << -1",
        "1 >> 32",
        "let x: byt = 1\nx <<= 8\n0",
        "let x: sht = -1\nlet count: sht = -1\nx >>= count\n0",
        "let x: ulng = 1\nlet count: ulng = 64\nx <<= count\n0",
        "let count: ulng = 4294967297\n1 << count",
        "let count: lng = -4294967295\n1 >> count",
        "true && (1 << -1) == 0\n42",
    ] {
        use std::os::unix::process::ExitStatusExt;
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write shift trap case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove bitwise test directory");
}
