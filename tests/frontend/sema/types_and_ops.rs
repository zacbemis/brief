use brief::check_source as compile;
use brief::sema::TypedExprKind;
use brief::types::TypeId;

use super::check_err;

#[test]
fn checks_bitwise_types_and_contextual_literals() {
    let typed = compile(
        "\
fn narrow(x: byt, count: lng): byt { x >> count }
fn wide(x: ulng): ulng { (~0 & x) | (1 << 63) }
fn use_rhs_hint(x: uint): uint { (1 << 31) ^ x }
fn infer_from_equality(x: uint): bln { (1 << 31) == x }
fn main(): int { 0 }
",
    )
    .unwrap();
    assert_eq!(
        typed.functions[0].body.tail.as_ref().unwrap().ty,
        TypeId::BYT
    );
    assert_eq!(
        typed.functions[1].body.tail.as_ref().unwrap().ty,
        TypeId::ULNG
    );
    assert_eq!(
        typed.functions[2].body.tail.as_ref().unwrap().ty,
        TypeId::UINT
    );
    assert_eq!(
        typed.functions[3].body.tail.as_ref().unwrap().ty,
        TypeId::BLN
    );

    for (source, expected) in [
        ("~true", "expected integer type, found `bln`"),
        ("1.0 & 1.0", "expected integer type, found `dbl`"),
        ("'a' | 'b'", "expected integer type, found `chr`"),
        ("1 << false", "expected integer type, found `bln`"),
        ("1.0 >> 1", "expected integer type, found `dbl`"),
        (
            "let a: int = 1\nlet b: uint = 2\na ^ b",
            "expected `int`, found `uint`",
        ),
        (
            "let a: int = 1\na <<= false\na",
            "expected integer type, found `bln`",
        ),
        (
            "let a: int = 1\nlet b: uint = 2\na |= b\na",
            "expected `int`, found `uint`",
        ),
        (
            "let a: int = 1\nref b: int = a\nb.adr &= 1\n0",
            "operator `&=` cannot be applied to address type",
        ),
    ] {
        let error = check_err(&format!("fn main(): int {{ {source} }}"));
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn checks_bool_types_and_mismatches() {
    let typed = compile(
        "\
fn is_valid(): bln {
    true
}

fn other_flag(): bln {
    false
}

fn main(): int {
    let valid: bln = is_valid()
    let other: bln = other_flag()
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
            "main_omitted_return_type",
            "fn main() { false }",
            "`main` function must return `int`, got `[]`",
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
            "fn f(b: bln): bln { b }\nfn main(): int { f(1)\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "call_int_param_with_bool",
            "fn f(x: int): int { x }\nfn main(): int { f(true) }",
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

fn eq_bool(a: bln, b: bln): bln {
    a == b && a != !b
}

fn main(): int {
    let ok: bln = in_range(5, 0, 10) && !is_invalid(5) && invert(false) && compare(3, 3)
    eq_bool(ok, true)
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
fn checks_all_primitive_types_literals_and_conversions() {
    let typed = compile(
        "\
fn default_dbl(): dbl { 1.5 }
fn default_chr(): chr { 'A' }
fn infer_from_rhs(x: lng): lng { 1 + x }
fn infer_if_branch(c: bln, x: flt): flt { if c { 1.5 } else { x } }
fn infer_else_if_chain(c1: bln, c2: bln, x: lng): lng { if c1 { 1 } else if c2 { 2 } else { x } }
fn tail_from_ret(c: bln): ulng {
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
    let k: chr = @convert(chr, '🚀')
    let b_id: bln = @convert(bln, b)
    let d2: dbl = default_dbl()
    let k2: chr = default_chr()
    let g2: lng = infer_from_rhs(@convert(lng, 5000000000)) + infer_else_if_chain(b_id, false, @convert(lng, 3))
    let g3: lng = (1 + 2) + g2
    let i2: flt = (1.0 + 0.5) * infer_if_branch(b, @convert(flt, 2.5))
    let h2: ulng = tail_from_ret(b)
    let u: uint = @convert(uint, k)
    let k3: chr = @convert(chr, 65)
    let u2: ulng = @convert(ulng, 18446744073709551615)
    for idx: byt in 0..=10 { }
    for idx2: ulng in 0..5 { }
    @convert(int, a) + @convert(int, c) + @convert(int, d) + e + @convert(int, f) + @convert(int, g) + @convert(int, h) + @convert(int, h2) + @convert(int, i) + @convert(int, i_sub) + @convert(int, i_under) + @convert(int, j) + @convert(int, j_sub) + @convert(int, j_under) + @convert(int, d2) + @convert(int, g3) + @convert(int, i2) + @convert(int, u) + @convert(int, @convert(uint, k2)) + @convert(int, @convert(uint, k3)) + @convert(int, u2)
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::DBL);
    assert_eq!(typed.functions[1].return_type, TypeId::CHR);
    assert_eq!(typed.functions[2].return_type, TypeId::LNG);
    assert_eq!(typed.functions[3].return_type, TypeId::FLT);
    assert_eq!(typed.functions[4].return_type, TypeId::LNG);
    assert_eq!(typed.functions[5].return_type, TypeId::ULNG);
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
            "arith_chr",
            "fn main(): int { 'a' + 'b'\n 0 }",
            "expected numeric type, found `chr`",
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
            "call_primitive_int",
            "fn main(): int { int(1) }",
            "cannot call type `int` as a function",
        ),
        (
            "call_primitive_lng",
            "fn main(): int { let x: int = 10\n let y: lng = lng(x)\n 0 }",
            "cannot call type `lng` as a function",
        ),
        (
            "call_primitive_zero_args",
            "fn main(): int { int() }",
            "cannot call type `int` as a function",
        ),
        (
            "call_primitive_two_args",
            "fn main(): int { int(1, 2) }",
            "cannot call type `int` as a function",
        ),
        (
            "conv_bln_from_int",
            "fn main(): int { @convert(bln, 1)\n 0 }",
            "cannot convert `int` to `bln`",
        ),
        (
            "conv_int_from_bln",
            "fn main(): int { @convert(int, true) }",
            "cannot convert `bln` to `int`",
        ),
        (
            "conv_chr_from_int",
            "fn main(): int { let x: int = 65\n @convert(chr, x)\n 0 }",
            "cannot convert `int` to `chr`",
        ),
        (
            "conv_int_from_chr",
            "fn main(): int { @convert(int, 'a') }",
            "cannot convert `chr` to `int`",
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
            "fn main(): int { let x: byt = 65\n @convert(chr, x)\n 0 }",
            "cannot convert `byt` to `chr`",
        ),
        (
            "conv_chr_from_neg_lit",
            "fn main(): int { @convert(chr, -1)\n 0 }",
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
            "main_returns_dbl",
            "fn main(): dbl { 1.5 }",
            "`main` function must return `int`, got `dbl`",
        ),
        (
            "main_returns_chr",
            "fn main(): chr { 'a' }",
            "`main` function must return `int`, got `chr`",
        ),
        (
            "utf8_char_col_accuracy",
            "fn main(): int { let c: chr = '🚀'\n let x: int = \"café 🚀\" + 1\n x }",
            "test.brf:2:15: error: type `int` cannot be constructed from a string literal",
        ),
        (
            "utf8_after_multibyte_col_accuracy",
            "fn main(): int { let s: chr = 'é'\n let x: int = '🚀' == 1\n x }",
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
