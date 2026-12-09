use brief::frontend::compile;
use brief::frontend::sema::TypedExprKind;

fn check_err(source: &str) -> String {
    compile(source)
        .unwrap_err()
        .format_with_source("test.brf", source)
}

#[test]
fn accepts_integer_boundaries() {
    let min = compile("fn main(): int { -2147483648 }").unwrap();
    assert_eq!(
        min.functions[0].body.tail.kind,
        TypedExprKind::IntLit(i32::MIN)
    );

    let max = compile("fn main(): int { 2147483647 }").unwrap();
    assert_eq!(
        max.functions[0].body.tail.kind,
        TypedExprKind::IntLit(i32::MAX)
    );

    let zero = compile("fn main(): int { 0000 }").unwrap();
    assert_eq!(zero.functions[0].body.tail.kind, TypedExprKind::IntLit(0));

    let leading_zero = compile("fn main(): int { 0042 }").unwrap();
    assert_eq!(
        leading_zero.functions[0].body.tail.kind,
        TypedExprKind::IntLit(42)
    );
}

#[test]
fn rejects_unknown_return_type() {
    let err = check_err("fn main(): foo { 1 }");
    assert!(err.contains("unknown type `foo`"), "got: {err}");
}

#[test]
fn rejects_missing_main() {
    let err = check_err("fn other(): int { 1 }");
    assert!(err.contains("missing `main` function"), "got: {err}");

    let empty_err = check_err("");
    assert!(
        empty_err.contains("missing `main` function"),
        "got: {empty_err}"
    );
}

#[test]
fn rejects_duplicate_function() {
    let err = check_err("fn main(): int { 1 }\nfn main(): int { 2 }");
    assert!(err.contains("duplicate function `main`"), "got: {err}");
}

#[test]
fn rejects_int_literal_out_of_range() {
    let huge = check_err("fn main(): int { 999999999999 }");
    assert!(huge.contains("out of range for `int`"), "got: {huge}");

    let pos_boundary = check_err("fn main(): int { 2147483648 }");
    assert!(
        pos_boundary.contains("out of range for `int`"),
        "got: {pos_boundary}"
    );

    let neg_boundary = check_err("fn main(): int { -2147483649 }");
    assert!(
        neg_boundary.contains("out of range for `int`"),
        "got: {neg_boundary}"
    );

    let paren_min = check_err("fn main(): int { -(2147483648) }");
    assert!(
        paren_min.contains("out of range for `int`"),
        "got: {paren_min}"
    );

    let two_pow_32 = check_err("fn main(): int { 4294967296 }");
    assert!(
        two_pow_32.contains("out of range for `int`"),
        "got: {two_pow_32}"
    );
}

#[test]
fn checks_variable_scoping_and_errors() {
    let typed = compile(
        "fn main(): int {\n    let x: int = 10\n    let y: int = {\n        let x: int = x + 5\n        x\n    }\n    x + y\n}\n",
    )
    .unwrap();
    // Outer `x`, `y`, and shadowed inner `x` each receive a distinct LocalId.
    assert_eq!(typed.functions[0].locals.len(), 3);

    let undef_read = check_err("fn main(): int { x }");
    assert!(
        undef_read.contains("undefined variable `x`"),
        "got: {undef_read}"
    );

    let undef_assign = check_err("fn main(): int {\n    x = 1\n    1\n}");
    assert!(
        undef_assign.contains("undefined variable `x`"),
        "got: {undef_assign}"
    );

    let self_init = check_err("fn main(): int {\n    let x: int = x + 1\n    x\n}");
    assert!(
        self_init.contains("undefined variable `x`"),
        "got: {self_init}"
    );

    let duplicate = check_err("fn main(): int {\n    let x: int = 1\n    let x: int = 2\n    x\n}");
    assert!(
        duplicate.contains("duplicate variable `x` in the same scope"),
        "got: {duplicate}"
    );

    let out_of_scope = check_err(
        "fn main(): int {\n    {\n        let inner: int = 1\n        inner\n    }\n    inner\n}",
    );
    assert!(
        out_of_scope.contains("undefined variable `inner`"),
        "got: {out_of_scope}"
    );

    let bad_var_type = check_err("fn main(): int {\n    let x: nope = 1\n    1\n}");
    assert!(
        bad_var_type.contains("unknown type `nope`"),
        "got: {bad_var_type}"
    );
}
