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
        empty_body.contains("function `main` expects return type `int`, got `[]`"),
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
            "eq_return_type_mismatch",
            "fn main(): int { 1 == 2 }",
            "function `main` expects return type `int`, got `bln`",
        ),
        (
            "trailing_top_level_op",
            "fn main(): int { 1 } + 2",
            "expected `fn` or `type`, found `+`",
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
            "expected `fn` or `type`, found `}`",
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
            "function `main` expects return type `int`, got `[]`",
        ),
        (
            "param_missing_lparen",
            "fn main): int { 1 }\n",
            "expected `(`, found `)`",
        ),
        (
            "param_missing_rparen",
            "fn main(: int { 1 }\n",
            "expected parameter name, found `:`",
        ),
        (
            "param_with_arg_missing_rparen",
            "fn add(x: int { x }\nfn main() { 1 }\n",
            "expected `)`, found `{`",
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
            "function `main` expects return type `int`, got `[]`",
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
            "function `main` expects return type `int`, got `[]`",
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
fn function_errors() {
    for (name, src, expected) in [
        (
            "param_missing_type",
            "fn add(x, y: int) { x + y }\nfn main() { add(1, 2) }\n",
            "expected `:`, found `,`",
        ),
        (
            "param_trailing_comma",
            "fn add(x: int,) { x }\nfn main() { add(1) }\n",
            "expected parameter name, found `)`",
        ),
        (
            "param_leading_comma",
            "fn add(, x: int) { x }\nfn main() { add(1) }\n",
            "expected parameter name, found `,`",
        ),
        (
            "param_missing_comma",
            "fn add(x: int y: int) { x + y }\nfn main() { add(1, 2) }\n",
            "expected `)`, found identifier `y`",
        ),
        (
            "call_trailing_comma",
            "fn add(x: int) { x }\nfn main() { add(1,) }\n",
            "expected expression, found `)`",
        ),
        (
            "call_leading_comma",
            "fn add(x: int) { x }\nfn main() { add(, 1) }\n",
            "expected expression, found `,`",
        ),
        (
            "call_missing_comma",
            "fn add(x: int, y: int) { x + y }\nfn main() { add(1 2) }\n",
            "expected `)`, found integer `2`",
        ),
        (
            "call_unclosed_paren",
            "fn add(x: int) { x }\nfn main() { add(1 }\n",
            "expected `)`, found `}`",
        ),
        (
            "fn_return_type_missing_colon",
            "fn main() int { 1 }\n",
            "expected `{`, found identifier `int`",
        ),
        (
            "fn_colon_without_return_type",
            "fn main(): { 1 }\n",
            "expected return type, found `{`",
        ),
        (
            "main_with_params",
            "fn main(x: int) { x }\n",
            "`main` function cannot take parameters",
        ),
        (
            "duplicate_param_name",
            "fn add(x: int, x: int) { x }\nfn main() { add(1, 2) }\n",
            "duplicate parameter `x`",
        ),
        (
            "unknown_param_type",
            "fn add(x: float) { 1 }\nfn main() { 0 }\n",
            "unknown type `float`",
        ),
        (
            "same_scope_param_shadowing",
            "fn f(x: int) { let x: int = 1\n x }\nfn main() { f(2) }\n",
            "duplicate variable `x` in the same scope",
        ),
        (
            "undefined_function_call",
            "fn main() { missing(1, 2) }\n",
            "undefined function `missing`",
        ),
        (
            "wrong_arity_too_few",
            "fn add(x: int, y: int) { x + y }\nfn main() { add(1) }\n",
            "function `add` expects 2 argument(s), got 1",
        ),
        (
            "wrong_arity_too_many",
            "fn id(x: int) { x }\nfn main() { id(1, 2) }\n",
            "function `id` expects 1 argument(s), got 2",
        ),
        (
            "call_local_variable",
            "fn main() { let x: int = 1\n x(2) }\n",
            "cannot call local variable `x` as a function",
        ),
        (
            "call_local_shadowing_fn",
            "fn foo(x: int) { x }\nfn main() { let foo: int = 1\n foo(2) }\n",
            "cannot call local variable `foo` as a function",
        ),
        (
            "unannotated_direct_recursion",
            "fn rec(x: int) { rec(x) }\nfn main() { 0 }\n",
            "cannot infer return type of recursive function `rec`",
        ),
        (
            "unannotated_mutual_recursion",
            "fn a(x: int) { b(x) }\nfn b(x: int) { a(x) }\nfn main() { 0 }\n",
            "cannot infer return type of recursive function",
        ),
        (
            "nested_call_inner_wrong_arity",
            "fn add(x: int, y: int) { x + y }\nfn multiply(x: int, y: int): int { x * y }\nfn main(): int { multiply(add(2), add(4, 5)) }\n",
            "function `add` expects 2 argument(s), got 1",
        ),
        (
            "nested_call_inner_undef_fn",
            "fn multiply(x: int, y: int): int { x * y }\nfn main(): int { multiply(missing(2, 3), 4) }\n",
            "undefined function `missing`",
        ),
        (
            "nested_call_inner_calls_local",
            "fn multiply(x: int, y: int): int { x * y }\nfn main(): int {\n    let x: int = 2\n    multiply(x(1), 3)\n}\n",
            "cannot call local variable `x` as a function",
        ),
        (
            "nested_call_unclosed_inner_paren",
            "fn add(x: int, y: int) { x + y }\nfn multiply(x: int, y: int): int { x * y }\nfn main(): int { multiply(add(2, 3, add(4, 5)) }\n",
            "expected `)`, found `}`",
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
fn combination_edge_case_errors() {
    for (name, src, expected) in [
        ("empty_source", "", "missing `main` function"),
        (
            "whitespace_only_source",
            "   \n\t\r\n  ",
            "missing `main` function",
        ),
        (
            "utf8_multibyte_char",
            "fn main() { 1 + é }\n",
            "unexpected character `é`",
        ),
        (
            "utf8_emoji_char",
            "fn main() { 🚀 }\n",
            "unexpected character `🚀`",
        ),
        (
            "utf8_nbsp_char",
            "fn main() { 1\u{00A0}+ 2 }\n",
            "unexpected character `\u{00A0}`",
        ),
        (
            "utf8_bom_prefix",
            "\u{FEFF}fn main() { 1 }\n",
            "unexpected character `\u{FEFF}`",
        ),
        (
            "grouped_i32_min_overflow",
            "fn main() { -(2147483648) }\n",
            "out of range for `int`",
        ),
        (
            "neg_pos_i32_min_overflow",
            "fn main() { -+2147483648 }\n",
            "out of range for `int`",
        ),
        (
            "same_line_adjacent_blocks",
            "fn main() { { 1 } { 2 } }\n",
            "expected `}`, found `{`",
        ),
        (
            "same_line_let_block_and_tail",
            "fn main() { let x: int = { 1 } x }\n",
            "expected newline or `}`, found identifier `x`",
        ),
        (
            "same_line_two_assignments",
            "fn main() {\n    let x: int = 1\n    x = 2 x = 3\n    x\n}\n",
            "expected newline or `}`, found identifier `x`",
        ),
        (
            "same_line_two_calls",
            "fn id(x: int) { x }\nfn main() { id(1) id(2) }\n",
            "expected `}`, found identifier `id`",
        ),
        (
            "assign_to_grouped_ident",
            "fn main() {\n    let x: int = 1\n    (x) = 2\n    x\n}\n",
            "expected `}`, found `=`",
        ),
        (
            "assign_to_literal",
            "fn main() {\n    1 = 2\n    1\n}\n",
            "expected `}`, found `=`",
        ),
        (
            "assign_to_call_result",
            "fn id(x: int) { x }\nfn main() {\n    id(1) = 2\n    1\n}\n",
            "invalid assignment target",
        ),
        (
            "assign_to_block_expr",
            "fn main() {\n    let x: int = 1\n    { x } = 2\n    x\n}\n",
            "expected `}`, found `=`",
        ),
        (
            "chained_assignment_expr",
            "fn main() {\n    let x: int = 1\n    let y: int = 2\n    x = y = 3\n    x\n}\n",
            "expected newline or `}`, found `=`",
        ),
        (
            "assignment_inside_let_expr",
            "fn main() {\n    let y: int = 1\n    let x: int = (y = 2)\n    x\n}\n",
            "expected `)`, found `=`",
        ),
        (
            "call_grouped_fn_name",
            "fn f(x: int) { x }\nfn main() { (f)(1) }\n",
            "expected `}`, found `(`",
        ),
        (
            "call_block_expr",
            "fn main() { { 1 }(2) }\n",
            "expected `}`, found `(`",
        ),
        (
            "let_from_unit_block",
            "fn main() {\n    let x: int = 1\n    let y: int = { x += 1 }\n    y\n}\n",
            "expected `int`, found `[]`",
        ),
        (
            "fn_body_only_let",
            "fn main() {\n    let x: int = 1\n}\n",
            "`main` function must return `int`, got `[]`",
        ),
        (
            "fn_body_only_assign",
            "fn main() {\n    let x: int = 1\n    x = 2\n}\n",
            "`main` function must return `int`, got `[]`",
        ),
        (
            "param_shadows_self_fn_then_calls",
            "fn f(f: int): int { f(1) }\nfn main() { f(1) }\n",
            "cannot call local variable `f` as a function",
        ),
        (
            "local_main_shadows_main_then_calls",
            "fn main(): int {\n    let main: int = 1\n    main()\n}\n",
            "cannot call local variable `main` as a function",
        ),
        (
            "dead_helper_undef_var",
            "fn unused(x: int) { x + nope }\nfn main() { 0 }\n",
            "undefined variable `nope`",
        ),
        (
            "dead_helper_wrong_arity",
            "fn id(x: int) { x }\nfn unused() { id(1, 2) }\nfn main() { 0 }\n",
            "function `id` expects 1 argument(s), got 2",
        ),
        (
            "dead_helper_int_overflow",
            "fn unused() { 2147483648 }\nfn main() { 0 }\n",
            "out of range for `int`",
        ),
        (
            "three_cycle_unannotated_recursion",
            "fn a(x: int) { b(x) }\nfn b(x: int) { c(x) }\nfn c(x: int) { a(x) }\nfn main() { 0 }\n",
            "cannot infer return type of recursive function",
        ),
        (
            "unannotated_mutual_recursion_with_main",
            "fn helper() { main() }\nfn main() { helper() }\n",
            "cannot infer return type of recursive function",
        ),
        (
            "out_of_scope_var_in_call_arg",
            "fn id(x: int) { x }\nfn main() {\n    {\n        let inner: int = 5\n        inner\n    }\n    id(inner)\n}\n",
            "undefined variable `inner`",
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
fn bool_errors() {
    for (name, src, expected) in [
        (
            "bool_main_explicit",
            "fn main(): bln { true }\n",
            "`main` function must return `int`, got `bln`",
        ),
        (
            "bool_main_inferred",
            "fn main() { false }\n",
            "`main` function must return `int`, got `bln`",
        ),
        (
            "bool_return_mismatch",
            "fn is_valid(): bln { 1 }\nfn main(): int { 0 }\n",
            "function `is_valid` expects return type `bln`, got `int`",
        ),
        (
            "bool_init_mismatch",
            "fn main(): int {\n    let b: bln = 0\n    0\n}\n",
            "expected `bln`, found `int`",
        ),
        (
            "int_init_from_bool_fn",
            "fn is_valid(): bln { true }\nfn main(): int {\n    let x: int = is_valid()\n    x\n}\n",
            "expected `int`, found `bln`",
        ),
        (
            "bool_assign_int",
            "fn main(): int {\n    let b: bln = true\n    b = 42\n    0\n}\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_compound_assign",
            "fn main(): int {\n    let b: bln = true\n    b += false\n    0\n}\n",
            "expected numeric type, found `bln`",
        ),
        (
            "bool_in_arithmetic",
            "fn main(): int { true + 1 }\n",
            "expected numeric type, found `bln`",
        ),
        (
            "bool_unary_neg",
            "fn main(): int { -false\n 0 }\n",
            "expected signed numeric type, found `bln`",
        ),
        (
            "bool_arg_mismatch",
            "fn takes_bool(b: bln) { b }\nfn main(): int { takes_bool(1)\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_keyword_as_var_name",
            "fn main(): int { let true: bln = false\n 0 }\n",
            "expected variable name, found `true`",
        ),
        (
            "bool_local_called_as_fn",
            "fn main(): int { let flag: bln = true\n flag()\n 0 }\n",
            "cannot call local variable `flag` as a function",
        ),
        (
            "bool_not_on_int",
            "fn main(): int { !1\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_and_on_ints",
            "fn main(): int { 1 && 2\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_or_on_bool_and_int",
            "fn main(): int { false || 0\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_relational_on_bools",
            "fn main(): int { true < false\n 0 }\n",
            "cannot order values of type `bln`",
        ),
        (
            "bool_eq_int_and_bool",
            "fn main(): int { 1 == true\n 0 }\n",
            "expected `int`, found `bln`",
        ),
        (
            "bool_chained_relational",
            "fn main(): int { 1 < 2 < 3\n 0 }\n",
            "cannot order values of type `bln`",
        ),
        (
            "bool_single_ampersand",
            "fn main(): int { true & false\n 0 }\n",
            "unexpected character `&`",
        ),
        (
            "bool_single_pipe",
            "fn main(): int { true | false\n 0 }\n",
            "unexpected character `|`",
        ),
        (
            "bool_triple_equals",
            "fn main(): int { 1 === 1\n 0 }\n",
            "expected expression, found `=`",
        ),
        (
            "bool_split_eq_eq",
            "fn main(): int { 1 = = 1\n 0 }\n",
            "expected `}`, found `=`",
        ),
        (
            "bool_split_bang_eq",
            "fn main(): int { 1 ! = 1\n 0 }\n",
            "expected `}`, found `!`",
        ),
        (
            "bool_split_lt_eq",
            "fn main(): int { 1 < = 1\n 0 }\n",
            "expected expression, found `=`",
        ),
        (
            "bool_dangling_bang",
            "fn main(): int { !\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_missing_and_rhs",
            "fn main(): int { true && }\n",
            "expected expression, found `}`",
        ),
        (
            "bool_leading_or",
            "fn main(): int { || false }\n",
            "expected expression, found `||`",
        ),
        (
            "bool_not_neg_int",
            "fn main(): int { !-1\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_neg_not_bool",
            "fn main(): int { -!true\n 0 }\n",
            "expected signed numeric type, found `bln`",
        ),
        (
            "bool_not_tighter_than_eq_on_int",
            "fn main(): int { !1 == 0\n 0 }\n",
            "expected `bln`, found `int`",
        ),
        (
            "bool_add_comparison_to_int",
            "fn main(): int { (1 < 2) + 1 }\n",
            "expected numeric type, found `bln`",
        ),
        (
            "bool_relational_with_eq_rhs",
            "fn main(): int { 1 < (2 == 2)\n 0 }\n",
            "expected `int`, found `bln`",
        ),
        (
            "bool_compound_add_comparison",
            "fn main(): int {\n    let x: int = 1\n    x += 1 < 2\n    x\n}\n",
            "expected `int`, found `bln`",
        ),
        (
            "true_assign_target",
            "fn main(): int {\n    true = false\n    0\n}\n",
            "expected `}`, found `=`",
        ),
        (
            "false_called_as_fn",
            "fn main(): int {\n    false()\n    0\n}\n",
            "expected `}`, found `(`",
        ),
        (
            "true_as_type_name",
            "fn main(): int {\n    let x: true = 1\n    0\n}\n",
            "expected type, found `true`",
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
fn if_else_errors() {
    for (name, src, expected) in [
        (
            "if_missing_else",
            "fn main(): int {\n    if true {\n        1\n    }\n}\n",
            "`if` without `else` must evaluate to `[]`, found `int`",
        ),
        (
            "else_if_missing_final_else_non_unit",
            "fn main(): int {\n    if true {\n        1\n    } else if false {\n        2\n    }\n}\n",
            "`if` without `else` must evaluate to `[]`, found `int`",
        ),
        (
            "if_unit_then_int_else",
            "fn main(): int {\n    let x: int = 1\n    if true {\n        x += 1\n    } else {\n        2\n    }\n    x\n}\n",
            "expected `[]`, found `int`",
        ),
        (
            "if_int_then_unit_else",
            "fn main(): int {\n    let x: int = 1\n    if true {\n        2\n    } else {\n        x += 1\n    }\n    x\n}\n",
            "expected `int`, found `[]`",
        ),
        (
            "let_from_standalone_if",
            "fn main(): int {\n    let x: int = 1\n    let y: int = if true { x += 1 }\n    y\n}\n",
            "expected `int`, found `[]`",
        ),
        (
            "arith_on_standalone_if",
            "fn main(): int {\n    let x: int = 1\n    if true { x += 1 } + 1\n}\n",
            "expected numeric type, found `[]`",
        ),
        (
            "if_double_else",
            "fn main(): int {\n    let x: int = 1\n    if true { x += 1 } else { x += 2 } else { x += 3 }\n    x\n}\n",
            "expected `}`, found `else`",
        ),
        (
            "if_unit_eq_unit",
            "fn main(): int {\n    let x: int = 1\n    if (if true { x += 1 }) == (if false { x += 2 }) { 1 } else { 0 }\n}\n",
            "cannot compare values of type `[]`",
        ),
        (
            "unit_lit_unclosed_bracket",
            "fn main(): int { [\n}\n",
            "expected `]`, found `}`",
        ),
        (
            "unit_return_type_mismatch_main",
            "fn main(): [] { [] }\n",
            "`main` function must return `int`, got `[]`",
        ),
        (
            "if_non_bool_cond_int",
            "fn main(): int {\n    if 1 {\n        2\n    } else {\n        3\n    }\n}\n",
            "expected `bln`, found `int`",
        ),
        (
            "if_non_bool_cond_arith",
            "fn main(): int {\n    if 1 + 2 {\n        2\n    } else {\n        3\n    }\n}\n",
            "expected `bln`, found `int`",
        ),
        (
            "if_branch_type_mismatch",
            "fn main(): int {\n    if true {\n        20\n    } else {\n        false\n    }\n}\n",
            "expected `int`, found `bln`",
        ),
        (
            "else_if_branch_type_mismatch",
            "fn main(): int {\n    if true {\n        1\n    } else if false {\n        true\n    } else {\n        3\n    }\n}\n",
            "expected `bln`, found `int`",
        ),
        (
            "if_missing_cond",
            "fn main(): int {\n    if { 1 } else { 2 }\n}\n",
            "expected `{`, found `else`",
        ),
        (
            "if_missing_then_block",
            "fn main(): int {\n    if true 1 else { 2 }\n}\n",
            "expected `{`, found integer `1`",
        ),
        (
            "if_missing_else_block",
            "fn main(): int {\n    if true { 1 } else 2\n}\n",
            "expected `{`, found integer `2`",
        ),
        (
            "if_stray_else",
            "fn main(): int {\n    else { 1 }\n}\n",
            "expected expression, found `else`",
        ),
        (
            "if_keyword_as_var",
            "fn main(): int {\n    let if: int = 1\n    0\n}\n",
            "expected variable name, found `if`",
        ),
        (
            "else_keyword_as_param",
            "fn f(else: int): int { 1 }\nfn main(): int { 0 }\n",
            "expected parameter name, found `else`",
        ),
        (
            "if_then_var_leaks_to_else",
            "fn main(): int {\n    if true {\n        let secret: int = 1\n        secret\n    } else {\n        secret\n    }\n}\n",
            "undefined variable `secret`",
        ),
        (
            "if_then_var_leaks_outside",
            "fn main(): int {\n    if true {\n        let secret: int = 1\n        secret\n    } else {\n        2\n    }\n    secret\n}\n",
            "undefined variable `secret`",
        ),
        (
            "if_main_returns_bool",
            "fn main() {\n    if 10 > 5 { true } else { false }\n}\n",
            "`main` function must return `int`, got `bln`",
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
fn loop_and_ret_errors() {
    for (name, src, expected) in [
        (
            "break_outside_loop",
            "fn main(): int {\n    break\n    0\n}\n",
            "`break` outside of a loop",
        ),
        (
            "cont_outside_loop",
            "fn main(): int {\n    cont\n    0\n}\n",
            "`cont` outside of a loop",
        ),
        (
            "for_range_missing_type",
            "fn main(): int {\n    for i in 0..10 {}\n    0\n}\n",
            "expected `:`, found `in`",
        ),
        (
            "for_non_bool_cond",
            "fn main(): int {\n    for 10 { break }\n    0\n}\n",
            "expected `bln`, found `int`",
        ),
        (
            "for_range_non_int_var",
            "fn main(): int {\n    for b: bln in 0..10 {}\n    0\n}\n",
            "range loop variable must be an integer type, found `bln`",
        ),
        (
            "for_range_non_int_bound",
            "fn main(): int {\n    for i: int in 0..true {}\n    0\n}\n",
            "expected `int`, found `bln`",
        ),
        (
            "for_var_out_of_scope",
            "fn main(): int {\n    for i: int in 0..5 {}\n    i\n}\n",
            "undefined variable `i`",
        ),
        (
            "ret_type_mismatch",
            "fn main(): int {\n    ret false\n}\n",
            "expected `int`, found `bln`",
        ),
        (
            "bare_ret_in_int_main",
            "fn main(): int {\n    ret\n}\n",
            "expected `int`, found `[]`",
        ),
        (
            "non_exhaustive_ret",
            "fn f(x: int): int {\n    if x > 0 {\n        ret 1\n    }\n}\nfn main(): int { f(1) }\n",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "break_in_for_cond_outside_outer_loop",
            "fn main(): int {\n    for ({ break }) {}\n    0\n}\n",
            "`break` outside of a loop",
        ),
        (
            "cont_in_for_cond_outside_outer_loop",
            "fn main(): int {\n    for ({ cont }) {}\n    0\n}\n",
            "`cont` outside of a loop",
        ),
        (
            "break_in_range_bound_outside_outer_loop",
            "fn main(): int {\n    for i: int in 0..({ break }) {}\n    0\n}\n",
            "`break` outside of a loop",
        ),
        (
            "break_in_callee_does_not_escape_to_caller_loop",
            "fn helper(): [] { break }\nfn main(): int {\n    for i: int in 0..5 { helper() }\n    0\n}\n",
            "`break` outside of a loop",
        ),
        (
            "non_exhaustive_range_loop_ret",
            "fn f(): int {\n    for i: int in 0..10 {\n        ret i\n    }\n}\nfn main(): int { f() }\n",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "non_exhaustive_cond_loop_ret",
            "fn f(): int {\n    for true {\n        ret 1\n    }\n}\nfn main(): int { f() }\n",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "inferred_ret_missing_fallthrough",
            "fn f(x: int) {\n    if x > 0 {\n        ret 1\n    }\n}\nfn main(): int { 0 }\n",
            "expected `int`, found `[]`",
        ),
        (
            "dead_code_after_ret_still_typechecked",
            "fn main(): int {\n    ret 1\n    nope\n}\n",
            "undefined variable `nope`",
        ),
        (
            "dead_code_after_break_still_typechecked",
            "fn main(): int {\n    for {\n        break\n        1 + true\n    }\n    0\n}\n",
            "expected `int`, found `bln`",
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
fn recursion_errors() {
    for (name, src, expected) in [
        (
            "unannotated_direct_recursion",
            "fn fact(n: int) {\n    if n <= 1 { ret 1 }\n    n * fact(n - 1)\n}\nfn main(): int { fact(5) }\n",
            "cannot infer return type of recursive function `fact`",
        ),
        (
            "unannotated_mutual_recursion_2way",
            "fn a(n: int) { b(n) }\nfn b(n: int) { a(n) }\nfn main(): int { a(1) }\n",
            "cannot infer return type of recursive function `a`",
        ),
        (
            "unannotated_mutual_recursion_3way",
            "fn a(n: int) { b(n) }\nfn b(n: int) { c(n) }\nfn c(n: int) { a(n) }\nfn main(): int { a(1) }\n",
            "cannot infer return type of recursive function `a`",
        ),
        (
            "unannotated_recursive_main",
            "fn main() {\n    if false { main() } else { 1 }\n}\n",
            "cannot infer return type of recursive function `main`",
        ),
        (
            "recursive_ret_type_mismatch",
            "fn f(n: int): int {\n    if n <= 0 { ret true }\n    f(n - 1)\n}\nfn main(): int { f(3) }\n",
            "expected `int`, found `bln`",
        ),
        (
            "recursive_wrong_arity",
            "fn f(n: int): int {\n    if n <= 0 { ret 0 }\n    f(n - 1, 2)\n}\nfn main(): int { f(3) }\n",
            "function `f` expects 1 argument(s), got 2",
        ),
        (
            "recursive_wrong_arg_type",
            "fn f(n: int): int {\n    if n <= 0 { ret 0 }\n    f(true)\n}\nfn main(): int { f(3) }\n",
            "expected `int`, found `bln`",
        ),
        (
            "local_shadows_self_fn_then_recurses",
            "fn f(n: int): int {\n    let f: int = 1\n    f(n - 1)\n}\nfn main(): int { f(3) }\n",
            "cannot call local variable `f` as a function",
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
