use crate::harness::{compile_source_and_run, compile_source_expect_signal};

#[test]
fn size_and_align_types_expressions_and_unevaluated_operands() {
    assert_eq!(
        compile_source_and_run(
            "builtins_size_and_align",
            "\
type Empty []
type S3 [ byt, byt, byt ]
type Padded [ a: byt, b: int, c: byt ]
type Aligned8 [ a: byt, b: lng ]

mod Geo {
    type Point [
        x: int
        y: int
    ]
}

fn side_bump(ref counter: int): lng {
    counter += 1
    123
}

fn main(): int {
    // Primitive sizes and alignments.
    if @size(byt) != 1 || @align(byt) != 1 { ret 1 }
    if @size(bln) != 1 || @align(bln) != 1 { ret 2 }
    if @size(sht) != 2 || @align(sht) != 2 { ret 3 }
    if @size(usht) != 2 || @align(usht) != 2 { ret 4 }
    if @size(int) != 4 || @align(int) != 4 { ret 5 }
    if @size(uint) != 4 || @align(uint) != 4 { ret 6 }
    if @size(flt) != 4 || @align(flt) != 4 { ret 7 }
    if @size(chr) != 4 || @align(chr) != 4 { ret 8 }
    if @size(lng) != 8 || @align(lng) != 8 { ret 9 }
    if @size(ulng) != 8 || @align(ulng) != 8 { ret 10 }
    if @size(dbl) != 8 || @align(dbl) != 8 { ret 11 }
    if @size(str) != 16 || @align(str) != 8 { ret 12 }
    if @size([]) != 0 || @align([]) != 1 { ret 13 }

    // Reference types and struct layouts (empty, unpadded, padded, module-qualified).
    if @size(ref byt) != 8 || @align(ref byt) != 8 { ret 14 }
    if @size(ref Geo.Point) != 8 || @align(ref Geo.Point) != 8 { ret 15 }
    if @size(Empty) != 0 || @align(Empty) != 1 { ret 16 }
    if @size(S3) != 3 || @align(S3) != 1 { ret 17 }
    if @size(Padded) != 12 || @align(Padded) != 4 { ret 18 }
    if @size(Aligned8) != 16 || @align(Aligned8) != 8 { ret 19 }
    if @size(Geo.Point) != 8 || @align(Geo.Point) != 4 { ret 20 }

    // Expressions: locals, ref locals (auto-deref), `.adr`, unnamed fields, literals.
    let p: Geo.Point = Geo.Point[10, 20]
    ref rp: Geo.Point = p
    let s3: S3 = S3[1, 2, 3]
    if @size(p) != 8 || @align(p) != 4 { ret 21 }
    if @size(rp) != 8 || @align(rp) != 4 { ret 22 }
    if @size(rp.adr) != 8 || @align(rp.adr) != 8 { ret 23 }
    if @size(p.x) != 4 || @size(s3.0) != 1 { ret 24 }
    if @size(1 + 2) != 4 || @size(1.5) != 8 || @size(\"abc\") != 16 { ret 25 }

    // Operands of `@size` / `@align` are strictly unevaluated (no side effects).
    let hits: int = 0
    let sz: ulng = @size(side_bump(hits))
    let al: ulng = @align({ hits += 10\n side_bump(hits) })
    if sz != 8 || al != 8 || hits != 0 { ret 26 }

    // Local variable shadowing a type name resolves as expression in `@size`.
    let int: lng = 42
    if @size(int) != 8 || @convert(int, int) != 42 { ret 27 }

    0
}
",
        ),
        0
    );
}

#[test]
fn convert_cast_heap_malloc_and_trap() {
    assert_eq!(
        compile_source_and_run(
            "builtins_convert_cast_and_heap",
            "\
type Point [
    x: int
    y: int
]

extern fn malloc(size: ulng): ref byt
extern fn free(ref memory: byt)

fn bump_point(ref p: Point, dx: int, dy: int) {
    p.x += dx
    p.y += dy
}

fn main(): int {
    // `@convert(T, x)` across integer, float, and `uint` <-> `chr` conversions.
    let b: byt = @convert(byt, 200)
    let l: lng = @convert(lng, b)
    let d: dbl = @convert(dbl, l) + 0.75
    let i: int = @convert(int, d)
    let ch: chr = @convert(chr, 65)
    let code: uint = @convert(uint, ch)
    if i != 200 || ch != 'A' || code != 65 { ret 1 }

    // Untaken `@trap()` branch does not trap and integrates with `if` typing.
    let safe: int = if i == 200 { 42 } else { @trap() }
    if false {
        @trap()
    }
    if safe != 42 { ret 2 }

    // Heap allocate an array of 3 `Point` structs via `malloc(@size(Point) * 3)` + `@cast`.
    ref raw: byt = malloc(@size(Point) * 3)
    if raw.adr == null {
        @trap()
    }

    ref p0: Point = @cast(Point, raw.adr)
    ref p1: Point = @cast(Point, raw.adr) + 1
    ref p2: Point = p0.adr + 2
    p0 = Point[1, 2]
    p1 = Point[10, 20]
    p2 = Point[100, 200]

    // Pass `@cast(...)` to a `ref` parameter and rebind a `ref` via `@cast`.
    bump_point(@cast(Point, raw.adr), 4, 3)
    ref cur: Point = null
    cur.adr = @cast(Point, raw.adr)
    let total: int = 0
    for 0..3 {
        total += cur.x + cur.y
        cur.adr += 1
    }
    // (5 + 5) + (10 + 20) + (100 + 200) = 340
    if total != 340 {
        free(raw)
        ret 3
    }

    // Cast `adr(Point)` back to `adr(byt)` to inspect raw byte layout & pass to `free`.
    ref first_byte: byt = @cast(byt, p0.adr)
    if first_byte != 5 {
        free(@cast(byt, p0.adr))
        ret 4
    }

    // Cast `null` and compare addresses.
    if @cast(Point, null) != null || @cast(Point, raw.adr) != p0.adr {
        free(@cast(byt, p0.adr))
        ret 5
    }

    free(@cast(byt, p0.adr))
    0
}
",
        ),
        0
    );

    // Direct `@trap()` and checked `@convert` out-of-range both terminate with a hardware trap signal.
    #[cfg(unix)]
    {
        for (name, src) in [
            ("direct_trap", "fn main(): int { @trap() }"),
            (
                "conditional_trap",
                "fn main(): int { let x: int = 0\n if x == 0 { @trap() }\n 0 }",
            ),
            (
                "convert_byt_overflow",
                "fn main(): int { let x: int = 256\n @convert(int, @convert(byt, x)) }",
            ),
            (
                "convert_chr_surrogate",
                "fn main(): int { let x: uint = 55296\n @convert(chr, x)\n 0 }",
            ),
            (
                "convert_chr_surrogate_high_end",
                "fn main(): int { let x: uint = 57343\n @convert(chr, x)\n 0 }",
            ),
            (
                "convert_chr_above_max_scalar",
                "fn main(): int { let x: uint = 1114112\n @convert(chr, x)\n 0 }",
            ),
        ] {
            let sig = compile_source_expect_signal(name, src);
            assert!(sig > 0, "expected signal for `{name}`, got {sig}");
        }
    }
}

#[test]
fn builtin_layout_short_circuit_and_boundary_edge_cases() {
    assert_eq!(
        compile_source_and_run(
            "builtins_edge_cases",
            "\
type Empty []
type AllZst [ Empty, [] ]
type TailPad [ a: lng, b: byt ]
type NestedPad [ x: byt, t: TailPad, y: byt ]

fn main(): int {
    // Trailing padding and all-ZST aggregate layouts.
    if @size(AllZst) != 0 || @align(AllZst) != 1 { ret 1 }
    if @size(TailPad) != 16 || @align(TailPad) != 8 { ret 2 }
    if @size(NestedPad) != 32 || @align(NestedPad) != 8 { ret 3 }

    // Short-circuit `&&` and `||` must NOT execute untaken `@trap()`.
    let sc1: bln = false && { @trap() }
    let sc2: bln = true || { @trap() }
    if sc1 || !sc2 { ret 4 }

    // `@convert` boundary values: `i32::MIN`, `u64::MAX`, valid `chr` edges around surrogates & max scalar.
    let i_min: int = @convert(int, -2147483648)
    let u_max: ulng = @convert(ulng, 18446744073709551615)
    let c_before_surr: chr = @convert(chr, 55295)
    let c_after_surr: chr = @convert(chr, 57344)
    let c_max: chr = @convert(chr, 1114111)
    if i_min != -2147483648 || u_max != 18446744073709551615 { ret 5 }
    if @convert(uint, c_before_surr) != 55295
        || @convert(uint, c_after_surr) != 57344
        || @convert(uint, c_max) != 1114111
    {
        ret 6
    }

    // Chained `@cast` round-trip and conditional/block-wrapped `@cast` ref bindings.
    let x: int = 123456
    let y: int = 654321
    ref r_round: int = @cast(int, @cast(byt, x.adr))
    if r_round != 123456 { ret 7 }
    ref r_cond: int = if r_round == 123456 { @cast(int, y.adr) } else { @cast(int, x.adr) }
    r_cond += 9
    if y != 654330 || x != 123456 { ret 8 }

    if @cast(int, { null }) != null || @cast(int, if sc2 { null } else { null }) != null {
        ret 9
    }

    0
}
",
        ),
        0
    );
}
