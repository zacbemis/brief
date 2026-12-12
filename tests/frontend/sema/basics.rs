use brief::check_source as compile;
use brief::sema::TypedExprKind;
use brief::types::TypeId;

use super::check_err;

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
fn checks_functions_calls_and_return_types() {
    // Forward calls and both omitted and explicit `: []` unit return types succeed.
    let typed = compile(
        "\
fn main(): int {
    noop()
    noop_explicit()
    add(10, 20)
}
fn noop() {
    let z: int = 1
}
fn noop_explicit(): [] {
    ret
}
fn add(x: int, y: int): int {
    x + y
}
",
    )
    .unwrap();
    assert_eq!(typed.functions.len(), 4);
    assert_eq!(typed.functions[0].return_type, TypeId::INT);
    assert_eq!(typed.functions[1].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[2].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[3].return_type, TypeId::INT);
    assert_eq!(typed.functions[3].params.len(), 2);

    // Explicit return types allow direct and mutual recursion.
    assert!(
        compile("fn loop_fn(x: int): int {\n    loop_fn(x)\n}\nfn main(): int {\n    1\n}\n")
            .is_ok()
    );

    for (name, src, expected) in [
        (
            "dup_param",
            "fn add(x: int, x: int): int { x }\nfn main(): int { 1 }",
            "duplicate parameter `x` in function `add`",
        ),
        (
            "unknown_param_type",
            "fn add(x: nope): int { 1 }\nfn main(): int { 1 }",
            "unknown type `nope`",
        ),
        (
            "main_with_wrong_param_type",
            "fn main(x: int): int { x }",
            "`main` parameter must have type `Arr(Str.t).t`, got `int`",
        ),
        (
            "main_with_too_many_params",
            "fn main(x: int, y: int): int { x + y }",
            "`main` function can take at most 1 parameter (`args: Arr(Str.t).t`)",
        ),
        (
            "main_omitted_return_type",
            "fn main() { 1 }",
            "`main` function must return `int`, got `[]`",
        ),
        (
            "omitted_return_type_with_ret_value",
            "fn f() { ret 1 }\nfn main(): int { 0 }",
            "expected `[]`, found `int`",
        ),
        (
            "shadow_param_same_scope",
            "fn f(x: int): int {\n    let x: int = 1\n    x\n}\nfn main(): int { f(2) }",
            "duplicate variable `x` in the same scope",
        ),
        (
            "undef_fn",
            "fn main(): int { missing(1) }",
            "undefined function `missing`",
        ),
        (
            "too_few_args",
            "fn add(x: int, y: int): int { x + y }\nfn main(): int { add(1) }",
            "function `add` expects 2 argument(s), got 1",
        ),
        (
            "too_many_args",
            "fn add(x: int, y: int): int { x + y }\nfn main(): int { add(1, 2, 3) }",
            "function `add` expects 2 argument(s), got 3",
        ),
        (
            "call_local_var",
            "fn add(x: int): int { x }\nfn main(): int {\n    let add: int = 5\n    add(1)\n}",
            "cannot call local variable `add` as a function",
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
fn checks_call_graphs_and_dead_function_errors() {
    // Diamond DAG and 3-cycle check cleanly with explicit return types.
    let typed = compile(
        "\
fn main(): int { a(1) + b(2) }
fn a(x: int): int { leaf(x) + 1 }
fn b(x: int): int { leaf(x) + 2 }
fn leaf(x: int): int { x }
fn c1(x: int): int { c2(x) }
fn c2(x: int): int { c3(x) }
fn c3(x: int): int { c1(x) }
",
    )
    .unwrap();
    assert_eq!(typed.functions.len(), 7);
    assert!(typed.functions.iter().all(|f| f.return_type == TypeId::INT));

    // Uncalled functions with errors still fail semantic analysis.
    for (name, src, expected) in [
        (
            "dead_fn_undef_var",
            "fn dead() { nope }\nfn main(): int { 0 }",
            "undefined variable `nope`",
        ),
        (
            "param_shadows_self_fn_call",
            "fn f(f: int): int { f(1) }\nfn main(): int { 0 }",
            "cannot call local variable `f` as a function",
        ),
        (
            "assign_to_call_result",
            "fn id(x: int): int { x }\nfn main(): int { id(1) = 2\n 0 }",
            "invalid assignment target",
        ),
        (
            "local_main_shadows_main_call",
            "fn main(): int { let main: int = 1\n main() }",
            "cannot call local variable `main` as a function",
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
fn checks_extern_functions_and_ffi_type_restrictions() {
    let typed = compile(
        "\
extern fn all_prims(
    a: byt, b: bln, c: sht, d: usht, e: int, f: uint,
    g: lng, h: ulng, i: flt, j: dbl, k: chr, ref p: Point
): ref byt
extern fn void_omitted(ref mem: byt)
extern fn void_explicit(): []
extern fn unused_symbol(x: int): bln

fn main(): int {
    let pt: Point = Point[1, 2]
    ref mem: byt = all_prims(1, true, -2, 3, -4, 5, -6, 7, 1.5, 2.5, 'a', pt)
    void_omitted(mem)
    void_omitted(null)
    void_explicit()
    forward_extern(10)
}

extern fn forward_extern(x: int): int
type Point [ x: int, y: int ]
",
    )
    .unwrap();

    assert_eq!(typed.extern_functions.len(), 5);
    assert_eq!(typed.extern_functions[1].return_type, TypeId::UNIT);
    assert_eq!(typed.extern_functions[2].return_type, TypeId::UNIT);
    assert_eq!(typed.extern_functions[4].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "extern_main",
            "extern fn main(): int\n",
            "cannot declare `main` as `extern`",
        ),
        (
            "extern_main_with_defined_main",
            "extern fn main(): int\nfn main(): int { 0 }",
            "cannot declare `main` as `extern`",
        ),
        (
            "extern_reserved_brief_fn_prefix",
            "extern fn __brief_fn_foo(): int\nfn main(): int { 0 }",
            "cannot declare `extern` function with reserved `__brief_` prefix",
        ),
        (
            "extern_reserved_brief_rt_prefix",
            "extern fn __brief_rt_str_eq(): int\nfn main(): int { 0 }",
            "cannot declare `extern` function with reserved `__brief_` prefix",
        ),
        (
            "extern_reserved_brief_str_prefix",
            "extern fn __brief_str_0(): int\nfn main(): int { 0 }",
            "cannot declare `extern` function with reserved `__brief_` prefix",
        ),
        (
            "duplicate_extern_and_extern",
            "extern fn foo()\nextern fn foo()\nfn main(): int { 0 }",
            "duplicate function `foo`",
        ),
        (
            "duplicate_extern_and_fn",
            "extern fn foo()\nfn foo() {}\nfn main(): int { 0 }",
            "duplicate function `foo`",
        ),
        (
            "duplicate_extern_param",
            "extern fn foo(x: int, x: int)\nfn main(): int { 0 }",
            "duplicate parameter `x` in function `foo`",
        ),
        (
            "extern_primitive_name",
            "extern fn int()\nfn main(): int { 0 }",
            "cannot define function with primitive type name `int`",
        ),
        (
            "extern_type_name",
            "type Box[v: int]\nextern fn Box()\nfn main(): int { 0 }",
            "cannot define function with type name `Box`",
        ),
        (
            "extern_unit_param",
            "extern fn foo(u: [])\nfn main(): int { 0 }",
            "zero-sized type `[]` is not allowed as an `extern` parameter",
        ),
        (
            "extern_empty_struct_param",
            "type Empty[]\nextern fn foo(e: Empty)\nfn main(): int { 0 }",
            "zero-sized type `Empty` is not allowed as an `extern` parameter",
        ),
        (
            "extern_empty_struct_return",
            "type Empty[]\nextern fn foo(): Empty\nfn main(): int { 0 }",
            "zero-sized type `Empty` is not allowed in `extern` function signatures",
        ),
        (
            "extern_transitive_zero_sized_param",
            "type Empty[]\ntype Wrap[e: Empty]\nextern fn foo(w: Wrap)\nfn main(): int { 0 }",
            "zero-sized type `Wrap` is not allowed as an `extern` parameter",
        ),
        (
            "extern_transitive_zero_sized_ref_param",
            "type Empty[]\ntype Wrap[e: Empty]\nextern fn foo(ref w: Wrap)\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `Wrap`",
        ),
        (
            "extern_unknown_param_type",
            "extern fn foo(x: Missing)\nfn main(): int { 0 }",
            "unknown type `Missing`",
        ),
        (
            "extern_ref_pointee_mismatch",
            "extern fn free(ref p: byt)\nfn main(): int { let x: int = 1\n free(x)\n 0 }",
            "expected `ref byt`, found `ref int`",
        ),
        (
            "extern_shadowed_by_local_call",
            "extern fn malloc(size: ulng): ref byt\nfn main(): int { let malloc: int = 1\n malloc(4)\n 0 }",
            "cannot call local variable `malloc` as a function",
        ),
        (
            "extern_unsigned_arg_negative",
            "extern fn malloc(size: ulng): ref byt\nfn main(): int { ref p: byt = malloc(-1)\n 0 }",
            "cannot apply unary `-` to unsigned type `ulng`",
        ),
        (
            "extern_ref_unit_param",
            "extern fn foo(ref u: [])\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "extern_record_by_value_param",
            "type Point[x: int, y: int]\nextern fn foo(p: Point)\nfn main(): int { 0 }",
            "record type `Point` cannot be passed by value in `extern` function signatures; use `ref Point` instead",
        ),
        (
            "extern_record_by_value_return",
            "type Point[x: int, y: int]\nextern fn foo(): Point\nfn main(): int { 0 }",
            "record type `Point` cannot be returned by value in `extern` function signatures; use `ref Point` instead",
        ),
        (
            "extern_wrong_arity",
            "extern fn abs(n: int): int\nfn main(): int { abs(1, 2) }",
            "function `abs` expects 1 argument(s), got 2",
        ),
        (
            "extern_ref_param_temporary",
            "extern fn free(ref p: byt)\nfn main(): int { free(1 + 2)\n 0 }",
            "cannot create reference to temporary value",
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
fn checks_main_with_cli_args_and_rejects_invalid_signatures() {
    use brief::diag::SourceMap;
    const ARR: &str = include_str!("../../../std/arr.brf");
    const STR: &str = include_str!("../../../std/str.brf");

    let check_with_std = |src: &str| {
        let mut sources = SourceMap::new();
        sources.add_file("std/arr.brf", ARR);
        sources.add_file("std/str.brf", STR);
        sources.add_file("main.brf", src);
        brief::check_sources(&sources)
    };

    let typed = check_with_std(
        "\
use std.Arr
use std.Str

fn main(args: Arr(Str.t).t): int {
    @convert(int, args.len())
}
",
    )
    .unwrap();
    assert!(typed.main_args.is_some());

    let typed_qualified = check_with_std(
        "\
fn main(args: std.Arr(std.Str.t).t): int {
    @convert(int, args.len())
}
",
    )
    .unwrap();
    assert!(typed_qualified.main_args.is_some());

    for (name, src, expected) in [
        (
            "ref_arr_str_rejected",
            "use std.Arr\nuse std.Str\nfn main(ref args: Arr(Str.t).t): int { 0 }",
            "`main` parameter must have type `Arr(Str.t).t`, got `ref std.Arr(std.Str.t).t`",
        ),
        (
            "arr_int_rejected",
            "use std.Arr\nfn main(args: Arr(int).t): int { 0 }",
            "`main` parameter must have type `Arr(Str.t).t`, got `std.Arr(int).t`",
        ),
        (
            "two_params_rejected",
            "use std.Arr\nuse std.Str\nfn main(args: Arr(Str.t).t, extra: int): int { extra }",
            "`main` function can take at most 1 parameter (`args: Arr(Str.t).t`)",
        ),
    ] {
        let err = check_with_std(src).unwrap_err().message;
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
