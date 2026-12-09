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
        TypedExprKind::IntLit(i128::from(i32::MIN))
    );

    let max = compile("fn main(): int { 2147483647 }").unwrap();
    assert_eq!(
        max.functions[0].body.tail.as_deref().unwrap().kind,
        TypedExprKind::IntLit(i128::from(i32::MAX))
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
fn is_valid(): bln {
    true
}

fn inferred_flag() {
    false
}

fn main(): int {
    let valid: bln = is_valid()
    let other: bln = inferred_flag()
    valid = other
    0
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::BLN);
    assert_eq!(typed.functions[1].return_type, TypeId::BLN);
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
            "fn main(): bln { true }",
            "`main` function must return `int`, got `bln`",
        ),
        (
            "main_inferred_bool",
            "fn main() { false }",
            "`main` function must return `int`, got `bln`",
        ),
        (
            "bool_fn_returns_int",
            "fn is_valid(): bln { 1 }\nfn main(): int { 0 }",
            "function `is_valid` expects return type `bln`, got `int`",
        ),
        (
            "int_fn_returns_bool",
            "fn f(): int { true }\nfn main(): int { 0 }",
            "function `f` expects return type `int`, got `bln`",
        ),
        (
            "let_int_from_bool",
            "fn main(): int { let x: int = true\n x }",
            "expected `int`, found `bln`",
        ),
        (
            "let_bool_from_int",
            "fn main(): int { let b: bln = 1\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "assign_int_to_bool",
            "fn main(): int { let b: bln = true\n b = 1\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "assign_bool_to_int",
            "fn main(): int { let x: int = 1\n x = false\n x }",
            "expected `int`, found `bln`",
        ),
        (
            "compound_on_bool",
            "fn main(): int { let b: bln = true\n b += true\n 0 }",
            "expected numeric type, found `bln`",
        ),
        (
            "unary_neg_bool",
            "fn main(): int { -true\n 0 }",
            "expected signed numeric type, found `bln`",
        ),
        (
            "unary_pos_bool",
            "fn main(): int { +false\n 0 }",
            "expected numeric type, found `bln`",
        ),
        (
            "add_bools",
            "fn main(): int { true + false\n 0 }",
            "expected numeric type, found `bln`",
        ),
        (
            "add_int_and_bool",
            "fn main(): int { 1 + true }",
            "expected `int`, found `bln`",
        ),
        (
            "call_bool_param_with_int",
            "fn f(b: bln) { b }\nfn main(): int { f(1)\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "call_int_param_with_bool",
            "fn f(x: int) { x }\nfn main(): int { f(true) }",
            "expected `int`, found `bln`",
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
fn in_range(x: int, min: int, max: int): bln {
    x >= min && x <= max
}

fn is_invalid(x: int): bln {
    x < 0 || x > 100
}

fn invert(x: bln): bln {
    !x
}

fn compare(x: int, y: int): bln {
    x == y
}

fn inferred_eq_bool(a: bln, b: bln) {
    a == b && a != !b
}

fn main(): int {
    let ok: bln = in_range(5, 0, 10) && !is_invalid(5) && invert(false) && compare(3, 3)
    inferred_eq_bool(ok, true)
    0
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::BLN);
    assert_eq!(typed.functions[1].return_type, TypeId::BLN);
    assert_eq!(typed.functions[2].return_type, TypeId::BLN);
    assert_eq!(typed.functions[3].return_type, TypeId::BLN);
    assert_eq!(typed.functions[4].return_type, TypeId::BLN);
    assert_eq!(typed.functions[5].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "not_int",
            "fn main(): int { !1\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "and_ints",
            "fn main(): int { 1 && 2\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "and_bool_int",
            "fn main(): int { true && 1\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "or_bool_int",
            "fn main(): int { false || 0\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "lt_bools",
            "fn main(): int { true < false\n 0 }",
            "cannot order values of type `bln`",
        ),
        (
            "ge_bool_int",
            "fn main(): int { true >= 0\n 0 }",
            "cannot order values of type `bln`",
        ),
        (
            "eq_int_bool",
            "fn main(): int { 1 == true\n 0 }",
            "expected `int`, found `bln`",
        ),
        (
            "ne_bool_int",
            "fn main(): int { false != 0\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "chained_lt_rejected",
            "fn main(): int { 1 < 2 < 3\n 0 }",
            "cannot order values of type `bln`",
        ),
        (
            "chained_eq_int_rejected",
            "fn main(): int { 1 == 2 == 3\n 0 }",
            "expected `bln`, found `int`",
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
fn pick(flag: bln) {
    if flag { 1 } else { 2 }
}

fn negate_if(flag: bln) {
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
    assert_eq!(typed.functions[1].return_type, TypeId::BLN);
    assert_eq!(typed.functions[2].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[3].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[4].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[5].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "non_bool_condition",
            "fn main(): int { if 1 { 2 } else { 3 } }",
            "expected `bln`, found `int`",
        ),
        (
            "unit_condition",
            "fn main(): int { if {} { 2 } else { 3 } }",
            "expected `bln`, found `[]`",
        ),
        (
            "unit_lit_condition",
            "fn main(): int { if [] { 2 } else { 3 } }",
            "expected `bln`, found `[]`",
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
            "expected `int`, found `bln`",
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
            "fn f(): bln { if true { false } else { 1 } }\nfn main(): int { 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "else_if_branch_mismatch",
            "fn main(): int { if true { 1 } else if false { 2 } else { true } }",
            "expected `int`, found `bln`",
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

fn unit_early(flag: bln): [] {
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
            "expected `bln`, found `int`",
        ),
        (
            "for_range_bool_var",
            "fn main(): int { for b: bln in 0..10 { }\n 0 }",
            "range loop variable must be an integer type, found `bln`",
        ),
        (
            "for_range_bool_start",
            "fn main(): int { for i: int in true..10 { }\n 0 }",
            "expected `int`, found `bln`",
        ),
        (
            "for_range_bool_end",
            "fn main(): int { for i: int in 0..false { }\n 0 }",
            "expected `int`, found `bln`",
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
            "expected `int`, found `bln`",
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
            "expected `bln`, found `int`",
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

#[test]
fn checks_all_primitive_types_literals_and_conversions() {
    let typed = compile(
        "\
fn default_dbl() { 1.5 }
fn default_chr() { 'A' }
fn default_str() { \"hi\" }
fn infer_from_rhs(x: lng) { 1 + x }
fn infer_if_branch(c: bln, x: flt) { if c { 1.5 } else { x } }
fn infer_else_if_chain(c1: bln, c2: bln, x: lng) { if c1 { 1 } else if c2 { 2 } else { x } }
fn infer_tail_from_ret(c: bln) {
    let x: ulng = 10
    if c { ret x }
    20
}

fn main(): int {
    let a: byt = 255
    let b: bln = true
    let c: sht = -32768
    let d: usht = 65535
    let e: int = -2147483648
    let f: uint = 4294967295
    let g: lng = -9223372036854775808
    let h: ulng = +18446744073709551615
    let i: flt = --1.5
    let i_sub: flt = 1e-45
    let i_under: flt = 1e-46
    let j: dbl = 2.718281828459045
    let j_sub: dbl = 5e-324
    let j_under: dbl = 1e-400
    let k: chr = chr('🚀')
    let l: str = str(\"hello\")
    let b_id: bln = bln(b)
    let d2: dbl = default_dbl()
    let k2: chr = default_chr()
    let l2: str = default_str()
    let g2: lng = infer_from_rhs(lng(5000000000)) + infer_else_if_chain(b_id, false, lng(3))
    let g3: lng = (1 + 2) + g2
    let i2: flt = (1.0 + 0.5) * infer_if_branch(b, flt(2.5))
    let h2: ulng = infer_tail_from_ret(b)
    let u: uint = uint(k)
    let k3: chr = chr(65)
    let u2: ulng = ulng(18446744073709551615)
    for idx: byt in 0..=10 { }
    for idx2: ulng in 0..5 { }
    int(a) + int(c) + int(d) + e + int(f) + int(g) + int(h) + int(h2) + int(i) + int(i_sub) + int(i_under) + int(j) + int(j_sub) + int(j_under) + int(d2) + int(g3) + int(i2) + int(u) + int(uint(k2)) + int(uint(k3)) + int(u2) + if l == l2 { 1 } else { 0 }
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::DBL);
    assert_eq!(typed.functions[1].return_type, TypeId::CHR);
    assert_eq!(typed.functions[2].return_type, TypeId::STR);
    assert_eq!(typed.functions[3].return_type, TypeId::LNG);
    assert_eq!(typed.functions[4].return_type, TypeId::FLT);
    assert_eq!(typed.functions[5].return_type, TypeId::LNG);
    assert_eq!(typed.functions[6].return_type, TypeId::ULNG);
}

#[test]
fn rejects_invalid_primitive_operations_literals_and_conversions() {
    for (name, src, expected) in [
        (
            "byt_overflow",
            "fn main(): int { let x: byt = 256\n 0 }",
            "out of range for `byt`",
        ),
        (
            "byt_neg",
            "fn main(): int { let x: byt = -1\n 0 }",
            "cannot apply unary `-` to unsigned type `byt`",
        ),
        (
            "sht_max_overflow",
            "fn main(): int { let x: sht = 32768\n 0 }",
            "out of range for `sht`",
        ),
        (
            "sht_min_overflow",
            "fn main(): int { let x: sht = -32769\n 0 }",
            "out of range for `sht`",
        ),
        (
            "usht_overflow",
            "fn main(): int { let x: usht = 65536\n 0 }",
            "out of range for `usht`",
        ),
        (
            "uint_overflow",
            "fn main(): int { let x: uint = 4294967296\n 0 }",
            "out of range for `uint`",
        ),
        (
            "lng_max_overflow",
            "fn main(): int { let x: lng = 9223372036854775808\n 0 }",
            "out of range for `lng`",
        ),
        (
            "flt_overflow",
            "fn main(): int { let x: flt = 1e39\n 0 }",
            "out of range for `flt`",
        ),
        (
            "dbl_overflow",
            "fn main(): int { let x: dbl = 1e309\n 0 }",
            "out of range for `dbl`",
        ),
        (
            "neg_unsigned_var",
            "fn main(): int { let x: uint = 1\n -x\n 0 }",
            "cannot apply unary `-` to unsigned type `uint`",
        ),
        (
            "rem_on_flt",
            "fn main(): int { let x: flt = 1.0\n x % 1.0\n 0 }",
            "operator `%` requires integer type, found `flt`",
        ),
        (
            "rem_assign_on_dbl",
            "fn main(): int { let x: dbl = 1.0\n x %= 1.0\n 0 }",
            "operator `%` requires integer type, found `dbl`",
        ),
        (
            "mixed_int_lng",
            "fn main(): int { let a: int = 1\n let b: lng = 2\n a + b\n 0 }",
            "expected `int`, found `lng`",
        ),
        (
            "mixed_flt_dbl",
            "fn main(): int { let a: flt = 1.0\n let b: dbl = 2.0\n a + b\n 0 }",
            "expected `flt`, found `dbl`",
        ),
        (
            "mixed_int_dbl",
            "fn main(): int { let a: dbl = 1.0\n 1 + a\n 0 }",
            "expected `int`, found `dbl`",
        ),
        (
            "order_str",
            "fn main(): int { \"a\" < \"b\"\n 0 }",
            "cannot order values of type `str`",
        ),
        (
            "arith_chr",
            "fn main(): int { 'a' + 'b'\n 0 }",
            "expected numeric type, found `chr`",
        ),
        (
            "arith_str",
            "fn main(): int { \"a\" + \"b\"\n 0 }",
            "expected numeric type, found `str`",
        ),
        (
            "range_flt",
            "fn main(): int { for x: flt in 0.0..1.0 { }\n 0 }",
            "range loop variable must be an integer type, found `flt`",
        ),
        (
            "range_chr",
            "fn main(): int { for c: chr in 'a'..'z' { }\n 0 }",
            "range loop variable must be an integer type, found `chr`",
        ),
        (
            "fn_named_byt",
            "fn byt(): int { 0 }\nfn main(): int { 0 }",
            "cannot define function with primitive type name `byt`",
        ),
        (
            "fn_named_str",
            "fn str(): int { 0 }\nfn main(): int { 0 }",
            "cannot define function with primitive type name `str`",
        ),
        (
            "conv_bln_from_int",
            "fn main(): int { bln(1)\n 0 }",
            "cannot convert `int` to `bln`",
        ),
        (
            "conv_int_from_bln",
            "fn main(): int { int(true) }",
            "cannot convert `bln` to `int`",
        ),
        (
            "conv_str_from_int",
            "fn main(): int { str(1)\n 0 }",
            "cannot convert `int` to `str`",
        ),
        (
            "conv_int_from_str",
            "fn main(): int { int(\"1\") }",
            "cannot convert `str` to `int`",
        ),
        (
            "conv_chr_from_int",
            "fn main(): int { let x: int = 65\n chr(x)\n 0 }",
            "cannot convert `int` to `chr`",
        ),
        (
            "conv_int_from_chr",
            "fn main(): int { int('a') }",
            "cannot convert `chr` to `int`",
        ),
        (
            "conv_zero_args",
            "fn main(): int { int() }",
            "conversion to `int` expects 1 argument, got 0",
        ),
        (
            "conv_two_args",
            "fn main(): int { int(1, 2) }",
            "conversion to `int` expects 1 argument, got 2",
        ),
        (
            "byt_double_neg",
            "fn main(): int { let x: byt = --1\n 0 }",
            "cannot apply unary `-` to unsigned type `byt`",
        ),
        (
            "sht_paren_min_overflow",
            "fn main(): int { let x: sht = -(32768)\n 0 }",
            "out of range for `sht`",
        ),
        (
            "int_paren_min_overflow",
            "fn main(): int { let x: int = -(2147483648)\n 0 }",
            "out of range for `int`",
        ),
        (
            "lng_min_minus_one",
            "fn main(): int { let x: lng = -9223372036854775809\n 0 }",
            "out of range for `lng`",
        ),
        (
            "ulng_neg_zero",
            "fn main(): int { let x: ulng = -0\n 0 }",
            "cannot apply unary `-` to unsigned type `ulng`",
        ),
        (
            "mixed_dbl_int",
            "fn main(): int { let a: dbl = 1.0\n a + 1\n 0 }",
            "expected `dbl`, found `int`",
        ),
        (
            "local_shadows_prim_conv",
            "fn main(): int { let byt: int = 5\n byt(1) }",
            "cannot call local variable `byt` as a function",
        ),
        (
            "conv_chr_from_byt",
            "fn main(): int { let x: byt = 65\n chr(x)\n 0 }",
            "cannot convert `byt` to `chr`",
        ),
        (
            "conv_chr_from_neg_lit",
            "fn main(): int { chr(-1)\n 0 }",
            "cannot apply unary `-` to unsigned type `uint`",
        ),
        (
            "main_returns_lng",
            "fn main(): lng { 0 }",
            "`main` function must return `int`, got `lng`",
        ),
        (
            "main_returns_uint",
            "fn main(): uint { 0 }",
            "`main` function must return `int`, got `uint`",
        ),
        (
            "main_inferred_dbl",
            "fn main() { 1.5 }",
            "`main` function must return `int`, got `dbl`",
        ),
        (
            "main_inferred_chr",
            "fn main() { 'a' }",
            "`main` function must return `int`, got `chr`",
        ),
        (
            "main_inferred_str",
            "fn main() { \"a\" }",
            "`main` function must return `int`, got `str`",
        ),
        (
            "utf8_char_col_accuracy",
            "fn main(): int { let c: chr = '🚀'\n let x: int = \"café 🚀\" + 1\n x }",
            "test.brf:2:15: error: expected numeric type, found `str`",
        ),
        (
            "utf8_after_multibyte_col_accuracy",
            "fn main(): int { let s: str = \"café 🚀\"\n let x: int = '🚀' == 1\n x }",
            "test.brf:2:22: error: expected `chr`, found `int`",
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
fn never_propagation_dead_break_and_inference_depth() {
    // Ill-typed operations combined with diverging `never` operands must still be rejected.
    for (name, src, expected) in [
        (
            "never_plus_str",
            "fn main(): int { let x: str = { ret 0 } + \"a\"\n 0 }",
            "expected numeric type, found `str`",
        ),
        (
            "str_plus_never",
            "fn main(): int { let x: str = \"a\" + { ret 0 }\n 0 }",
            "expected numeric type, found `str`",
        ),
        (
            "bool_rem_never",
            "fn main(): int { let x: bln = true % { ret 0 }\n 0 }",
            "operator `%` requires integer type, found `bln`",
        ),
        (
            "never_rem_bool",
            "fn main(): int { let x: bln = { ret 0 } % true\n 0 }",
            "operator `%` requires integer type, found `bln`",
        ),
        (
            "never_lt_str",
            "fn main(): int { let b: bln = { ret 0 } < \"a\"\n 0 }",
            "cannot order values of type `str`",
        ),
        (
            "unit_plus_never",
            "fn main(): int { let u: [] = [] + { ret 0 }\n 0 }",
            "expected numeric type, found `[]`",
        ),
        (
            "short_circuit_and_does_not_diverge",
            "fn f(): int { false && { ret 1 } }\nfn main(): int { f() }",
            "expects return type `int`, got `bln`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }

    // Valid diverging expressions and unreachable `break` in infinite loops must be accepted.
    for (name, src) in [
        (
            "dead_break_after_ret_in_infinite_for",
            "fn f(): int { for { ret 1\n break } }\nfn main(): int { f() }",
        ),
        (
            "dead_break_in_diverging_if_cond",
            "fn f(): int { for { if { ret 1 } { break } } }\nfn main(): int { f() }",
        ),
        (
            "call_with_diverging_arg",
            "fn g(x: int): [] {}\nfn f(): int { g({ ret 1 }) }\nfn main(): int { f() }",
        ),
        (
            "not_of_diverging",
            "fn f(): int { !{ ret 1 } }\nfn main(): int { f() }",
        ),
        (
            "binary_with_diverging",
            "fn f(): int { { ret 1 } + 2 }\nfn main(): int { f() }",
        ),
        (
            "eq_with_diverging",
            "fn f(): int { { ret 1 } == 1 }\nfn main(): int { f() }",
        ),
        (
            "logical_lhs_diverging",
            "fn f(): int { { ret 1 } && true }\nfn main(): int { f() }",
        ),
        (
            "if_without_else_diverging_cond",
            "fn f(): int { if { ret 1 } { [] } }\nfn main(): int { f() }",
        ),
    ] {
        compile(src).unwrap_or_else(|e| panic!("case `{name}` failed: {}", e.message));
    }

    // Deep chain of unannotated functions must fail cleanly rather than stack-overflow.
    let mut chain = String::new();
    for i in 0..80 {
        chain.push_str(&format!("fn f{i}() {{ f{}() }}\n", i + 1));
    }
    chain.push_str("fn f80(): int { 0 }\nfn main(): int { f0() }\n");
    let err = check_err(&chain);
    assert!(
        err.contains("inference depth limit exceeded"),
        "unexpected err: {err}"
    );
}
