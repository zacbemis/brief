use crate::harness::compile_source_and_run;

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
