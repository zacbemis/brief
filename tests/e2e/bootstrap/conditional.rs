use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn conditional_branches_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!(
        "brief_bootstrap_conditional_{}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create conditional test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("conditional.brf");

    // Adapted from tests/e2e/control_flow.rs for the stage-1 language subset.
    for body in [
        r#"
    let x: int = 8
    let nested: int = if x > 5 {
        if x % 2 == 0 { 10 }
        else { 20 }
    }
    else { 30 }
    let from_block: int = if { let d: int = x * 2
        d == 16
    } { 32 } else { 99 }
    nested + from_block
"#,
        r#"
    let evals: int = 0
    let branch: int = if { evals += 1
        false
    } { 30 } else if { evals += 1
        true
    } { 40 } else if { evals += 1
        true
    } { 50 } else { 60 }
    branch + evals
"#,
        r#"
    let x: int = 10 + if true { 2 } else { 5 } * 4
    x = if x == 18 { x + 2 } else { 0 }
    x += if false { 100 } else { x = 1000
        25
    }
    x + -if true { 3 } else { 9 }
"#,
        r#"
    let x: int = 10
    if x > 5 { x += 7
        123
    }
    if x < 0 { x += 100 } else if x == 17 { x *= 2 }
    if true { x += 8
        true
    } else { 1.0 }
    x
"#,
        r#"
    let outer: int = 10
    let shadowed: int = if true {
        let outer: int = 31
        outer + 1
    } else { outer + 1 }
    outer + shadowed
"#,
        r#"
    let yes: bln = if false { false } else { true }
    let narrow: byt = if yes { 255 } else { 0 }
    let big: lng = if yes { 4294967296 } else if false { 0 } else { 1 }
    let float: flt = if yes { 1.5 } else { 2.5 }
    let ordinal: chr = if yes { 'A' } else { 'Z' }
    let nothing: [] = if yes { [] } else { }
    if narrow == 255 && big == 4294967296 && float == 1.5 && ordinal == 'A' {
        ret 42
    } else { ret 1 }
"#,
        r#"
    let big: lng = 4294967296
    (if false { 4294967297 } else { big }) == big && { ret 42 }
    ret 0
"#,
        r#"
    let value: int = if true { 42 } else { 1 / (2 - 2) }
    let v: int = if value == 42 { value } else { ret 1 }
    false && if true { ret 1 } else { true }
    v
"#,
        r#"
    if false { ret 1 } else if true { ret 42 } else { ret 2 }
    1 / 0
"#,
        "if { ret 42 } { ret 1 } else { ret 2 }",
        "if { ret 42 } { [] }",
        "if false { ret 1 } else { ret 42 }",
        "if false { 0 } else if true { (if false { 1.0 } else { true }) }\n42",
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write conditional case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{body}");
        }
    }

    for (body, diagnostic) in [
        ("if 1 { 2 } else { 3 }", "expected `bln`, found `int`"),
        ("if {} { 2 } else { 3 }", "expected `bln`, found `[]`"),
        (
            "let x: int = if true { 1 }\nx",
            "expected `int`, found `[]`",
        ),
        (
            "let x: int = if true { 1 } else if false { 2 }\nx",
            "expected `int`, found `[]`",
        ),
        (
            "if true { 1 } else { false }",
            "expected `int`, found `bln`",
        ),
        ("if true { [] } else { 2 }", "expected `[]`, found `int`"),
        ("if false { 2 } else { [] }", "expected `int`, found `[]`"),
        (
            "if true { 1 } else if false { 2 } else { true }",
            "expected `int`, found `bln`",
        ),
        (
            "if true { let a: int = 1\na } else { a }",
            "undefined variable `a`",
        ),
        (
            "if true { let a: int = 1\na } else { 2 }\na",
            "undefined variable `a`",
        ),
        (
            "let a: byt = if true { 256 } else { 1 }\n0",
            "integer literal does not fit in `byt`",
        ),
        ("if true { 42 } else 0", "expected `{`"),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid conditional case");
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
        "if true { 1 / 0 } else { 42 }",
        "if false { 42 } else if true { 1 << -1 } else { 1 }",
    ] {
        use std::os::unix::process::ExitStatusExt;
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write conditional trap case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove conditional test directory");
}
