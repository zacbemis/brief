use std::fs;
use std::process::Command;

fn compile_source_and_run(name: &str, source: &str) -> i32 {
    let temp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let source_path = temp_dir.join(format!("brief_e2e_{name}_{pid}.brf"));
    let output_bin = temp_dir.join(format!("brief_e2e_{name}_{pid}"));

    fs::write(&source_path, source).expect("failed to write temporary .brf source");

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source_path)
        .arg("-o")
        .arg(&output_bin)
        .output()
        .expect("failed to invoke brief compiler");

    let _ = fs::remove_file(&source_path);

    assert!(
        compile.status.success(),
        "failed to compile `{name}`:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
    );

    let run = Command::new(&output_bin)
        .output()
        .expect("failed to run compiled binary");

    let _ = fs::remove_file(&output_bin);

    run.status
        .code()
        .expect("compiled binary terminated by signal")
}

fn compile_source_expect_err(name: &str, source: &str) -> String {
    let temp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let source_path = temp_dir.join(format!("brief_e2e_err_{name}_{pid}.brf"));
    let output_bin = temp_dir.join(format!("brief_e2e_err_{name}_{pid}"));

    fs::write(&source_path, source).expect("failed to write temporary .brf source");

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source_path)
        .arg("-o")
        .arg(&output_bin)
        .output()
        .expect("failed to invoke brief compiler");

    let _ = fs::remove_file(&source_path);
    let produced_binary = output_bin.exists();
    let _ = fs::remove_file(&output_bin);

    assert!(
        !compile.status.success(),
        "expected `{name}` to fail compilation, but it succeeded"
    );
    assert!(
        !produced_binary,
        "expected failed compilation `{name}` not to produce an output binary"
    );

    String::from_utf8_lossy(&compile.stderr).into_owned()
}

#[test]
fn base_literal() {
    assert_eq!(
        compile_source_and_run("base_literal", "fn main: int {\n    1\n}\n"),
        1
    );
}

#[test]
fn base_add() {
    assert_eq!(
        compile_source_and_run("base_add", "fn main: int {\n    1 + 1\n}\n"),
        2
    );
}

#[test]
fn base_sub() {
    assert_eq!(
        compile_source_and_run("base_sub", "fn main: int {\n    1 - 1\n}\n"),
        0
    );
}

#[test]
fn base_mul() {
    assert_eq!(
        compile_source_and_run("base_mul", "fn main: int {\n    1 * 1\n}\n"),
        1
    );
}

#[test]
fn base_div() {
    assert_eq!(
        compile_source_and_run("base_div", "fn main: int {\n    1 / 1\n}\n"),
        1
    );
}

#[test]
fn arithmetic_precedence_and_grouping() {
    assert_eq!(
        compile_source_and_run("prec", "fn main: int { 1 + 2 * 3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("group", "fn main: int { (1 + 2) * 3 }"),
        9
    );
}

#[test]
fn arithmetic_associativity() {
    assert_eq!(
        compile_source_and_run("sub_assoc", "fn main: int { 20 - 7 - 3 }"),
        10
    );
    assert_eq!(
        compile_source_and_run("div_assoc", "fn main: int { 24 / 6 / 2 }"),
        2
    );
}

#[test]
fn arithmetic_remainder_unary_and_block() {
    assert_eq!(compile_source_and_run("rem", "fn main: int { 17 % 5 }"), 2);
    assert_eq!(
        compile_source_and_run("unary", "fn main: int { 10 + -3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("neg_group", "fn main: int { -(3 - 8) }"),
        5
    );
    assert_eq!(
        compile_source_and_run("block_expr", "fn main: int { { 2 + 3 } * 4 }"),
        20
    );
}

#[test]
fn fails_on_lexer_errors() {
    let err = compile_source_expect_err("bad_char", "fn main: int {\n    1 @ 2\n}\n");
    assert!(err.contains(":2:7: error:"), "got: {err}");
    assert!(err.contains("unexpected character `@`"), "got: {err}");
}

#[test]
fn fails_on_syntax_errors() {
    let missing_rhs = compile_source_expect_err("missing_rhs", "fn main: int {\n    1 +\n}\n");
    assert!(
        missing_rhs.contains("expected expression, found `}`"),
        "got: {missing_rhs}"
    );

    let unclosed_paren = compile_source_expect_err("unclosed_paren", "fn main: int { (1 + 2 }\n");
    assert!(
        unclosed_paren.contains("expected `)`, found `}`"),
        "got: {unclosed_paren}"
    );

    let empty_body = compile_source_expect_err("empty_body", "fn main: int { }\n");
    assert!(
        empty_body.contains("expected expression, found `}`"),
        "got: {empty_body}"
    );
}

#[test]
fn fails_on_semantic_errors() {
    let bad_type = compile_source_expect_err("bad_type", "fn main: nope { 1 }\n");
    assert!(bad_type.contains("unknown type `nope`"), "got: {bad_type}");

    let missing_main = compile_source_expect_err("missing_main", "fn helper: int { 1 }\n");
    assert!(
        missing_main.contains("missing `main` function"),
        "got: {missing_main}"
    );

    let duplicate_main =
        compile_source_expect_err("duplicate_main", "fn main: int { 1 }\nfn main: int { 2 }\n");
    assert!(
        duplicate_main.contains("duplicate function `main`"),
        "got: {duplicate_main}"
    );

    let overflow = compile_source_expect_err("int_overflow", "fn main: int { 2147483648 }\n");
    assert!(
        overflow.contains("out of range for `int`"),
        "got: {overflow}"
    );
}

#[test]
fn fails_on_missing_input_file() {
    let missing_path =
        std::env::temp_dir().join(format!("brief_nonexistent_{}.brf", std::process::id()));

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&missing_path)
        .output()
        .expect("failed to invoke brief compiler");

    assert!(!compile.status.success());
    let stderr = String::from_utf8_lossy(&compile.stderr);
    assert!(stderr.contains("failed to read"), "got: {stderr}");
}
