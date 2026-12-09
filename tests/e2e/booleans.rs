use crate::harness::compile_source_and_run;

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
