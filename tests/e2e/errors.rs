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

    let double_binop = compile_source_expect_err("double_binop", "fn main(): int { 1 * / 2 }\n");
    assert!(
        double_binop.contains("expected expression, found `/`"),
        "got: {double_binop}"
    );

    let empty_parens = compile_source_expect_err("empty_parens", "fn main(): int { () }\n");
    assert!(
        empty_parens.contains("expected expression, found `)`"),
        "got: {empty_parens}"
    );

    let extra_rparen = compile_source_expect_err("extra_rparen", "fn main(): int { (1 + 2)) }\n");
    assert!(
        extra_rparen.contains("expected `}`, found `)`"),
        "got: {extra_rparen}"
    );
}

#[test]
fn invalid_operations() {
    for (name, src, expected) in [
        (
            "add_mul",
            "fn main(): int { 1 + * 2 }",
            "expected expression, found `*`",
        ),
        (
            "div_rem",
            "fn main(): int { 1 / % 2 }",
            "expected expression, found `%`",
        ),
        (
            "double_star",
            "fn main(): int { 1 ** 2 }",
            "expected expression, found `*`",
        ),
        (
            "trailing_sub",
            "fn main(): int { 1 - }",
            "expected expression, found `}`",
        ),
        (
            "trailing_mul",
            "fn main(): int { 1 * }",
            "expected expression, found `}`",
        ),
        (
            "trailing_div",
            "fn main(): int { 1 / }",
            "expected expression, found `}`",
        ),
        (
            "trailing_rem",
            "fn main(): int { 1 % }",
            "expected expression, found `}`",
        ),
        (
            "bare_minus",
            "fn main(): int { - }",
            "expected expression, found `}`",
        ),
        (
            "bare_plus",
            "fn main(): int { + }",
            "expected expression, found `}`",
        ),
        (
            "leading_div",
            "fn main(): int { / 2 }",
            "expected expression, found `/`",
        ),
        (
            "leading_rem",
            "fn main(): int { % 2 }",
            "expected expression, found `%`",
        ),
        (
            "paren_trailing_op",
            "fn main(): int { (1 +) }",
            "expected expression, found `)`",
        ),
        (
            "paren_leading_mul",
            "fn main(): int { (* 2) }",
            "expected expression, found `*`",
        ),
        (
            "unsupported_xor",
            "fn main(): int { 1 ^ 2 }",
            "unexpected character `^`",
        ),
        (
            "unsupported_and",
            "fn main(): int { 1 & 2 }",
            "unexpected character `&`",
        ),
        (
            "unsupported_or",
            "fn main(): int { 1 | 2 }",
            "unexpected character `|`",
        ),
        (
            "unsupported_eq",
            "fn main(): int { 1 == 2 }",
            "expected `}`, found `=`",
        ),
        (
            "trailing_top_level_op",
            "fn main(): int { 1 } + 2",
            "expected `fn`, found `+`",
        ),
        (
            "paren_i32_overflow",
            "fn main(): int { -(2147483648) }",
            "out of range for `int`",
        ),
    ] {
        let err = compile_source_expect_err(name, src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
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
fn paired_delimiter_errors() {
    for (name, src, expected) in [
        (
            "unclosed_paren",
            "fn main(): int { (1 + 2 }\n",
            "expected `)`",
        ),
        (
            "nested_unclosed_paren",
            "fn main(): int { ((1 + 2) }\n",
            "expected `)`",
        ),
        (
            "stray_rparen",
            "fn main(): int { 1 + 2) }\n",
            "expected `}`, found `)`",
        ),
        (
            "unclosed_brace",
            "fn main(): int { 1 + 2\n",
            "expected `}`, found end of file",
        ),
        (
            "nested_unclosed_brace",
            "fn main(): int { { 1 + 2 }\n",
            "expected `}`, found end of file",
        ),
        (
            "extra_rbrace",
            "fn main(): int { 1 + 2 } }\n",
            "expected `fn`, found `}`",
        ),
        (
            "crossed_paren_brace",
            "fn main(): int { ({ 1 + 2 )} }\n",
            "expected `}`, found `)`",
        ),
        (
            "crossed_brace_paren",
            "fn main(): int { {( 1 + 2 }) }\n",
            "expected `)`, found `}`",
        ),
        (
            "empty_nested_block",
            "fn main(): int { {} }\n",
            "expected expression, found `}`",
        ),
        (
            "param_missing_lparen",
            "fn main): int { 1 }\n",
            "expected `(`, found `)`",
        ),
        (
            "param_missing_rparen",
            "fn main(: int { 1 }\n",
            "expected `)`, found `:`",
        ),
    ] {
        let err = compile_source_expect_err(name, src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn variable_errors() {
    for (name, src, expected) in [
        (
            "undef_var",
            "fn main(): int {\n    x\n}\n",
            "undefined variable `x`",
        ),
        (
            "undef_assign",
            "fn main(): int {\n    x = 10\n    1\n}\n",
            "undefined variable `x`",
        ),
        (
            "self_init",
            "fn main(): int {\n    let x: int = x + 1\n    x\n}\n",
            "undefined variable `x`",
        ),
        (
            "dup_var",
            "fn main(): int {\n    let x: int = 1\n    let x: int = 2\n    x\n}\n",
            "duplicate variable `x` in the same scope",
        ),
        (
            "out_of_scope",
            "fn main(): int {\n    {\n        let inner: int = 1\n        inner\n    }\n    inner\n}\n",
            "undefined variable `inner`",
        ),
        (
            "unknown_var_type",
            "fn main(): int {\n    let x: foo = 1\n    1\n}\n",
            "unknown type `foo`",
        ),
        (
            "missing_var_colon",
            "fn main(): int {\n    let x = 1\n    x\n}\n",
            "expected `:`",
        ),
        (
            "missing_tail_expr",
            "fn main(): int {\n    let x: int = 1\n}\n",
            "expected expression, found `}`",
        ),
        (
            "undef_var_in_arith",
            "fn main(): int {\n    let x: int = 10\n    x + y * 2\n}\n",
            "undefined variable `y`",
        ),
        (
            "undef_var_in_init_arith",
            "fn main(): int {\n    let x: int = 10\n    let y: int = x + z\n    y\n}\n",
            "undefined variable `z`",
        ),
        (
            "var_init_overflow",
            "fn main(): int {\n    let x: int = 2147483648\n    x\n}\n",
            "out of range for `int`",
        ),
        (
            "assign_rhs_missing",
            "fn main(): int {\n    let x: int = 10\n    x = \n}\n",
            "expected expression, found `}`",
        ),
    ] {
        let err = compile_source_expect_err(name, src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn assignment_errors() {
    for (name, src, expected) in [
        (
            "split_plus_eq",
            "fn main(): int {\n    let x: int = 1\n    x + = 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "split_minus_eq",
            "fn main(): int {\n    let x: int = 1\n    x - = 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "split_star_eq",
            "fn main(): int {\n    let x: int = 1\n    x * = 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "split_slash_eq",
            "fn main(): int {\n    let x: int = 1\n    x / = 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "split_percent_eq",
            "fn main(): int {\n    let x: int = 1\n    x % = 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "plus_eq_eq",
            "fn main(): int {\n    let x: int = 1\n    x +== 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "newline_before_eq",
            "fn main(): int {\n    let x: int = 1\n    x\n    = 2\n    x\n}\n",
            "expected expression, found `=`",
        ),
        (
            "newline_before_plus_eq",
            "fn main(): int {\n    let x: int = 1\n    x\n    += 2\n    x\n}\n",
            "expected expression, found `+=`",
        ),
        (
            "let_with_compound",
            "fn main(): int {\n    let x: int += 2\n    x\n}\n",
            "expected `=`, found `+=`",
        ),
        (
            "undef_compound_target",
            "fn main(): int {\n    x += 2\n    1\n}\n",
            "undefined variable `x`",
        ),
        (
            "undef_compound_rhs",
            "fn main(): int {\n    let x: int = 1\n    x += y\n    x\n}\n",
            "undefined variable `y`",
        ),
        (
            "literal_compound_target",
            "fn main(): int {\n    1 += 2\n    1\n}\n",
            "expected `}`, found `+=`",
        ),
        (
            "paren_assign_target",
            "fn main(): int {\n    let x: int = 1\n    (x) = 2\n    x\n}\n",
            "expected `}`, found `=`",
        ),
        (
            "paren_compound_target",
            "fn main(): int {\n    let x: int = 1\n    (x) += 2\n    x\n}\n",
            "expected `}`, found `+=`",
        ),
        (
            "chained_plain_assign",
            "fn main(): int {\n    let x: int = 1\n    let y: int = 2\n    x = y = 3\n    x\n}\n",
            "expected newline or `}`, found `=`",
        ),
        (
            "chained_compound_assign",
            "fn main(): int {\n    let x: int = 1\n    let y: int = 2\n    x += y += 3\n    x\n}\n",
            "expected newline or `}`, found `+=`",
        ),
        (
            "same_line_assigns",
            "fn main(): int {\n    let x: int = 1\n    x = 2 x += 3\n    x\n}\n",
            "expected newline or `}`, found identifier `x`",
        ),
        (
            "missing_tail_after_compound",
            "fn main(): int {\n    let x: int = 1\n    x += 2\n}\n",
            "expected expression, found `}`",
        ),
        (
            "compound_rhs_missing",
            "fn main(): int {\n    let x: int = 1\n    x +=\n}\n",
            "expected expression, found `}`",
        ),
        (
            "leading_compound_op",
            "fn main(): int { += 5 }\n",
            "expected expression, found `+=`",
        ),
    ] {
        let err = compile_source_expect_err(name, src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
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
