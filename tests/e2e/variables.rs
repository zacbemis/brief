use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn base_variable_example() {
    assert_eq!(
        compile_source_and_run(
            "base_vars",
            "fn main(): int {\n    let x: int = 10\n    let y: int = 10\n    x + y\n}\n"
        ),
        20
    );
}

#[test]
fn variable_arithmetic_and_chaining() {
    assert_eq!(
        compile_source_and_run(
            "var_chain",
            "\
fn main(): int {
    let a: int = 6
    let b: int = a * 7
    let c: int = b - a * 2
    c / 3 + a
}
"
        ),
        16
    );
}

#[test]
fn variable_reassignment() {
    assert_eq!(
        compile_source_and_run(
            "var_reassign",
            "\
fn main(): int {
    let x: int = 10
    x = x + 5
    x = x * 2
    x - 3
}
"
        ),
        27
    );

    assert_eq!(
        compile_source_and_run(
            "var_swap",
            "\
fn main(): int {
    let a: int = 12
    let b: int = 30
    let tmp: int = a
    a = b
    b = tmp
    a - b
}
"
        ),
        18
    );
}

#[test]
fn lexical_scoping_and_shadowing() {
    assert_eq!(
        compile_source_and_run(
            "var_shadow",
            "\
fn main(): int {
    let x: int = 10
    let inner: int = {
        let x: int = x + 5
        x * 2
    }
    x + inner
}
"
        ),
        40
    );

    assert_eq!(
        compile_source_and_run(
            "mutate_outer_from_inner",
            "\
fn main(): int {
    let x: int = 4
    let extra: int = {
        x = x + 6
        x * 2
    }
    x + extra
}
"
        ),
        30
    );
}

#[test]
fn newline_unary_after_let_and_multiline_init() {
    assert_eq!(
        compile_source_and_run(
            "unary_after_let",
            "\
fn main(): int {
    let x: int = 10
    -x + 25
}
"
        ),
        15
    );

    assert_eq!(
        compile_source_and_run(
            "multiline_init",
            "\
fn main(): int {
    let x: int =
        (10 + 2) * 3
    let y: int =
        4 / 2
    x - y
}
"
        ),
        34
    );
}

#[test]
fn variable_basic_operations() {
    for (name, expr, expected) in [
        ("var_add", "x + y", 14),
        ("var_sub", "x - y", 6),
        ("var_mul", "x * y", 40),
        ("var_div", "x / y", 2),
        ("var_rem", "x % y", 2),
        ("var_self_add", "x + x", 20),
        ("var_self_sub", "x - x", 0),
        ("var_self_mul", "x * x", 100),
        ("var_self_div", "x / x", 1),
        ("var_self_rem", "x % x", 0),
    ] {
        let src =
            format!("fn main(): int {{\n    let x: int = 10\n    let y: int = 4\n    {expr}\n}}\n");
        assert_eq!(
            compile_source_and_run(name, &src),
            expected,
            "case `{name}`"
        );
    }
}

#[test]
fn variable_precedence_and_grouping() {
    assert_eq!(
        compile_source_and_run(
            "var_combined_base",
            "\
fn main(): int {
    let a: int = 10
    let b: int = 2
    let c: int = 3
    let d: int = 4
    (a + b) * c - d / b
}
"
        ),
        34
    );

    assert_eq!(
        compile_source_and_run(
            "var_prec_mul_over_add",
            "\
fn main(): int {
    let a: int = 2
    let b: int = 3
    let c: int = 4
    a + b * c
}
"
        ),
        14
    );

    assert_eq!(
        compile_source_and_run(
            "var_group_override",
            "\
fn main(): int {
    let a: int = 2
    let b: int = 3
    let c: int = 4
    (a + b) * c
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "var_left_assoc_sub",
            "\
fn main(): int {
    let a: int = 50
    let b: int = 12
    let c: int = 7
    a - b - c
}
"
        ),
        31
    );

    assert_eq!(
        compile_source_and_run(
            "var_left_assoc_div",
            "\
fn main(): int {
    let a: int = 120
    let b: int = 5
    let c: int = 4
    a / b / c
}
"
        ),
        6
    );

    assert_eq!(
        compile_source_and_run(
            "var_deep_nested",
            "\
fn main(): int {
    let a: int = 3
    let b: int = 4
    let c: int = 5
    let d: int = 2
    ((a + b) * (c + d) - a * c) / d + b % a
}
"
        ),
        18
    );
}

#[test]
fn variable_unary_and_negatives() {
    assert_eq!(
        compile_source_and_run(
            "var_neg_add",
            "\
fn main(): int {
    let x: int = -10
    let y: int = 25
    x + y
}
"
        ),
        15
    );

    assert_eq!(
        compile_source_and_run(
            "var_neg_mul",
            "\
fn main(): int {
    let x: int = -6
    let y: int = -7
    x * y
}
"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "var_unary_prec",
            "\
fn main(): int {
    let x: int = 10
    let y: int = 3
    -x + y * 5
}
"
        ),
        5
    );

    assert_eq!(
        compile_source_and_run(
            "var_neg_diff",
            "\
fn main(): int {
    let x: int = 5
    let y: int = 8
    -(x - y)
}
"
        ),
        3
    );

    assert_eq!(
        compile_source_and_run(
            "var_chained_unary",
            "\
fn main(): int {
    let x: int = 10
    let y: int = 4
    --x + +-y
}
"
        ),
        6
    );

    assert_eq!(
        compile_source_and_run(
            "var_signed_div_rem",
            "\
fn main(): int {
    let a: int = -17
    let b: int = 5
    let q: int = a / b
    let r: int = a % b
    (q + 10) * 10 + (r + 10)
}
"
        ),
        78
    );

    assert_eq!(
        compile_source_and_run(
            "var_div_rem_identity",
            "\
fn main(): int {
    let a: int = -17
    let b: int = -5
    (a / b) * b + (a % b) - a
}
"
        ),
        0
    );
}

#[test]
fn variable_zero_identities_and_many_locals() {
    assert_eq!(
        compile_source_and_run(
            "var_zero_identities",
            "\
fn main(): int {
    let z: int = 0
    let x: int = 9
    x + z + z * x + z / x + z % x - z
}
"
        ),
        9
    );

    assert_eq!(
        compile_source_and_run(
            "var_polynomial",
            "\
fn main(): int {
    let x: int = 3
    let a: int = 2
    let b: int = 5
    let c: int = 7
    a * x * x + b * x + c
}
"
        ),
        40
    );

    assert_eq!(
        compile_source_and_run(
            "var_ten_locals",
            "\
fn main(): int {
    let v0: int = 1
    let v1: int = v0 + 2
    let v2: int = v1 + 3
    let v3: int = v2 + 4
    let v4: int = v3 + 5
    let v5: int = v4 + 6
    let v6: int = v5 + 7
    let v7: int = v6 + 8
    let v8: int = v7 + 9
    let v9: int = v8 + 10
    v9 - v0 - v1 - v2 - v3 - v4 + v5 + v6 - v7 + v8
}
"
        ),
        78
    );
}

#[test]
fn variable_evaluation_order_with_mutation() {
    assert_eq!(
        compile_source_and_run(
            "var_eval_order_rhs_mut",
            "\
fn main(): int {
    let x: int = 10
    let res: int = x + {
        x = x + 5
        x
    }
    res + x
}
"
        ),
        40
    );

    assert_eq!(
        compile_source_and_run(
            "var_eval_order_lhs_mut",
            "\
fn main(): int {
    let x: int = 10
    let res: int = {
        x = x + 5
        x
    } + x
    res
}
"
        ),
        30
    );
}

#[test]
fn variable_integer_boundaries_and_wrapping() {
    assert_eq!(
        compile_source_and_run(
            "var_wrap_max_plus_one",
            "\
fn main(): int {
    let max: int = 2147483647
    let min: int = -2147483648
    (max + 1) - min
}
"
        ),
        0
    );

    assert_eq!(
        compile_source_and_run(
            "var_wrap_min_minus_one",
            "\
fn main(): int {
    let max: int = 2147483647
    let min: int = -2147483648
    (min - 1) - max
}
"
        ),
        0
    );

    assert_eq!(
        compile_source_and_run(
            "var_large_intermediates",
            "\
fn main(): int {
    let big: int = 1000000
    let scale: int = 1000
    (big * scale + 500000) / (scale * 10000)
}
"
        ),
        100
    );
}

#[cfg(unix)]
#[test]
fn variable_runtime_arithmetic_traps() {
    const SIGFPE: i32 = 8;

    assert_eq!(
        compile_source_expect_signal(
            "var_div_by_zero",
            "\
fn main(): int {
    let x: int = 10
    let zero: int = 5 - 5
    x / zero
}
"
        ),
        SIGFPE
    );

    assert_eq!(
        compile_source_expect_signal(
            "var_rem_by_zero",
            "\
fn main(): int {
    let x: int = 10
    let zero: int = 5 - 5
    x % zero
}
"
        ),
        SIGFPE
    );

    assert_eq!(
        compile_source_expect_signal(
            "var_i32_min_div_neg_one",
            "\
fn main(): int {
    let min: int = -2147483648
    let neg_one: int = -1
    min / neg_one
}
"
        ),
        SIGFPE
    );
}
