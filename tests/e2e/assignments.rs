use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn plain_reassignment_cases() {
    assert_eq!(
        compile_source_and_run(
            "reassign_basic",
            "\
fn main(): int {
    let x: int = 1
    x = 42
    x
}
"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "reassign_repeated",
            "\
fn main(): int {
    let x: int = 5
    x = 10
    x = x + 3
    x = x * 2
    x = x - 6
    x
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "reassign_self_and_negate",
            "\
fn main(): int {
    let x: int = 15
    x = x
    x = -x
    x = -x + 5
    x
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "reassign_multi_var_rotation",
            "\
fn main(): int {
    let a: int = 1
    let b: int = 2
    let c: int = 3
    let tmp: int = a
    a = b
    b = c
    c = tmp
    a * 100 + b * 10 + c
}
"
        ),
        231
    );
}

#[test]
fn compound_assignment_all_operators() {
    assert_eq!(
        compile_source_and_run(
            "compound_add",
            "fn main(): int {\n    let x: int = 10\n    x += 5\n    x\n}\n"
        ),
        15
    );
    assert_eq!(
        compile_source_and_run(
            "compound_sub",
            "fn main(): int {\n    let x: int = 10\n    x -= 4\n    x\n}\n"
        ),
        6
    );
    assert_eq!(
        compile_source_and_run(
            "compound_mul",
            "fn main(): int {\n    let x: int = 10\n    x *= 3\n    x\n}\n"
        ),
        30
    );
    assert_eq!(
        compile_source_and_run(
            "compound_div",
            "fn main(): int {\n    let x: int = 17\n    x /= 5\n    x\n}\n"
        ),
        3
    );
    assert_eq!(
        compile_source_and_run(
            "compound_rem",
            "fn main(): int {\n    let x: int = 17\n    x %= 5\n    x\n}\n"
        ),
        2
    );

    assert_eq!(
        compile_source_and_run(
            "compound_sequence",
            "\
fn main(): int {
    let x: int = 10
    x += 5
    x -= 3
    x *= 4
    x /= 6
    x %= 5
    x
}
"
        ),
        3
    );
}

#[test]
fn compound_rhs_precedence() {
    // x *= 2 + 3 must compute x * (2 + 3), not (x * 2) + 3.
    assert_eq!(
        compile_source_and_run(
            "compound_mul_rhs_prec",
            "fn main(): int {\n    let x: int = 4\n    x *= 2 + 3\n    x\n}\n"
        ),
        20
    );
    // x -= 10 - 3 must compute x - (10 - 3) = 13, not (x - 10) - 3 = 7.
    assert_eq!(
        compile_source_and_run(
            "compound_sub_rhs_prec",
            "fn main(): int {\n    let x: int = 20\n    x -= 10 - 3\n    x\n}\n"
        ),
        13
    );
    // x /= 10 / 2 must compute x / (10 / 2) = 8, not (x / 10) / 2 = 2.
    assert_eq!(
        compile_source_and_run(
            "compound_div_rhs_prec",
            "fn main(): int {\n    let x: int = 40\n    x /= 10 / 2\n    x\n}\n"
        ),
        8
    );
    // x %= 7 - 2 must compute x % 5 = 3, not (x % 7) - 2 = 2.
    assert_eq!(
        compile_source_and_run(
            "compound_rem_rhs_prec",
            "fn main(): int {\n    let x: int = 18\n    x %= 7 - 2\n    x\n}\n"
        ),
        3
    );
}

#[test]
fn compound_self_operations() {
    assert_eq!(
        compile_source_and_run(
            "compound_self_add",
            "fn main(): int {\n    let x: int = 7\n    x += x\n    x\n}\n"
        ),
        14
    );
    assert_eq!(
        compile_source_and_run(
            "compound_self_sub",
            "fn main(): int {\n    let x: int = 7\n    x -= x\n    x\n}\n"
        ),
        0
    );
    assert_eq!(
        compile_source_and_run(
            "compound_self_mul",
            "fn main(): int {\n    let x: int = 7\n    x *= x\n    x\n}\n"
        ),
        49
    );
    assert_eq!(
        compile_source_and_run(
            "compound_self_div",
            "fn main(): int {\n    let x: int = 7\n    x /= x\n    x\n}\n"
        ),
        1
    );
    assert_eq!(
        compile_source_and_run(
            "compound_self_rem",
            "fn main(): int {\n    let x: int = 7\n    x %= x\n    x\n}\n"
        ),
        0
    );
}

#[test]
fn assignment_spacing_and_compact_unary_edge_cases() {
    // Zero horizontal whitespace on declarations and every compound operator.
    assert_eq!(
        compile_source_and_run(
            "assign_no_spaces",
            "fn main():int{\nlet x:int=10\nx+=5\nx-=3\nx*=4\nx/=6\nx%=5\nx\n}\n"
        ),
        3
    );

    // Tabs, CRLF, and form feed around assignment operators.
    assert_eq!(
        compile_source_and_run(
            "assign_tabs_crlf",
            "\r\n\tfn\tmain():\tint\t{\r\n\tlet\tx:\tint\t=\t10\r\n\tx\t+=\t5\r\n\tx\t*=\t2\r\n\tx\x0C-=\x0C7\r\n\tx\r\n}\r\n"
        ),
        23
    );

    // Compact `=-`, `=+`, `+=-`, `-=-`, `*=-`, `/=-`, `%=-`, `=--`, `-=--`, `+=+-`.
    assert_eq!(
        compile_source_and_run(
            "assign_compact_unary_plain",
            "\
fn main(): int {
    let x: int = 1
    x=-5
    let a: int = x
    x=+12
    let b: int = x
    x=--7
    a + b + x
}
"
        ),
        14
    );

    assert_eq!(
        compile_source_and_run(
            "assign_compact_unary_compound",
            "\
fn main(): int {
    let x: int = 10
    x+=-3
    x-=-5
    x*=-2
    x/=-4
    x-=--2
    x+=+-1
    x+=+5
    x
}
"
        ),
        8
    );

    // Multiline RHS after `=` and `+=`, plus newline unary `-x` after compound assignment.
    assert_eq!(
        compile_source_and_run(
            "assign_multiline_rhs_and_unary_tail",
            "\
fn main(): int {
    let x: int = 10
    x =
        2 + 3
    x +=
        (4 + 6)
        * 2
    -x + 50
}
"
        ),
        25
    );
}

#[test]
fn assignment_scoping_shadowing_and_eval_order() {
    // Mutating outer variable from inner block using `+=` and `=`, while shadowed inner stays local.
    assert_eq!(
        compile_source_and_run(
            "assign_scope_and_shadow",
            "\
fn main(): int {
    let x: int = 10
    let y: int = 3
    let block_val: int = {
        x += 5
        let y: int = 100
        y -= 20
        y
    }
    x + y + block_val
}
"
        ),
        98
    );

    // Evaluation order: `x += { x = 100\n 5 }` loads old `x` (10) before RHS runs,
    // matching `x = x + { x = 100\n 5 }`.
    assert_eq!(
        compile_source_and_run(
            "compound_eval_order_rhs_mut",
            "\
fn main(): int {
    let x: int = 10
    x += {
        x = 100
        5
    }
    x
}
"
        ),
        15
    );
}

#[test]
fn assignment_signed_wrapping_and_traps() {
    assert_eq!(
        compile_source_and_run(
            "compound_signed_div_rem",
            "\
fn main(): int {
    let a: int = -17
    a /= 5
    let b: int = -17
    b %= 5
    (a + 10) * 10 + (b + 10)
}
"
        ),
        78
    );

    assert_eq!(
        compile_source_and_run(
            "compound_wrapping",
            "\
fn main(): int {
    let max: int = 2147483647
    max += 1
    let min: int = -2147483648
    let d1: int = max - min
    min -= 1
    let d2: int = min - 2147483647
    d1 + d2
}
"
        ),
        0
    );

    #[cfg(unix)]
    {
        const SIGFPE: i32 = 8;

        assert_eq!(
            compile_source_expect_signal(
                "compound_div_zero",
                "fn main(): int {\n    let x: int = 10\n    x /= 0\n    x\n}\n"
            ),
            SIGFPE
        );
        assert_eq!(
            compile_source_expect_signal(
                "compound_rem_zero",
                "fn main(): int {\n    let x: int = 10\n    x %= 0\n    x\n}\n"
            ),
            SIGFPE
        );
        assert_eq!(
            compile_source_expect_signal(
                "compound_min_div_neg_one",
                "fn main(): int {\n    let x: int = -2147483648\n    x /= -1\n    x\n}\n"
            ),
            SIGFPE
        );
        assert_eq!(
            compile_source_expect_signal(
                "compound_min_rem_neg_one",
                "fn main(): int {\n    let x: int = -2147483648\n    x %= -1\n    x\n}\n"
            ),
            SIGFPE
        );
    }
}
