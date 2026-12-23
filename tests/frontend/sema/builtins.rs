use brief::types::TypeId;

use super::{check_err, compile};

#[test]
fn checks_all_compiler_builtins() {
    let typed = compile(
        "\
type Empty []
type Pair [
    byt
    lng
]

mod Geo {
    pub type Point [
        pub x: int
        pub y: int
    ]
}

extern fn malloc(size: ulng): ref byt
extern fn free(ref memory: byt)

fn diverge_with_trap(): int {
    @trap()
}

fn unevaluated_break_does_not_escape(): int {
    for {
        let s: ulng = @size({
            if false {
                break
            }
            1
        })
        s
    }
}

fn take_point(ref p: Geo.Point): int {
    p.x + p.y
}

fn main(): int {
    // `@size` and `@align` on types, unit, `ref T`, module-qualified types, and expressions.
    let s_prim: ulng = @size(byt) + @size(bln) + @size(sht) + @size(usht)
        + @size(int) + @size(uint) + @size(lng) + @size(ulng)
        + @size(flt) + @size(dbl) + @size(chr) + @size([])
    let a_prim: ulng = @align(byt) + @align(sht) + @align(int) + @align(lng)
        + @align([])
    let s_types: ulng = @size(Empty) + @align(Empty) + @size(Pair) + @align(Pair)
        + @size(Geo.Point) + @align(Geo.Point)
        + @size(ref int) + @align(ref Geo.Point)

    let p: Geo.Point = Geo.Point[1, 2]
    ref rp: Geo.Point = p
    let pair: Pair = Pair[1, 2]
    let s_exprs: ulng = @size(p) + @size(rp) + @size(rp.adr) + @size(p.x)
        + @size(pair.0) + @size(pair.1) + @size(1 + 2) + @size(1.5)
        + @size('a') + @size(true) + @align(p) + @align(pair.1)
        + @size({ let tmp: lng = 1\n tmp })

    // Local variable shadowing a type/module name resolves as expression in `@size`,
    // while `@convert` and `@cast` still resolve their first argument as a type.
    let int: byt = 7
    let shadow_size: ulng = @size(int)
    let shadow_conv: int = @convert(int, int)

    // `@convert` across numeric types, `uint` <-> `chr`, identity, and untyped literals.
    let c1: lng = @convert(lng, 5000000000)
    let c2: ulng = @convert(ulng, 18446744073709551615)
    let c3: chr = @convert(chr, 65)
    let c4: uint = @convert(uint, c3)
    let c5: flt = @convert(flt, 2.5)
    let c6: dbl = @convert(dbl, c5)
    let c7: int = @convert(int, c6)
    let c8: bln = @convert(bln, true)
    let c10: Geo.Point = @convert(Geo.Point, p)
    let c11: [] = @convert([], [])
    c11

    // `@cast` across address types, `null`, `if`, pointer arithmetic, `ref` binding & rebinding.
    ref mem: byt = malloc(@size(Geo.Point) * 2)
    ref pt: Geo.Point = @cast(Geo.Point, mem.adr)
    ref pt2: Geo.Point = @cast(Geo.Point, mem.adr) + 1
    pt.adr = @cast(Geo.Point, mem.adr)
    let pt_null: bln = @cast(Geo.Point, null) == null
    let pt_cond: bln = @cast(Geo.Point, if pt_null { mem.adr } else { null }) != null
    let pt_same: bln = @cast(Geo.Point, pt.adr) == pt.adr
    let sum_pt: int = take_point(@cast(Geo.Point, mem.adr))
    free(@cast(byt, pt.adr))
    pt2

    // `@trap()` as statement, `if` branch, `let`, `ref`, and operand.
    if !c8 || !pt_cond || !pt_same {
        @trap()
    }
    let chosen: int = if true { shadow_conv } else { @trap() }
    let unreachable_check: int = if false {
        let dead: int = @trap()
        ref dead_ref: int = @trap()
        @convert(int, @trap()) + dead + dead_ref
    } else {
        0
    }

    @convert(int, s_prim + a_prim + s_types + s_exprs + shadow_size)
        + @convert(int, c1) + @convert(int, c2) + @convert(int, c4)
        + c7 + c10.x + sum_pt + chosen + unreachable_check
}
",
    )
    .unwrap();

    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );
}

#[test]
fn rejects_invalid_compiler_builtins() {
    for (name, src, expected) in [
        (
            "unknown_builtin",
            "fn main(): int { @bogus()\n 0 }",
            "unknown compiler builtin `@bogus`",
        ),
        // Arity checks.
        (
            "size_zero_args",
            "fn main(): int { @size()\n 0 }",
            "`@size` expects 1 argument, got 0",
        ),
        (
            "size_two_args",
            "fn main(): int { @size(int, int)\n 0 }",
            "`@size` expects 1 argument, got 2",
        ),
        (
            "align_zero_args",
            "fn main(): int { @align()\n 0 }",
            "`@align` expects 1 argument, got 0",
        ),
        (
            "align_two_args",
            "fn main(): int { @align(int, int)\n 0 }",
            "`@align` expects 1 argument, got 2",
        ),
        (
            "convert_one_arg",
            "fn main(): int { @convert(int)\n 0 }",
            "`@convert` expects 2 arguments, got 1",
        ),
        (
            "convert_three_args",
            "fn main(): int { @convert(int, 1, 2)\n 0 }",
            "`@convert` expects 2 arguments, got 3",
        ),
        (
            "trap_with_arg",
            "fn main(): int { @trap(1)\n 0 }",
            "`@trap` expects 0 arguments, got 1",
        ),
        (
            "cast_one_arg",
            "fn main(): int { @cast(int)\n 0 }",
            "`@cast` expects 2 arguments, got 1",
        ),
        (
            "cast_three_args",
            "fn main(): int { let x: int = 1\n @cast(int, x.adr, 1)\n 0 }",
            "`@cast` expects 2 arguments, got 3",
        ),
        // `@size` / `@align` errors.
        (
            "size_returns_ulng_not_int",
            "fn main(): int { @size(int) }",
            "function `main` expects return type `int`, got `ulng`",
        ),
        (
            "align_returns_ulng_not_int",
            "fn main(): int { @align(int) }",
            "function `main` expects return type `int`, got `ulng`",
        ),
        (
            "size_of_module",
            "mod A {}\nfn main(): int { @size(A)\n 0 }",
            "`A` is a module, not a type or value",
        ),
        (
            "size_of_nested_module",
            "mod A { pub mod B {} }\nfn main(): int { @size(A.B)\n 0 }",
            "`A.B` is a module, not a type or value",
        ),
        (
            "size_of_function",
            "fn f(): int { 0 }\nfn main(): int { @size(f)\n 0 }",
            "`f` is a function, not a type or value",
        ),
        (
            "size_of_qualified_function",
            "mod A { pub fn f(): int { 0 } }\nfn main(): int { @size(A.f)\n 0 }",
            "`A.f` is a function, not a type or value",
        ),
        (
            "size_of_unknown_name",
            "fn main(): int { @size(Missing)\n 0 }",
            "undefined variable or type `Missing`",
        ),
        (
            "size_of_unknown_module",
            "fn main(): int { @size(Missing.t)\n 0 }",
            "unknown module `Missing`",
        ),
        (
            "size_of_ref_unit",
            "fn main(): int { @size(ref [])\n 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "align_of_ref_empty",
            "type Empty[]\nfn main(): int { @align(ref Empty)\n 0 }",
            "cannot create reference to zero-sized type `Empty`",
        ),
        (
            "size_of_diverging_expr",
            "fn main(): int { @size(@trap())\n 0 }",
            "cannot get size of diverging expression",
        ),
        (
            "align_of_diverging_expr",
            "fn main(): int { @align({ ret 0 })\n 0 }",
            "cannot get alignment of diverging expression",
        ),
        (
            "size_of_null",
            "fn main(): int { @size(null)\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "size_typechecks_unevaluated_expr",
            "fn main(): int { @size(1 + true)\n 0 }",
            "expected `int`, found `bln`",
        ),
        (
            "ref_to_size_temp",
            "fn main(): int { ref r: ulng = @size(int)\n 0 }",
            "cannot create reference to temporary value",
        ),
        // `@convert` errors.
        (
            "convert_non_type_first_arg",
            "fn main(): int { @convert(1 + 2, 3)\n 0 }",
            "expected type",
        ),
        (
            "convert_ref_type_first_arg",
            "fn main(): int { @convert(ref int, 1)\n 0 }",
            "cannot convert to reference type `ref int`",
        ),
        (
            "convert_ref_type_second_arg",
            "fn main(): int { @convert(int, ref int)\n 0 }",
            "expected expression, found reference type",
        ),
        (
            "convert_int_to_bln",
            "fn main(): int { @convert(bln, 1)\n 0 }",
            "cannot convert `int` to `bln`",
        ),
        (
            "convert_bln_to_int",
            "fn main(): int { @convert(int, true) }",
            "cannot convert `bln` to `int`",
        ),
        (
            "convert_adr_to_ulng",
            "fn main(): int { let x: int = 1\n @convert(ulng, x.adr)\n 0 }",
            "cannot convert `adr(int)` to `ulng`",
        ),
        (
            "convert_int_to_struct",
            "type Point[x: int]\nfn main(): int { @convert(Point, 1)\n 0 }",
            "cannot convert `int` to `Point`",
        ),
        (
            "convert_neg_to_chr",
            "fn main(): int { @convert(chr, -1)\n 0 }",
            "cannot apply unary `-` to unsigned type `uint`",
        ),
        (
            "ref_to_convert_temp",
            "fn main(): int { let x: lng = 1\n ref r: int = @convert(int, x)\n 0 }",
            "cannot create reference to temporary value",
        ),
        // `@cast` errors.
        (
            "cast_non_type_first_arg",
            "fn main(): int { let x: int = 1\n @cast(1, x.adr)\n 0 }",
            "expected type",
        ),
        (
            "cast_ref_type_first_arg",
            "fn main(): int { let x: int = 1\n @cast(ref int, x.adr)\n 0 }",
            "cannot cast address to reference type `ref int`",
        ),
        (
            "cast_ref_type_second_arg",
            "fn main(): int { @cast(int, ref int)\n 0 }",
            "expected address expression, found reference type",
        ),
        (
            "cast_to_unit",
            "fn main(): int { let x: int = 1\n @cast([], x.adr)\n 0 }",
            "cannot cast address to zero-sized type `[]`",
        ),
        (
            "cast_to_empty_struct",
            "type Empty[]\nfn main(): int { let x: int = 1\n @cast(Empty, x.adr)\n 0 }",
            "cannot cast address to zero-sized type `Empty`",
        ),
        (
            "cast_non_address_int",
            "fn main(): int { @cast(int, 123)\n 0 }",
            "`@cast` requires an address, found `int`",
        ),
        (
            "cast_ref_without_adr",
            "fn main(): int { let x: byt = 1\n ref m: byt = x\n @cast(int, m)\n 0 }",
            "`@cast` requires an address, found `byt`",
        ),
        (
            "cast_ref_binding_type_mismatch",
            "fn main(): int { let x: byt = 1\n ref r: int = @cast(dbl, x.adr)\n 0 }",
            "expected `ref int`, found `ref dbl`",
        ),
        (
            "cast_adr_of_cast",
            "fn main(): int { let x: byt = 1\n @cast(int, x.adr).adr == null\n 0 }",
            "cannot access `.adr` on an address",
        ),
        (
            "cast_field_access",
            "type Point[x: int]\nfn main(): int { let b: byt = 0\n @cast(Point, b.adr).x }",
            "cannot access field `x` on type `adr(Point)`",
        ),
        (
            "size_adr_temp",
            "fn main(): int { @size(int).adr == null\n 0 }",
            "cannot take address of temporary value",
        ),
        (
            "parenthesized_cast_adr",
            "fn main(): int { let x: byt = 1\n (@cast(int, x.adr)).adr == null\n 0 }",
            "cannot access `.adr` on an address",
        ),
        (
            "parenthesized_ptr_arith_adr",
            "fn main(): int { let x: int = 1\n (x.adr + 1).adr == null\n 0 }",
            "cannot access `.adr` on an address",
        ),
        (
            "if_adr_adr",
            "fn main(): int { let x: int = 1\n (if true { x.adr } else { null }).adr == null\n 0 }",
            "cannot access `.adr` on an address",
        ),
        (
            "type_error_inside_adr_target_not_swallowed",
            "fn main(): int { (1 + true).adr == null\n 0 }",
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
fn checks_builtin_null_propagation_divergence_and_unevaluated_loop_break() {
    let typed = compile(
        "\
type Point [
    x: int
    y: int
]

// Unevaluated `break` inside `@size(...)` must NOT mark the infinite loop as breaking,
// so the infinite loop still has type `NEVER` and satisfies the `int` return type.
fn unevaluated_break_keeps_loop_diverging(): int {
    for {
        let s: ulng = @size({
            if false {
                break
            }
            1
        })
        s
    }
}

fn diverging_builtins(): int {
    if false {
        let a: int = @convert(int, @trap())
        ref b: Point = @cast(Point, @trap())
        let c: bln = { @trap() }.adr == b.adr
        if c { a + b.x } else { 0 }
    } else {
        0
    }
}

fn main(): int {
    let a: byt = 1
    let b: byt = 2
    // `@cast` infers `null` through blocks and pure-null `if`/`else` expressions.
    let n1: bln = @cast(Point, { null }) == null
    let n2: bln = @cast(Point, (null)) == null
    let n3: bln = @cast(Point, if n1 { null } else { null }) == null
    let n4: bln = @cast(Point, if n2 { null } else { a.adr }) != null

    // `ref` binding from parenthesized, block-wrapped, and conditional `@cast`.
    ref p1: Point = (@cast(Point, a.adr))
    ref p2: Point = { @cast(Point, b.adr) }
    ref p3: Point = if n3 { @cast(Point, a.adr) } else { @cast(Point, b.adr) }
    let ok: bln = n1 && n2 && n3 && n4 && p1.adr != null && p2.adr != null && p3.adr != null
    if ok { diverging_builtins() } else { 1 }
}
",
    )
    .unwrap();

    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );
}

#[test]
fn checks_stack_allocations() {
    compile(
        r#"
mod Geo {
    pub type Point[pub x: int, pub y: int]
}

mod Cell(T: Any) {
    pub type t[pub value: T]

    pub fn check(n: ulng): bln {
        @stack(T, n) == null
    }
}

type Holder[ref ptr: int]

fn take_int(ref p: int) {}

fn diverges(): int {
    @stack(int, @trap())
}

fn main(): int {
    let n: ulng = 16
    ref buf: int = @stack(int, n)
    ref elem: int = @stack(int, 16) + 2
    buf.adr = @stack(int, @size(int))
    take_int(@stack(int, n))
    let holder: Holder = Holder[@stack(int, n)]
    ref points: Geo.Point = @stack(Geo.Point, 4)
    ref bytes: byt = @cast(byt, @stack(Geo.Point, 4))
    ref cells: Cell(int).t = @stack(Cell(int).t, 2)
    let size: ulng = @size(@stack(int, n))
    let align: ulng = @align(@stack(Geo.Point, n))
    let empty: bln = @stack(int, n) == null
    Cell(int).check(n)
    0
}
"#,
    )
    .unwrap();
}

#[test]
fn rejects_invalid_stack_allocations() {
    for (body, expected) in [
        ("@stack()", "`@stack` expects 2 arguments, got 0"),
        ("@stack(int)", "`@stack` expects 2 arguments, got 1"),
        ("@stack(int, 1, 2)", "`@stack` expects 2 arguments, got 3"),
        (
            "@stack(ref int, 1)",
            "cannot stack-allocate reference type `ref int`",
        ),
        (
            "@stack([], 1)",
            "cannot stack-allocate zero-sized type `[]`",
        ),
        (
            "@stack(Empty, 1)",
            "cannot stack-allocate zero-sized type `Empty`",
        ),
        ("@stack(1, 1)", "expected type"),
        (
            "let n: int = 1\n @stack(int, n)",
            "expected `ulng`, found `int`",
        ),
        (
            "@stack(int, -1)",
            "cannot apply unary `-` to unsigned type `ulng`",
        ),
        (
            "@stack(int, ref int)",
            "expected count expression, found reference type",
        ),
        (
            "let x: int = @stack(int, 16)",
            "expected `int`, found `adr(int)`",
        ),
    ] {
        let err = check_err(&format!("type Empty[]\nfn main(): int {{ {body}\n 0 }}"));
        assert!(
            err.contains(expected),
            "`{body}`: expected `{expected}`, got {err}"
        );
    }
}

#[test]
fn checks_min_and_max_builtins_and_rejects_invalid_uses() {
    let typed = compile(
        r#"
mod Bounds(T: Any) {
    pub fn lo(): T { @min(T) }
    pub fn hi(): T { @max(T) }
}

fn main(): int {
    let b_lo: byt = @min(byt)
    let b_hi: byt = @max(byt)
    let s_lo: sht = @min(sht)
    let s_hi: sht = @max(sht)
    let us_lo: usht = @min(usht)
    let us_hi: usht = @max(usht)
    let i_lo: int = @min(int)
    let i_hi: int = @max(int)
    let ui_lo: uint = @min(uint)
    let ui_hi: uint = @max(uint)
    let l_lo: lng = @min(lng)
    let l_hi: lng = @max(lng)
    let ul_lo: ulng = @min(ulng)
    let ul_hi: ulng = @max(ulng)
    let f_lo: flt = @min(flt)
    let f_hi: flt = @max(flt)
    let d_lo: dbl = @min(dbl)
    let d_hi: dbl = @max(dbl)

    // Local variable shadowing a type name still resolves the type in `@min` / `@max`.
    let int: byt = 1
    let shadowed_lo: int = @min(int)
    let shadowed_hi: int = @max(int)

    let g_lo: sht = Bounds(sht).lo()
    let g_hi: dbl = Bounds(dbl).hi()

    if b_lo < b_hi
        && s_lo < s_hi
        && us_lo < us_hi
        && i_lo < i_hi
        && ui_lo < ui_hi
        && l_lo < l_hi
        && ul_lo < ul_hi
        && f_lo < f_hi
        && d_lo < d_hi
        && shadowed_lo < shadowed_hi
        && g_lo == s_lo
        && g_hi == d_hi
        && int == 1
    {
        0
    } else {
        1
    }
}
"#,
    )
    .unwrap();
    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );

    for (name, src, expected) in [
        (
            "min_zero_args",
            "fn main(): int { @min()\n 0 }",
            "`@min` expects 1 argument, got 0",
        ),
        (
            "max_zero_args",
            "fn main(): int { @max()\n 0 }",
            "`@max` expects 1 argument, got 0",
        ),
        (
            "min_two_args",
            "fn main(): int { @min(1, 2)\n 0 }",
            "`@min` expects 1 argument, got 2",
        ),
        (
            "max_two_args",
            "fn main(): int { @max(int, int)\n 0 }",
            "`@max` expects 1 argument, got 2",
        ),
        (
            "min_bln",
            "fn main(): int { @min(bln)\n 0 }",
            "`@min` requires a primitive numeric type, found `bln`",
        ),
        (
            "max_bln",
            "fn main(): int { @max(bln)\n 0 }",
            "`@max` requires a primitive numeric type, found `bln`",
        ),
        (
            "min_chr",
            "fn main(): int { @min(chr)\n 0 }",
            "`@min` requires a primitive numeric type, found `chr`",
        ),
        (
            "max_chr",
            "fn main(): int { @max(chr)\n 0 }",
            "`@max` requires a primitive numeric type, found `chr`",
        ),
        (
            "min_unit",
            "fn main(): int { @min([])\n 0 }",
            "`@min` requires a primitive numeric type, found `[]`",
        ),
        (
            "max_struct",
            "type Point [ x: int ]\nfn main(): int { @max(Point)\n 0 }",
            "`@max` requires a primitive numeric type, found `Point`",
        ),
        (
            "min_ref_type",
            "fn main(): int { @min(ref int)\n 0 }",
            "`@min` requires a primitive numeric type, found `ref int`",
        ),
        (
            "max_ref_type",
            "fn main(): int { @max(ref dbl)\n 0 }",
            "`@max` requires a primitive numeric type, found `ref dbl`",
        ),
        (
            "min_expr_literal",
            "fn main(): int { @min(1)\n 0 }",
            "expected type",
        ),
        (
            "max_local_var",
            "fn main(): int { let x: int = 1\n @max(x)\n 0 }",
            "unknown type `x`",
        ),
        (
            "min_type_mismatch",
            "fn main(): int { let x: ulng = @min(int)\n 0 }",
            "expected `ulng`, found `int`",
        ),
        (
            "max_param_module_non_numeric",
            "mod Bounds(T: Any) { pub fn hi(): T { @max(T) } }\nfn main(): int { Bounds(bln).hi()\n 0 }",
            "`@max` requires a primitive numeric type, found `bln`",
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
fn hash_builtin_accepts_integer_like_primitives_only() {
    compile(
        "
fn main(): int {
    let values: ulng = @hash(@convert(byt, 1)) + @hash(true) + @hash('x') + @hash(@convert(sht, -1))
        + @hash(@convert(usht, 1)) + @hash(-1) + @hash(@convert(uint, 1)) + @hash(@convert(lng, 1))
        + @hash(@max(ulng))
    if values == 0 { 1 } else { 0 }
}
",
    )
    .unwrap();

    for (name, src, expected) in [
        (
            "float",
            "fn main(): int { let h: ulng = @hash(1.5)\n 0 }",
            "cannot hash `dbl`: floating-point `==` is not an equivalence (NaN != NaN)",
        ),
        (
            "struct",
            "type P [v: int]\nfn main(): int { let h: ulng = @hash(P[1])\n 0 }",
            "cannot hash values of type `P`; implement `@Hash` on its module",
        ),
        (
            "arity",
            "fn main(): int { let h: ulng = @hash(1, 2)\n 0 }",
            "`@hash` expects 1 value argument, got 2",
        ),
        (
            "result_type",
            "fn main(): int { let h: int = @hash(1)\n 0 }",
            "expected `int`, found `ulng`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
