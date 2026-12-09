use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn base_brf_bool_example() {
    assert_eq!(
        compile_source_and_run(
            "base_is_valid_bool",
            "\
fn is_valid(): bool {
    true
}

fn main(): int {
    let valid: bool = is_valid()
    0
}
"
        ),
        0
    );
}

#[test]
fn bool_inferred_return_forward_and_reassignment() {
    assert_eq!(
        compile_source_and_run(
            "bool_forward_inferred_and_reassign",
            "\
fn main() {
    let a: bool = make_true()
    let b: bool = id_bool(make_false())
    a = b
    b = true
    a = {
        let tmp: bool = false
        tmp = a
        tmp
    }
    id_bool(a)
    19
}

fn make_true() {
    true
}

fn make_false() {
    false
}

fn id_bool(x: bool) {
    x
}
"
        ),
        19
    );
}

#[test]
fn bool_mixed_with_int_params_and_abi_stack_args() {
    // Mixes int (w) and bool (ub) params across 10 arguments (6 registers + 4 stack slots)
    // and mutates bool params inside callee.
    assert_eq!(
        compile_source_and_run(
            "bool_int_mixed_10_args_abi",
            "\
fn keep_int(
    a: int, b: bool, c: int, d: bool, e: int,
    f: bool, g: int, h: bool, i: int, j: bool
): int {
    b = false
    d = true
    f = b
    h = d
    j = false
    a + c + e + g + i
}

fn flip_param(x: bool): bool {
    x = false
    x
}

fn main(): int {
    let flag: bool = true
    let ignored: bool = flip_param(flag)
    keep_int(1, flag, 2, ignored, 3, true, 4, false, 5, flag)
}
"
        ),
        15 // 1 + 2 + 3 + 4 + 5
    );
}

#[test]
fn bool_cross_type_shadowing_and_scoping() {
    // Outer `int` shadowed by inner `bool`, and outer `bool` shadowed by inner `int`.
    assert_eq!(
        compile_source_and_run(
            "bool_int_cross_type_shadowing",
            "\
fn consume_bool(b: bool) {
    b
}

fn main(): int {
    let x: int = 10
    let y: bool = true

    consume_bool({
        let x: bool = y
        x = false
        x
    })

    let inner_int: int = {
        let y: int = x + 7
        y *= 2
        y
    }

    consume_bool(y)
    x + inner_int
}
"
        ),
        44 // x=10, inner_int = (10 + 7) * 2 = 34 => 44
    );
}

#[test]
fn bool_nested_calls_and_spacing_edge_cases() {
    assert_eq!(
        compile_source_and_run(
            "bool_nested_calls_and_compact",
            "fn ok():bool{true} fn pass(b:bool):bool{b} fn wrap(a:int,b:bool,c:int){a+c} fn main():int{wrap(20,pass(pass(ok())),22)}\n"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "bool_as_identifier_name",
            "\
fn bool(bool: bool): bool {
    bool
}

fn main(): int {
    let b: bool = bool(true)
    b = bool(false)
    7
}
"
        ),
        7
    );
}

#[test]
fn base_brf_boolean_operator_examples() {
    // Tests all four new functions from docs/examples/base.brf across boundary inputs.
    assert_eq!(
        compile_source_and_run(
            "base_bool_ops_in_range_and_is_invalid",
            "\
fn in_range(x: int, min: int, max: int): bool {
    x >= min && x <= max
}

fn is_invalid(x: int): bool {
    x < 0 || x > 100
}

fn main(): int {
    let mask: int = 0
    in_range(5, 1, 10) && { mask += 1\n true }
    in_range(1, 1, 10) && { mask += 2\n true }
    in_range(10, 1, 10) && { mask += 4\n true }
    in_range(0, 1, 10) && { mask += 8\n true }
    in_range(11, 1, 10) && { mask += 16\n true }
    is_invalid(-1) && { mask += 32\n true }
    is_invalid(101) && { mask += 64\n true }
    is_invalid(0) && { mask += 128\n true }
    is_invalid(100) && { mask += 128\n true }
    mask
}
"
        ),
        1 + 2 + 4 + 32 + 64
    );

    assert_eq!(
        compile_source_and_run(
            "base_bool_ops_invert_and_compare",
            "\
fn invert(x: bool): bool {
    !x
}

fn compare(x: int, y: int): bool {
    x == y
}

fn main(): int {
    let mask: int = 0
    invert(false) && { mask += 1\n true }
    invert(true) && { mask += 2\n true }
    invert(invert(true)) && { mask += 4\n true }
    compare(7, 7) && { mask += 8\n true }
    compare(7, 8) && { mask += 16\n true }
    compare(-5, -5) && { mask += 32\n true }
    !compare(3, 4) && { mask += 64\n true }
    mask
}
"
        ),
        1 + 4 + 8 + 32 + 64
    );
}

#[test]
fn relational_equality_and_signed_boundaries() {
    // Verifies all 6 comparison operators on signed boundaries (i32::MIN < -1 < 0 < i32::MAX)
    // to confirm signed (not unsigned) comparison instructions in QBE.
    assert_eq!(
        compile_source_and_run(
            "bool_signed_i32_boundaries",
            "\
fn main(): int {
    let min: int = -2147483648
    let max: int = 2147483647
    let mask: int = 0
    min < max && { mask += 1\n true }
    min < -1 && { mask += 2\n true }
    -1 < 0 && { mask += 4\n true }
    max > min && { mask += 8\n true }
    min <= min && { mask += 16\n true }
    max >= max && { mask += 32\n true }
    min != max && { mask += 64\n true }
    max < min && { mask += 128\n true }
    min > 0 && { mask += 128\n true }
    mask
}
"
        ),
        1 + 2 + 4 + 8 + 16 + 32 + 64
    );

    // Boolean equality, inequality, and chained `!`.
    assert_eq!(
        compile_source_and_run(
            "bool_equality_and_chained_not",
            "\
fn main(): int {
    let mask: int = 0
    (true == true) && { mask += 1\n true }
    (false == false) && { mask += 2\n true }
    (true == false) && { mask += 4\n true }
    (true != false) && { mask += 8\n true }
    (false != false) && { mask += 16\n true }
    (!!true) && { mask += 32\n true }
    (!!!false) && { mask += 64\n true }
    (!!!!false) && { mask += 128\n true }
    mask
}
"
        ),
        1 + 2 + 8 + 32 + 64
    );
}

#[test]
fn c_precedence_and_associativity_runtime() {
    assert_eq!(
        compile_source_and_run(
            "bool_c_precedence_rules",
            "\
fn main(): int {
    let mask: int = 0
    (true || false && false) && { mask += 1\n true }
    (false && true || true) && { mask += 2\n true }
    (!false && false) && { mask += 4\n true }
    (!true == false) && { mask += 8\n true }
    (2 + 3 * 4 == 14 && 10 - 4 / 2 >= 8) && { mask += 16\n true }
    (1 < 2 == true) && { mask += 32\n true }
    (1 == 2 == false) && { mask += 64\n true }
    mask
}
"
        ),
        1 + 2 + 8 + 16 + 32 + 64
    );

    // Compact spacing and multiline continuation with leading && / || and newline `!`.
    assert_eq!(
        compile_source_and_run(
            "bool_compact_and_multiline_ops",
            "\
fn ok(x:int):bool{x>=0&&x<=10&&x!=-1}

fn main(): int {
    let x: int = 5
    let b: bool = ok(x)
        && x + 1 == 6
        || x > 100
    let not_b: bool = !b
    let mask: int = 0
    b && { mask += 1\n true }
    !not_b && { mask += 2\n true }
    mask
}
"
        ),
        3
    );
}

#[test]
fn short_circuit_evaluation_and_side_effects() {
    // Short-circuited RHS must NEVER execute (even if it divides by zero or mutates locals!).
    assert_eq!(
        compile_source_and_run(
            "bool_short_circuit_skips_div_zero_and_mutations",
            "\
fn main(): int {
    let x: int = 1
    let zero: int = 0
    let a: bool = false && {
        x += 1 / zero
        true
    }
    let b: bool = true || {
        x += 1 / zero
        false
    }
    let c: bool = false && {
        x += 100
        true
    }
    let d: bool = true || {
        x += 100
        false
    }
    let e: bool = true && {
        x += 10
        false
    }
    let f: bool = false || {
        x += 20
        true
    }
    let g: bool = (false && (1 / 0 == 0)) || (true && {
        x += 5
        true
    })
    let h: bool = (true || {
        x += 50
        false
    }) && (false || {
        x += 6
        true
    })
    !a && b && !c && d && !e && f && g && h && {
        x += 1
        true
    }
    x
}
"
        ),
        1 + 10 + 20 + 5 + 6 + 1
    );

    // Chained `&&` and `||` stop at the first deciding operand.
    assert_eq!(
        compile_source_and_run(
            "bool_chained_short_circuit_counts",
            "\
fn main(): int {
    let hits: int = 0
    ({ hits += 1\n true } && { hits += 2\n false } && { hits += 4\n true })
    ({ hits += 8\n false } || { hits += 16\n true } || { hits += 32\n true })
    hits
}
"
        ),
        1 + 2 + 8 + 16
    );
}

#[cfg(unix)]
#[test]
fn short_circuit_non_skipped_rhs_traps() {
    const SIGFPE: i32 = 8;

    assert_eq!(
        compile_source_expect_signal(
            "bool_and_evaluates_rhs_when_lhs_true",
            "\
fn main(): int {
    let x: int = 0
    true && {
        x += 1 / x
        true
    }
    x
}
"
        ),
        SIGFPE
    );

    assert_eq!(
        compile_source_expect_signal(
            "bool_or_evaluates_rhs_when_lhs_false",
            "\
fn main(): int {
    let x: int = 0
    false || {
        x += 1 / x
        false
    }
    x
}
"
        ),
        SIGFPE
    );
}

#[test]
fn full_operator_precedence_matrix_runtime() {
    // Every check uses values where inverted precedence would flip the boolean result.
    assert_eq!(
        compile_source_and_run(
            "bool_precedence_matrix_logical_eq_rel",
            "\
fn main(): int {
    let mask: int = 0
    (true || false && false) && { mask += 1\n true }
    ((true || false) && false) && { mask += 2\n true }
    (false && true == false) && { mask += 4\n true }
    ((false && true) == false) && { mask += 8\n true }
    (true || true == false) && { mask += 16\n true }
    ((true || true) == false) && { mask += 32\n true }
    (!true || true) && { mask += 64\n true }
    (!(true || true)) && { mask += 128\n true }
    mask
}
"
        ),
        1 + 8 + 16 + 64
    );

    assert_eq!(
        compile_source_and_run(
            "bool_precedence_matrix_rel_arith_unary",
            "\
fn main(): int {
    let mask: int = 0
    (1 < 2 == 3 > 4) && { mask += 1\n true }
    (1 > 2 != 3 < 4) && { mask += 2\n true }
    (1 + 2 * 3 == 7 && (1 + 2) * 3 == 9) && { mask += 4\n true }
    (20 - 12 / 3 == 16 && (20 - 12) / 4 == 2) && { mask += 8\n true }
    (17 % 5 + 2 * 3 == 8 && 17 % (5 + 2) * 3 == 9) && { mask += 16\n true }
    (-3 * 4 == -12 && -10 / 3 == -3 && -10 % 3 == -1 && +5 - -3 == 8) && { mask += 32\n true }
    (2 + 3 * 4 >= 20 - 12 / 2 && !false || 17 % 5 != -2) && { mask += 64\n true }
    (2 + 3 * 4 < 20 - 12 / 2 && !false || 17 % 5 == -2) && { mask += 128\n true }
    mask
}
"
        ),
        2 + 4 + 8 + 16 + 32 + 64
    );
}
