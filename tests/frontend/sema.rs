use brief::common::TypeId;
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
        min.functions[0].body.tail.as_deref().unwrap().kind,
        TypedExprKind::IntLit(i32::MIN)
    );

    let max = compile("fn main(): int { 2147483647 }").unwrap();
    assert_eq!(
        max.functions[0].body.tail.as_deref().unwrap().kind,
        TypedExprKind::IntLit(i32::MAX)
    );

    let zero = compile("fn main(): int { 0000 }").unwrap();
    assert_eq!(
        zero.functions[0].body.tail.as_deref().unwrap().kind,
        TypedExprKind::IntLit(0)
    );

    let leading_zero = compile("fn main(): int { 0042 }").unwrap();
    assert_eq!(
        leading_zero.functions[0].body.tail.as_deref().unwrap().kind,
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

#[test]
fn checks_functions_calls_and_return_inference() {
    // Forward call with inferred return type succeeds.
    let typed =
        compile("fn main() {\n    add(10, 20)\n}\nfn add(x: int, y: int) {\n    x + y\n}\n")
            .unwrap();
    assert_eq!(typed.functions.len(), 2);
    assert_eq!(typed.functions[1].params.len(), 2);

    // Explicit return type allows recursive calls to type-check.
    assert!(
        compile("fn loop_fn(x: int): int {\n    loop_fn(x)\n}\nfn main() {\n    1\n}\n").is_ok()
    );

    for (name, src, expected) in [
        (
            "dup_param",
            "fn add(x: int, x: int) { x }\nfn main() { 1 }",
            "duplicate parameter `x` in function `add`",
        ),
        (
            "unknown_param_type",
            "fn add(x: nope) { 1 }\nfn main() { 1 }",
            "unknown type `nope`",
        ),
        (
            "main_with_params",
            "fn main(x: int) { x }",
            "`main` function cannot take parameters",
        ),
        (
            "shadow_param_same_scope",
            "fn f(x: int) {\n    let x: int = 1\n    x\n}\nfn main() { f(2) }",
            "duplicate variable `x` in the same scope",
        ),
        (
            "undef_fn",
            "fn main() { missing(1) }",
            "undefined function `missing`",
        ),
        (
            "too_few_args",
            "fn add(x: int, y: int) { x + y }\nfn main() { add(1) }",
            "function `add` expects 2 argument(s), got 1",
        ),
        (
            "too_many_args",
            "fn add(x: int, y: int) { x + y }\nfn main() { add(1, 2, 3) }",
            "function `add` expects 2 argument(s), got 3",
        ),
        (
            "call_local_var",
            "fn add(x: int) { x }\nfn main() {\n    let add: int = 5\n    add(1)\n}",
            "cannot call local variable `add` as a function",
        ),
        (
            "unannotated_recursion",
            "fn f(x: int) { f(x) }\nfn main() { 1 }",
            "cannot infer return type of recursive function `f`",
        ),
        (
            "unannotated_mutual_recursion",
            "fn a(x: int) { b(x) }\nfn b(x: int) { a(x) }\nfn main() { 1 }",
            "cannot infer return type of recursive function `a`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn checks_inference_graphs_and_dead_function_errors() {
    // Diamond DAG and 3-cycle with one explicit return type both check cleanly.
    let typed = compile(
        "\
fn main() { a(1) + b(2) }
fn a(x: int) { leaf(x) + 1 }
fn b(x: int) { leaf(x) + 2 }
fn leaf(x: int) { x }
fn c1(x: int) { c2(x) }
fn c2(x: int): int { c3(x) }
fn c3(x: int) { c1(x) }
",
    )
    .unwrap();
    assert_eq!(typed.functions.len(), 7);
    assert!(typed.functions.iter().all(|f| f.return_type == TypeId::INT));

    // Uncalled functions with errors and unannotated 3-cycles still fail semantic analysis.
    for (name, src, expected) in [
        (
            "three_cycle_unannotated",
            "fn a(x: int) { b(x) }\nfn b(x: int) { c(x) }\nfn c(x: int) { a(x) }\nfn main() { 0 }",
            "cannot infer return type of recursive function",
        ),
        (
            "dead_fn_undef_var",
            "fn dead() { nope }\nfn main() { 0 }",
            "undefined variable `nope`",
        ),
        (
            "param_shadows_self_fn_call",
            "fn f(f: int): int { f(1) }\nfn main() { 0 }",
            "cannot call local variable `f` as a function",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn checks_bool_types_inference_and_mismatches() {
    let typed = compile(
        "\
fn is_valid(): bool {
    true
}

fn inferred_flag() {
    false
}

fn main(): int {
    let valid: bool = is_valid()
    let other: bool = inferred_flag()
    valid = other
    0
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[1].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[2].return_type, TypeId::INT);
    assert_eq!(
        typed.functions[0].body.tail.as_deref().unwrap().kind,
        TypedExprKind::BoolLit(true)
    );
    assert_eq!(
        typed.functions[1].body.tail.as_deref().unwrap().kind,
        TypedExprKind::BoolLit(false)
    );

    for (name, src, expected) in [
        (
            "main_explicit_bool",
            "fn main(): bool { true }",
            "`main` function must return `int`, got `bool`",
        ),
        (
            "main_inferred_bool",
            "fn main() { false }",
            "`main` function must return `int`, got `bool`",
        ),
        (
            "bool_fn_returns_int",
            "fn is_valid(): bool { 1 }\nfn main(): int { 0 }",
            "function `is_valid` expects return type `bool`, got `int`",
        ),
        (
            "int_fn_returns_bool",
            "fn f(): int { true }\nfn main(): int { 0 }",
            "function `f` expects return type `int`, got `bool`",
        ),
        (
            "let_int_from_bool",
            "fn main(): int { let x: int = true\n x }",
            "expected `int`, found `bool`",
        ),
        (
            "let_bool_from_int",
            "fn main(): int { let b: bool = 1\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "assign_int_to_bool",
            "fn main(): int { let b: bool = true\n b = 1\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "assign_bool_to_int",
            "fn main(): int { let x: int = 1\n x = false\n x }",
            "expected `int`, found `bool`",
        ),
        (
            "compound_on_bool",
            "fn main(): int { let b: bool = true\n b += true\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "unary_neg_bool",
            "fn main(): int { -true\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "unary_pos_bool",
            "fn main(): int { +false\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "add_bools",
            "fn main(): int { true + false\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "add_int_and_bool",
            "fn main(): int { 1 + true }",
            "expected `int`, found `bool`",
        ),
        (
            "call_bool_param_with_int",
            "fn f(b: bool) { b }\nfn main(): int { f(1)\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "call_int_param_with_bool",
            "fn f(x: int) { x }\nfn main(): int { f(true) }",
            "expected `int`, found `bool`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn checks_comparison_and_logical_ops_and_errors() {
    let typed = compile(
        "\
fn in_range(x: int, min: int, max: int): bool {
    x >= min && x <= max
}

fn is_invalid(x: int): bool {
    x < 0 || x > 100
}

fn invert(x: bool): bool {
    !x
}

fn compare(x: int, y: int): bool {
    x == y
}

fn inferred_eq_bool(a: bool, b: bool) {
    a == b && a != !b
}

fn main(): int {
    let ok: bool = in_range(5, 0, 10) && !is_invalid(5) && invert(false) && compare(3, 3)
    inferred_eq_bool(ok, true)
    0
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[1].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[2].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[3].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[4].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[5].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "not_int",
            "fn main(): int { !1\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "and_ints",
            "fn main(): int { 1 && 2\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "and_bool_int",
            "fn main(): int { true && 1\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "or_bool_int",
            "fn main(): int { false || 0\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "lt_bools",
            "fn main(): int { true < false\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "ge_bool_int",
            "fn main(): int { true >= 0\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "eq_int_bool",
            "fn main(): int { 1 == true\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "ne_bool_int",
            "fn main(): int { false != 0\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "chained_lt_rejected",
            "fn main(): int { 1 < 2 < 3\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "chained_eq_int_rejected",
            "fn main(): int { 1 == 2 == 3\n 0 }",
            "expected `bool`, found `int`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn checks_if_else_types_scoping_and_errors() {
    let typed = compile(
        "\
fn pick(flag: bool) {
    if flag { 1 } else { 2 }
}

fn negate_if(flag: bool) {
    if flag { false } else { true }
}

fn mutate_unit(x: int): [] {
    if x > 0 {
        x += 1
    } else if x < 0 {
        x -= 1
    }
}

fn empty_unit() {}

fn explicit_unit_lit(u: []): [] {
    u
}

fn main(): int {
    let x: int = pick(negate_if(false))
    let u: [] = []
    if x > 0 {
        x += 10
    }
    if x > 5 {
        x += 1
    } else {
        []
    }
    mutate_unit(x)
    empty_unit()
    explicit_unit_lit(u)
    x
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::INT);
    assert_eq!(typed.functions[1].return_type, TypeId::BOOL);
    assert_eq!(typed.functions[2].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[3].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[4].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[5].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "non_bool_condition",
            "fn main(): int { if 1 { 2 } else { 3 } }",
            "expected `bool`, found `int`",
        ),
        (
            "unit_condition",
            "fn main(): int { if {} { 2 } else { 3 } }",
            "expected `bool`, found `[]`",
        ),
        (
            "unit_lit_condition",
            "fn main(): int { if [] { 2 } else { 3 } }",
            "expected `bool`, found `[]`",
        ),
        (
            "if_without_else_non_unit",
            "fn main(): int { if true { 1 }\n 0 }",
            "`if` without `else` must evaluate to `[]`, found `int`",
        ),
        (
            "else_if_without_final_else_non_unit",
            "fn main(): int { if true { 1 } else if false { 2 }\n 0 }",
            "`if` without `else` must evaluate to `[]`, found `int`",
        ),
        (
            "branch_mismatch_int_bool",
            "fn main(): int { if true { 1 } else { false } }",
            "expected `int`, found `bool`",
        ),
        (
            "branch_mismatch_unit_int",
            "fn main(): int { let x: int = 1\n if true { x += 1 } else { 2 }\n x }",
            "expected `[]`, found `int`",
        ),
        (
            "branch_mismatch_int_unit",
            "fn main(): int { let x: int = 1\n if true { 2 } else { x += 1 }\n x }",
            "expected `int`, found `[]`",
        ),
        (
            "branch_mismatch_bool_int",
            "fn f(): bool { if true { false } else { 1 } }\nfn main(): int { 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "else_if_branch_mismatch",
            "fn main(): int { if true { 1 } else if false { 2 } else { true } }",
            "expected `int`, found `bool`",
        ),
        (
            "unit_eq_unit_rejected",
            "fn main(): int { [] == []\n 0 }",
            "cannot compare values of type `[]`",
        ),
        (
            "unit_ne_unit_rejected",
            "fn f(): [] {}\nfn main(): int { f() != f()\n 0 }",
            "cannot compare values of type `[]`",
        ),
        (
            "then_local_leaks_to_else",
            "fn main(): int { if true { let a: int = 1\n a } else { a } }",
            "undefined variable `a`",
        ),
        (
            "then_local_leaks_after_if",
            "fn main(): int { if true { let a: int = 1\n a } else { 2 }\n a }",
            "undefined variable `a`",
        ),
        (
            "unannotated_recursive_if",
            "fn fact(n: int) { if n <= 1 { 1 } else { n * fact(n - 1) } }\nfn main(): int { fact(5) }",
            "cannot infer return type of recursive function `fact`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn checks_loops_break_cont_ret_and_errors() {
    let typed = compile(
        "\
fn early(x: int): int {
    if x > 0 {
        ret 1
    } else {
        ret 2
    }
}

fn inf_ret(): int {
    for {
        ret 42
    }
}

fn inferred_with_ret(x: int) {
    if x > 0 {
        ret 10
    }
    20
}

fn unit_early(flag: bool): [] {
    if flag {
        ret
    }
}

fn main(): int {
    let sum: int = 0
    for i: int in 0..10 {
        if i == 2 {
            cont
        }
        if i == 8 {
            break
        }
        sum += i
    }
    for j: int in 0..=3 {
        sum += j
    }
    unit_early(true)
    sum + early(1) + inf_ret() + inferred_with_ret(0)
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::INT);
    assert_eq!(typed.functions[1].return_type, TypeId::INT);
    assert_eq!(typed.functions[2].return_type, TypeId::INT);
    assert_eq!(typed.functions[3].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[4].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "break_outside_loop",
            "fn main(): int { break\n 0 }",
            "`break` outside of a loop",
        ),
        (
            "cont_outside_loop",
            "fn main(): int { cont\n 0 }",
            "`cont` outside of a loop",
        ),
        (
            "for_non_bool_cond",
            "fn main(): int { for 1 { break }\n 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "for_range_bool_var",
            "fn main(): int { for b: bool in 0..10 { }\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "for_range_bool_start",
            "fn main(): int { for i: int in true..10 { }\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "for_range_bool_end",
            "fn main(): int { for i: int in 0..false { }\n 0 }",
            "expected `int`, found `bool`",
        ),
        (
            "for_var_leaks_after_loop",
            "fn main(): int { for i: int in 0..10 { }\n i }",
            "undefined variable `i`",
        ),
        (
            "for_var_duplicate_in_body",
            "fn main(): int { for i: int in 0..10 { let i: int = 1 }\n 0 }",
            "duplicate variable `i` in the same scope",
        ),
        (
            "ret_wrong_type",
            "fn main(): int { ret true }",
            "expected `int`, found `bool`",
        ),
        (
            "bare_ret_in_int_fn",
            "fn main(): int { ret }",
            "expected `int`, found `[]`",
        ),
        (
            "val_ret_in_unit_fn",
            "fn f(): [] { ret 1 }\nfn main(): int { 0 }",
            "expected `[]`, found `int`",
        ),
        (
            "inferred_ret_mismatch",
            "fn f(x: int) { if x > 0 { ret true }\n 0 }\nfn main(): int { 0 }",
            "expected `bool`, found `int`",
        ),
        (
            "non_exhaustive_ret",
            "fn f(x: int): int { if x > 0 { ret 1 } }\nfn main(): int { f(1) }",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "inf_loop_with_break_falls_off_end",
            "fn f(): int { for { break } }\nfn main(): int { f() }",
            "function `f` expects return type `int`, got `[]`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
