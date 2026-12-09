use std::process::Command;

use crate::harness::compile_source_expect_err;

#[test]
fn lexer_errors() {
    let err = compile_source_expect_err("bad_char", "fn main(): int {\n    1 @ 2\n}\n");
    assert!(err.contains(":2:7: error:"), "got: {err}");
    assert!(err.contains("unexpected character `@`"), "got: {err}");
}

#[test]
fn syntax_errors() {
    let missing_parens = compile_source_expect_err("missing_parens", "fn main: int {\n    1\n}\n");
    assert!(
        missing_parens.contains("expected `(`"),
        "got: {missing_parens}"
    );

    let missing_rhs = compile_source_expect_err("missing_rhs", "fn main(): int {\n    1 +\n}\n");
    assert!(
        missing_rhs.contains("expected expression, found `}`"),
        "got: {missing_rhs}"
    );

    let unclosed_paren = compile_source_expect_err("unclosed_paren", "fn main(): int { (1 + 2 }\n");
    assert!(
        unclosed_paren.contains("expected `)`, found `}`"),
        "got: {unclosed_paren}"
    );

    let empty_body = compile_source_expect_err("empty_body", "fn main(): int { }\n");
    assert!(
        empty_body.contains("expected expression, found `}`"),
        "got: {empty_body}"
    );
}

#[test]
fn semantic_errors() {
    let bad_type = compile_source_expect_err("bad_type", "fn main(): nope { 1 }\n");
    assert!(bad_type.contains("unknown type `nope`"), "got: {bad_type}");

    let missing_main = compile_source_expect_err("missing_main", "fn helper(): int { 1 }\n");
    assert!(
        missing_main.contains("missing `main` function"),
        "got: {missing_main}"
    );

    let duplicate_main = compile_source_expect_err(
        "duplicate_main",
        "fn main(): int { 1 }\nfn main(): int { 2 }\n",
    );
    assert!(
        duplicate_main.contains("duplicate function `main`"),
        "got: {duplicate_main}"
    );

    let overflow = compile_source_expect_err("int_overflow", "fn main(): int { 2147483648 }\n");
    assert!(
        overflow.contains("out of range for `int`"),
        "got: {overflow}"
    );
}

#[test]
fn missing_input_file() {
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
