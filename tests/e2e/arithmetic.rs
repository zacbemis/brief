use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn base_literal() {
    assert_eq!(
        compile_source_and_run("base_literal", "fn main(): int {\n    1\n}\n"),
        1
    );
}

#[test]
fn base_add() {
    assert_eq!(
        compile_source_and_run("base_add", "fn main(): int {\n    1 + 1\n}\n"),
        2
    );
}

#[test]
fn base_sub() {
    assert_eq!(
        compile_source_and_run("base_sub", "fn main(): int {\n    1 - 1\n}\n"),
        0
    );
}

#[test]
fn base_mul() {
    assert_eq!(
        compile_source_and_run("base_mul", "fn main(): int {\n    1 * 1\n}\n"),
        1
    );
}

#[test]
fn base_div() {
    assert_eq!(
        compile_source_and_run("base_div", "fn main(): int {\n    1 / 1\n}\n"),
        1
    );
}

#[test]
fn base_combined_arithmetic() {
    assert_eq!(
        compile_source_and_run(
            "base_combined",
            "fn main(): int {\n    (10 + 2) * 3 - 4 / 2\n}\n"
        ),
        34
    );
}

#[test]
fn precedence_and_grouping() {
    assert_eq!(
        compile_source_and_run("prec", "fn main(): int { 1 + 2 * 3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("group", "fn main(): int { (1 + 2) * 3 }"),
        9
    );
}

#[test]
fn associativity() {
    assert_eq!(
        compile_source_and_run("sub_assoc", "fn main(): int { 20 - 7 - 3 }"),
        10
    );
    assert_eq!(
        compile_source_and_run("div_assoc", "fn main(): int { 24 / 6 / 2 }"),
        2
    );
}

#[test]
fn remainder_unary_and_block() {
    assert_eq!(
        compile_source_and_run("rem", "fn main(): int { 17 % 5 }"),
        2
    );
    assert_eq!(
        compile_source_and_run("unary", "fn main(): int { 10 + -3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("neg_group", "fn main(): int { -(3 - 8) }"),
        5
    );
    assert_eq!(
        compile_source_and_run("block_expr", "fn main(): int { { 2 + 3 } * 4 }"),
        20
    );
}

#[test]
fn deeply_nested_precedence() {
    assert_eq!(
        compile_source_and_run(
            "deep_nest_1",
            "fn main(): int { ((2 + 3) * (4 + (5 - 1))) / (1 + 1) + 7 % 4 }"
        ),
        23
    );
    assert_eq!(
        compile_source_and_run(
            "deep_nest_2",
            "fn main(): int { (((1 + 2) * (3 + 4)) - ((5 + 6) * 2)) * 3 + 50 }"
        ),
        47
    );
}

#[test]
fn long_left_associative_chains() {
    assert_eq!(
        compile_source_and_run(
            "add_sub_chain",
            "fn main(): int { 100 - 20 + 5 - 10 + 3 - 8 }"
        ),
        70
    );
    assert_eq!(
        compile_source_and_run(
            "mul_div_rem_chain",
            "fn main(): int { 120 / 5 * 3 / 4 % 10 * 7 }"
        ),
        56
    );
    assert_eq!(
        compile_source_and_run("rem_chain_zero", "fn main(): int { 100 % 37 % 11 % 4 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("rem_chain_one", "fn main(): int { 100 % 37 % 11 % 3 }"),
        1
    );
}

#[test]
fn chained_unary_and_compact_operators() {
    assert_eq!(
        compile_source_and_run("double_neg", "fn main(): int { --42 }"),
        42
    );
    assert_eq!(
        compile_source_and_run("triple_neg", "fn main(): int { ---5 + 10 }"),
        5
    );
    assert_eq!(
        compile_source_and_run("mixed_unary", "fn main(): int { +-+-(12) }"),
        12
    );
    assert_eq!(
        compile_source_and_run("unary_mul", "fn main(): int { -3 * -4 + -2 * 5 }"),
        2
    );
    assert_eq!(
        compile_source_and_run(
            "unary_precedence",
            "fn main(): int { 100 + -7 * -6 - -8 / 2 }"
        ),
        146
    );
    assert_eq!(
        compile_source_and_run("compact_sub_neg", "fn main(): int { 10--5 }"),
        15
    );
    assert_eq!(
        compile_source_and_run("compact_add_neg", "fn main(): int { 10+-3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("compact_mul_neg", "fn main(): int { 10*-2+25 }"),
        5
    );
}

#[test]
fn signed_division_and_remainder() {
    assert_eq!(
        compile_source_and_run("neg_div_pos", "fn main(): int { (-17 / 5) + 10 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("pos_div_neg", "fn main(): int { (17 / -5) + 10 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("neg_div_neg", "fn main(): int { -10 / -3 }"),
        3
    );
    assert_eq!(
        compile_source_and_run("neg_rem_pos", "fn main(): int { (-17 % 5) + 10 }"),
        8
    );
    assert_eq!(
        compile_source_and_run("pos_rem_neg", "fn main(): int { (17 % -5) + 10 }"),
        12
    );
    assert_eq!(
        compile_source_and_run("neg_rem_neg", "fn main(): int { (-17 % -5) + 10 }"),
        8
    );
}

#[test]
fn large_i32_intermediates() {
    assert_eq!(
        compile_source_and_run(
            "large_mul_div",
            "fn main(): int { (1000000 * 1000 + 500000) / 10000000 }"
        ),
        100
    );
    assert_eq!(
        compile_source_and_run(
            "i32_max_math",
            "fn main(): int { (2147483647 - 2147483600) * 2 + 1 }"
        ),
        95
    );
    assert_eq!(
        compile_source_and_run(
            "i32_min_math",
            "fn main(): int { (-2147483648 + 2147483640) * -5 }"
        ),
        40
    );
    assert_eq!(
        compile_source_and_run("i32_max_rem", "fn main(): int { 2147483647 % 100 }"),
        47
    );
}

#[test]
fn nested_blocks_multiline_and_wide_tree() {
    assert_eq!(
        compile_source_and_run(
            "nested_blocks",
            "fn main(): int { { { 1 + 2 } * { 3 + 4 } } + { 5 * { 6 - 2 } } }"
        ),
        41
    );
    assert_eq!(
        compile_source_and_run(
            "multiline_expr",
            "fn main(): int {\n    (\n        100\n        + 20 * 3\n        - 40 / 2\n    ) % 100\n}\n"
        ),
        40
    );
    assert_eq!(
        compile_source_and_run(
            "wide_tree",
            "fn main(): int { (1 + 2) * (3 + 4) + (5 + 6) * (7 + 8) - (9 + 10) * (11 - 2) + (12 + 13) / 5 }"
        ),
        20
    );
}

#[test]
fn zero_and_algebraic_identities() {
    assert_eq!(
        compile_source_and_run("zero_add_lhs", "fn main(): int { 0 + 7 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("zero_add_rhs", "fn main(): int { 7 + 0 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("self_sub", "fn main(): int { 7 - 7 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("zero_mul_rhs", "fn main(): int { 7 * 0 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("zero_mul_lhs", "fn main(): int { 0 * 7 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("zero_div", "fn main(): int { 0 / 7 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("zero_rem", "fn main(): int { 0 % 7 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("neg_zero", "fn main(): int { -0 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("pos_zero", "fn main(): int { +0 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("smaller_div", "fn main(): int { 3 / 5 }"),
        0
    );
    assert_eq!(
        compile_source_and_run("smaller_rem", "fn main(): int { 3 % 5 }"),
        3
    );
    assert_eq!(
        compile_source_and_run("exact_rem", "fn main(): int { 10 % 5 }"),
        0
    );
    // Division/remainder identity: (a / b) * b + (a % b) == a
    assert_eq!(
        compile_source_and_run(
            "div_rem_identity_neg_pos",
            "fn main(): int { (-17 / 5) * 5 + (-17 % 5) - -17 }"
        ),
        0
    );
    assert_eq!(
        compile_source_and_run(
            "div_rem_identity_pos_neg",
            "fn main(): int { (17 / -5) * -5 + (17 % -5) - 17 }"
        ),
        0
    );
    assert_eq!(
        compile_source_and_run(
            "div_rem_identity_neg_neg",
            "fn main(): int { (-17 / -5) * -5 + (-17 % -5) - -17 }"
        ),
        0
    );
}

#[test]
fn negative_numbers() {
    // Process exit codes are masked to the low 8 bits on Unix (val & 0xff).
    assert_eq!(
        compile_source_and_run("ret_neg_one", "fn main(): int { -1 }"),
        255
    );
    assert_eq!(
        compile_source_and_run("ret_neg_42", "fn main(): int { -42 }"),
        214
    );
    assert_eq!(
        compile_source_and_run("ret_neg_128", "fn main(): int { -128 }"),
        128
    );
    assert_eq!(
        compile_source_and_run("neg_sum", "fn main(): int { -5 + -3 + 20 }"),
        12
    );
    assert_eq!(
        compile_source_and_run("neg_product", "fn main(): int { -6 * -7 }"),
        42
    );
    assert_eq!(
        compile_source_and_run("neg_diff", "fn main(): int { -100 - -125 }"),
        25
    );
    assert_eq!(
        compile_source_and_run("neg_paren_expr", "fn main(): int { -(10 - 3) + 10 }"),
        3
    );
}

#[test]
fn varied_whitespace() {
    assert_eq!(
        compile_source_and_run("no_whitespace", "fn main():int{1+2*3-4/2}"),
        5
    );
    assert_eq!(
        compile_source_and_run(
            "tabs_and_crlf",
            "\r\n\tfn\tmain()\t:\tint\t{\r\n\t(\t10\t+\t2\t)\t*\t3\t-\t4\t/\t2\r\n}\r\n"
        ),
        34
    );
    assert_eq!(
        compile_source_and_run("form_feed", "fn\x0Cmain():\x0Cint\x0C{\x0C1\x0C+\x0C2\x0C}"),
        3
    );
    assert_eq!(
        compile_source_and_run(
            "spaced_unary",
            "fn main(): int { - 5 + + 12 + - ( 3 - 8 ) }"
        ),
        12
    );
}

#[test]
fn integer_edge_cases_and_wrapping() {
    assert_eq!(
        compile_source_and_run("leading_zeros", "fn main(): int { 0007 + 0000 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("zero_minus_zero", "fn main(): int { 0 - 0 }"),
        0
    );
    assert_eq!(
        compile_source_and_run(
            "i32_max_div_self",
            "fn main(): int { 2147483647 / 2147483647 }"
        ),
        1
    );
    assert_eq!(
        compile_source_and_run(
            "i32_min_div_max",
            "fn main(): int { (-2147483648 / 2147483647) + 10 }"
        ),
        9
    );
    assert_eq!(
        compile_source_and_run(
            "i32_min_from_sub",
            "fn main(): int { (-2147483647 - 1) - -2147483648 }"
        ),
        0
    );
    // Two's-complement 32-bit wrapping in QBE `w` arithmetic.
    assert_eq!(
        compile_source_and_run(
            "wrap_max_plus_one",
            "fn main(): int { (2147483647 + 1) - -2147483648 }"
        ),
        0
    );
    assert_eq!(
        compile_source_and_run(
            "wrap_min_minus_one",
            "fn main(): int { (-2147483648 - 1) - 2147483647 }"
        ),
        0
    );
    assert_eq!(
        compile_source_and_run(
            "wrap_neg_min",
            "fn main(): int { -(-2147483648) - -2147483648 }"
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn runtime_arithmetic_traps() {
    const SIGFPE: i32 = 8;

    assert_eq!(
        compile_source_expect_signal("div_by_zero", "fn main(): int { 1 / 0 }"),
        SIGFPE
    );
    assert_eq!(
        compile_source_expect_signal("rem_by_zero", "fn main(): int { 1 % 0 }"),
        SIGFPE
    );
    assert_eq!(
        compile_source_expect_signal("i32_min_div_neg_one", "fn main(): int { -2147483648 / -1 }"),
        SIGFPE
    );
    assert_eq!(
        compile_source_expect_signal("i32_min_rem_neg_one", "fn main(): int { -2147483648 % -1 }"),
        SIGFPE
    );
}
