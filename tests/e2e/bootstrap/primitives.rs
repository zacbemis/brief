use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn primitive_types_match_stage_zero() {
    let dir =
        std::env::temp_dir().join(format!("brief_bootstrap_primitives_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create primitive test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("primitives.brf");

    // Adapted from tests/e2e/primitives.rs to avoid features not yet in stage 1.
    for body in [
        r#"
    let b: byt = 255
    b += 2
    let s: sht = -32768
    s -= 1
    let h: usht = 65535
    h += 1
    let u: uint = 4294967295
    u /= 2
    let low: lng = -9223372036854775808
    let high: lng = low - 1
    let big: ulng = 18446744073709551615
    let half: ulng = big / 2
    let wrap: ulng = big + 1
    (b == 1 && s == 32767 && h == 0 && u == 2147483647
        && low / 2 == -4611686018427387904 && low % 3 == -2
        && high == 9223372036854775807 && half == 9223372036854775807
        && big % 2 == 1 && wrap == 0) || { ret 0 }
    ret 42
"#,
        r#"
    let f: flt = 1.5
    f += -0.25
    f *= 2.0
    let d: dbl = 1.5e2
    d /= 3.0
    d -= 7.5
    let big_f: flt = 16777216.0
    let big_d: dbl = 16777216.0
    let fsub: flt = 1e-45
    let dsub: dbl = 5e-324
    let z: dbl = 0.0
    let nz: dbl = -0.0
    let nan: dbl = z / z
    let inf: dbl = 1.0 / z
    let ninf: dbl = 1.0 / -z
    (f == 2.5 && +f == 2.5 && -f == -2.5 && d == 42.5
        && 1.0 + big_f == big_f && big_d + 1.0 == 16777217.0
        && fsub > 0.0 && dsub > 0.0 && z == nz && 1.0 / nz < -1e300
        && nan != nan && !(nan == nan) && !(nan < z) && !(nan >= z)
        && inf > 1e300 && ninf < -1e300) || { ret 0 }
    ret 42
"#,
        r#"
    let letter: chr = '\x41'
    let accent: chr = 'é'
    let rocket: chr = '\u{1F680}'
    let zero: chr = '\0'
    let empty: [] = []
    empty = { [] }
    (letter == 'A' && '\n' < '\r' && '\t' < '\n' && zero == '\x00'
        && '\\' == '\x5c' && '\'' == '\u{27}' && '\"' == '\x22'
        && 'z' < accent && accent < rocket && rocket == '🚀') || { ret 0 }
    ret 42
"#,
        "let x: lng = 4294967296 + { ret 42 }\n0",
        r#"
    let n: byt = { 0 + 255 }
    let m: byt = 1 + n
    let outer: lng = 4294967296
    let inner: lng = {
        let outer: lng = outer + 1
        outer
    }
    (m == 0 && outer == 4294967296 && inner == 4294967297 && 4294967296 == outer) || { ret 0 }
    ret 42
"#,
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write primitive case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{body}");
        }
    }

    for (body, diagnostic) in [
        (
            "let x: byt = 256\n0",
            "integer literal does not fit in `byt`",
        ),
        (
            "let x: byt = 256 + { ret 42 }\n0",
            "integer literal does not fit in `byt`",
        ),
        (
            "let x: byt = { ret 42\n256 }\n0",
            "integer literal does not fit in `byt`",
        ),
        (
            "let x: lng = -9223372036854775809\n0",
            "integer literal does not fit in `lng`",
        ),
        (
            "let x: ulng = 18446744073709551616\n0",
            "integer literal does not fit in `ulng`",
        ),
        (
            "let x: uint = -1\n0",
            "cannot apply unary `-` to unsigned type `uint`",
        ),
        (
            "let x: flt = 1e40\n0",
            "float literal does not fit in `flt`",
        ),
        (
            "let x: dbl = 1e400\n0",
            "float literal does not fit in `dbl`",
        ),
        ("let x: dbl = 1e-\n0", "invalid float literal"),
        ("let x: flt = 1\n0", "expected `flt`, found `int`"),
        (
            "let x: lng = 1\nlet y: int = x\n0",
            "expected `int`, found `lng`",
        ),
        ("let x: flt = 1.5\nx %= 1.0\n0", "requires integer type"),
        (
            "let x: chr = 'a' + 'b'\n0",
            "expected numeric type, found `chr`",
        ),
        ("let x: chr = 'ab'\n0", "unterminated character literal"),
        ("let x: chr = '\\u{D800}'\n0", "invalid Unicode escape"),
        ("let x: chr = '\\x80'\n0", "hex escape out of ASCII range"),
        ("let x: [] = 1\n0", "expected `[]`, found `int`"),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid primitive case");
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
        "let x: lng = -9223372036854775808\nx /= -1\n0",
        "let x: sht = -32768\nx %= -1\n0",
        "let x: uint = 2147483648\nlet zero: uint = 0\nx / zero\n0",
    ] {
        use std::os::unix::process::ExitStatusExt;
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write primitive trap case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove primitive test directory");
}
