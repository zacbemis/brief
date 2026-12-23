use crate::harness::{
    compile_source_and_run, compile_source_expect_signal, compile_with_str_and_run,
};

#[test]
fn size_and_align_types_expressions_and_unevaluated_operands() {
    assert_eq!(
        compile_with_str_and_run(
            "builtins_size_and_align",
            "\
use std.Str

type Empty []
type S3 [ byt, byt, byt ]
type Padded [ a: byt, b: int, c: byt ]
type Aligned8 [ a: byt, b: lng ]

mod Geo {
    pub type Point [
        pub x: int
        pub y: int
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
    if @size([]) != 0 || @align([]) != 1 { ret 13 }

    // Reference types and struct layouts (empty, unpadded, padded, module-qualified).
    if @size(Str) != 16 || @align(Str) != 8 { ret 12 }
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
    if @size(1 + 2) != 4 || @size(1.5) != 8 || @size(Str.empty()) != 16 { ret 25 }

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
fn stack_allocates_static_buffers() {
    assert_eq!(
        compile_with_str_and_run(
            "stack_static",
            r#"
use std.Str

type Point[x: int, y: int]

fn fill(ref p: Point, x: int, y: int) {
    p = Point[x, y]
}

fn main(): int {
    ref ints: int = @stack(int, 3)
    ref bytes: byt = @stack(byt, 5)
    ref doubles: dbl = @stack(dbl, 2)
    ref points: Point = @stack(Point, 2)
    ref strings: Str = @stack(Str, 2)

    ref last_int: int = ints.adr + 2
    ref last_byte: byt = bytes.adr + 4
    ref last_double: dbl = doubles.adr + 1
    ref last_point: Point = points.adr + 1
    ref last_string: Str = strings.adr + 1

    ints = 12
    last_int = 42
    bytes = 3
    last_byte = 200
    doubles = 1.5
    last_double = 3.25
    fill(points, 1, 2)
    fill(last_point, 30, 40)
    strings = "first"
    last_string = "last"

    if ints != 12 || last_int != 42 || bytes != 3 || last_byte != 200 { ret 1 }
    if doubles != 1.5 || last_double != 3.25 { ret 2 }
    if points.x != 1 || points.y != 2 || last_point.x != 30 || last_point.y != 40 { ret 3 }
    if !strings.eq("first") || !last_string.eq("last") { ret 4 }
    if @stack(int, 0) != null { ret 5 }
    if @size(@stack(int, 16)) != 8 || @align(@stack(byt, 2147483632)) != 8 { ret 6 }
    0
}
"#,
        ),
        0
    );
}

#[test]
fn stack_allocates_dynamic_buffers_without_clobbering_locals() {
    assert_eq!(
        compile_source_and_run(
            "stack_dynamic",
            r#"
fn get_count(ref calls: int, n: ulng): ulng {
    calls += 1
    n
}

fn check(n: ulng): int {
    if n == 0 {
        ret if @stack(int, n) == null { 0 } else { 1 }
    }

    let calls: int = 0
    let sentinel: int = 99
    ref local: int = sentinel
    ref a: int = @stack(int, get_count(calls, n))
    a = 7
    ref b: dbl = @stack(dbl, n)
    b = 2.5
    ref c: byt = @stack(byt, n)
    c = 230

    ref a_last: int = a.adr + (n - 1)
    a_last = 11
    if a != 7 || a_last != 11 || b != 2.5 || c != 230 || local != 99 || calls != 1 { ret 2 }
    0
}

fn main(): int {
    check(0) + check(3)
}
"#,
        ),
        0
    );
}

#[test]
fn stack_allocates_parameterized_module_types() {
    assert_eq!(
        compile_source_and_run(
            "stack_parameterized",
            r#"
mod StackBuf(T: Any) {
    pub fn second(first: T, second: T): T {
        ref buf: T = @stack(T, 2)
        ref last: T = buf.adr + 1
        buf = first
        last = second
        last
    }
}

type Point[x: int, y: int]

fn main(): int {
    let i: int = StackBuf(int).second(1, 42)
    let p: Point = StackBuf(Point).second(Point[1, 2], Point[3, 4])
    if i == 42 && p.x == 3 && p.y == 4 { 0 } else { 1 }
}
"#,
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn stack_allocation_overflow_traps() {
    let trap_signal =
        compile_source_expect_signal("stack_trap_signal", "fn main(): int { @trap() }");
    for (name, src) in [
        (
            "stack_literal_overflow",
            "fn main(): int { @stack(byt, 2147483632)\n 0 }",
        ),
        (
            "stack_folded_overflow",
            "fn main(): int { @stack(byt, 2147483631 + 1)\n 0 }",
        ),
        (
            "stack_runtime_overflow",
            r#"
fn allocate(n: ulng): bln { @stack(int, n) == null }
fn main(): int { if allocate(18446744073709551615) { 1 } else { 0 } }
"#,
        ),
    ] {
        assert_eq!(
            compile_source_expect_signal(name, src),
            trap_signal,
            "{name}"
        );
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

#[test]
fn min_and_max_builtins_match_exact_primitive_bounds() {
    assert_eq!(
        compile_source_and_run(
            "min_max_bounds",
            "\
mod Bounds(T: Any) {
    pub fn lo(): T { @min(T) }
    pub fn hi(): T { @max(T) }
}

fn main(): int {
    // Integer bounds
    if @min(byt) != 0 || @max(byt) != 255 { ret 1 }
    if @min(sht) != -32768 || @max(sht) != 32767 { ret 2 }
    if @min(usht) != 0 || @max(usht) != 65535 { ret 3 }
    if @min(int) != -2147483648 || @max(int) != 2147483647 { ret 4 }
    if @min(uint) != 0 || @max(uint) != 4294967295 { ret 5 }
    if @min(lng) != -9223372036854775808 || @max(lng) != 9223372036854775807 { ret 6 }
    if @min(ulng) != 0 || @max(ulng) != 18446744073709551615 { ret 7 }

    // Floating-point bounds: verify sign, symmetry, and exact IEEE-754 bit patterns
    let f_min: flt = @min(flt)
    let f_max: flt = @max(flt)
    if !(f_min < 0.0) || !(f_max > 0.0) || -f_min != f_max { ret 8 }
    ref f_min_bits: uint = @cast(uint, f_min.adr)
    ref f_max_bits: uint = @cast(uint, f_max.adr)
    if f_min_bits != 4286578687 || f_max_bits != 2139095039 { ret 9 }

    let d_min: dbl = @min(dbl)
    let d_max: dbl = @max(dbl)
    if !(d_min < 0.0) || !(d_max > 0.0) || -d_min != d_max { ret 10 }
    ref d_min_bits: ulng = @cast(ulng, d_min.adr)
    ref d_max_bits: ulng = @cast(ulng, d_max.adr)
    if d_min_bits != 18442240474082181119 || d_max_bits != 9218868437227405311 { ret 11 }

    // Parameterized module usage
    if Bounds(sht).lo() != -32768 || Bounds(ulng).hi() != 18446744073709551615 { ret 12 }
    if Bounds(flt).lo() != f_min || Bounds(dbl).hi() != d_max { ret 13 }

    // Local shadowing a type name
    let int: byt = 5
    if @max(int) != 2147483647 || int != 5 { ret 14 }

    0
}
",
        ),
        0
    );
}

#[test]
fn hash_builtin_mixes_integer_bits() {
    // Expected values are MurmurHash3's fmix64 applied to the sign- or zero-extended input.
    assert_eq!(
        compile_source_and_run(
            "hash_builtin_values",
            "\
fn main(): int {
    if @hash(0) != 0 { ret 1 }
    if @hash(1) != 12994781566227106604 || @hash(true) != @hash(1) { ret 2 }
    if @hash(-1) != 7256831767414464289 || @hash(@convert(lng, -1)) != @hash(-1) { ret 3 }
    if @hash(@max(ulng)) != @hash(-1) { ret 4 }
    if @hash(@convert(byt, 255)) != 1297215527019907880 { ret 5 }
    if @hash('A') != @hash(@convert(uint, 65)) { ret 6 }
    0
}
",
        ),
        0
    );
}
