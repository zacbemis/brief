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
    assert_eq!(min.functions[0].body.kind, TypedExprKind::IntLit(i32::MIN));

    let max = compile("fn main(): int { 2147483647 }").unwrap();
    assert_eq!(max.functions[0].body.kind, TypedExprKind::IntLit(i32::MAX));

    let zero = compile("fn main(): int { 0000 }").unwrap();
    assert_eq!(zero.functions[0].body.kind, TypedExprKind::IntLit(0));

    let leading_zero = compile("fn main(): int { 0042 }").unwrap();
    assert_eq!(
        leading_zero.functions[0].body.kind,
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
