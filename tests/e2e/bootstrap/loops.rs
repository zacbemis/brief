use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn loops_and_jumps_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_loops_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create loop test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("loops.brf");

    // Adapted from stage zero's control_flow and primitives tests.
    for body in [
        r#"
    let exclusive: int = 0
    let inclusive: int = 0
    let negative: int = 0
    for i: int in 0..5 { exclusive += i }
    for i: int in 0..=5 { inclusive += i }
    for i: int in -3..=3 { negative += i }
    for 5..5 { ret 1 }
    for 5..=4 { ret 1 }
    let visits: int = 0
    let limit: ulng = 3
    for 0..limit { for 0..=2 { visits += 1 } }
    if exclusive != 10 || inclusive != 15 || negative != 0 || visits != 9 { ret 1 }
    42
"#,
        r#"
    let checks: int = 0
    let n: int = 0
    let a: int = 0
    let b: int = 1
    for ({ checks += 1
        n < 10
    }) {
        let next: int = a + b
        a = b
        b = next
        n += 1
        if n > 10 { ret 1 }
        cont
    }
    if a != 55 || checks != 11 { ret 1 }
    42
"#,
        r#"
    let r: int = 0
    let grid: int = 0
    for {
        if r == 4 { break }
        r += 1
        for c: int in 0..5 {
            if c == 1 { cont }
            if c == 4 { break }
            grid += 1
        }
        cont
        grid += 1000
    }
    if r != 4 || grid != 12 { ret 1 }
    42
"#,
        r#"
    let calls: int = 0
    let start: int = 1
    let end: int = 5
    let sum: int = 0
    for start: int in { calls += 1
        start
    }..{ calls *= 10
        start = 99
        end
    } {
        sum += start
        end = 0
    }
    if calls != 10 || sum != 10 || start != 99 || end != 0 { ret 1 }
    42
"#,
        r#"
    for {
        for ({ break }) { ret 1 }
        ret 1
    }
    let n: int = 0
    for n < 5 {
        n += 1
        for 0..{ cont } { ret 1 }
        ret 1
    }
    if n != 5 { ret 1 }
    42
"#,
        "for { ret 42\nbreak }",
        "for { for (1 << { ret 42 })..{ break } {} }",
        "for { true && { break } }\n42",
        "let sum: int = 0\nfor i: int in 0..=3 { sum += i }\n-sum + 48",
        "for 0..1 { if true { 1 } else { false } }\n42",
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n")).expect("write loop case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{body}");
        }
    }

    for (ty, max) in [
        ("byt", "255"),
        ("sht", "32767"),
        ("usht", "65535"),
        ("int", "2147483647"),
        ("uint", "4294967295"),
        ("lng", "9223372036854775807"),
        ("ulng", "18446744073709551615"),
    ] {
        let input = format!(
            r#"
fn main(): int {{
    let max: {ty} = {max}
    let visits: int = 0
    for i: {ty} in (max - 1)..=max {{
        visits += 1
        if visits > 2 {{ ret 1 }}
        cont
    }}
    if visits != 2 {{ ret 1 }}
    for i: {ty} in 0..max {{
        visits += 1
        if visits > 3 {{ ret 1 }}
        i = max
    }}
    if visits != 3 {{ ret 1 }}
    42
}}
"#
        );
        fs::write(&source, input).expect("write range boundary case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{ty}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{ty}");
        }
    }

    for (body, diagnostic) in [
        ("break\n0", "`break` outside of a loop"),
        ("ret 42\ncont", "`cont` outside of a loop"),
        ("for 1 { break }\n0", "expected `bln`, found `int`"),
        ("for false { ret 42 }", "expected `int`, found `[]`"),
        ("for i in 0..2 {}\n0", "expected `:`"),
        ("for i: int in 0 {}\n0", "expected `..` or `..=`"),
        (
            "for i: flt in 0.0..1.0 {}\n0",
            "range loop variable must be an integer type",
        ),
        ("for 1.5..2.5 {}\n0", "range bounds must be an integer type"),
        (
            "for i: byt in 0..256 {}\n0",
            "integer literal does not fit in `byt`",
        ),
        (
            "let end: int = 3\nfor i: sht in 0..end {}\n0",
            "expected `sht`, found `int`",
        ),
        ("for i: int in i..2 {}\n0", "undefined variable `i`"),
        (
            "for i: int in 0..2 { let i: int = 0 }\n0",
            "duplicate variable `i` in the same scope",
        ),
        ("for i: int in 0..2 {}\ni", "undefined variable `i`"),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid loop case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    #[cfg(unix)]
    for body in ["for true { 1 / 0 }\n42", "for 0..=0 { 1 << -1 }\n42"] {
        use std::os::unix::process::ExitStatusExt;
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write loop trap case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove loop test directory");
}
