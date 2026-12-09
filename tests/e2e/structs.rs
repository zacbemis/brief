use crate::harness::compile_source_and_run;

#[test]
fn base_examples_construct_pass_return_and_access_fields() {
    assert_eq!(
        compile_source_and_run(
            "struct_base_point_multiline_and_inline",
            "\
type Point [
    x: int
    y: int
]

fn new(x: int, y: int): Point {
    Point[x, y]
}

fn sum(self: Point): int {
    self.x + self.y
}

fn main(): int {
    let p: Point = new(20, 22)
    sum(p)
}
",
        ),
        42
    );

    // Inline comma-separated type decl, newline-separated constructor with unary `-`, and forward refs.
    assert_eq!(
        compile_source_and_run(
            "struct_inline_decl_and_newline_ctor_neg",
            "\
fn make(): Pair {
    Pair[
        50
        -8
    ]
}

fn main(): int {
    let p: Pair = make()
    p.a + p.b
}

type Pair[a: int, b: int]
",
        ),
        42
    );
}

#[test]
fn value_semantics_copy_mutation_and_aliasing() {
    // Mutating a parameter or a copied local must not affect the caller's or source struct.
    assert_eq!(
        compile_source_and_run(
            "struct_value_semantics_no_shared_mutation",
            "\
type Point[x: int, y: int]

fn mutate_copy(p: Point): int {
    p.x = 100
    p.y = 200
    p.x + p.y
}

fn main(): int {
    let a: Point = Point[10, 12]
    let b: Point = a
    b.x = 99
    let ignored: int = mutate_copy(a)
    let c: Point = Point[10, 10]
    a.x + a.y + c.x + c.y + (if ignored == 300 && b.x == 99 && b.y == 12 { 0 } else { 100 })
}
",
        ),
        42
    );

    // Self-swap `p = Point[p.y, p.x]`, self-assign `p = p`, and argument mutation aliasing.
    assert_eq!(
        compile_source_and_run(
            "struct_self_swap_and_arg_aliasing",
            "\
type Point[x: int, y: int]
type Rect[tl: Point, br: Point]

fn take_two(a: Point, b: Point): int {
    a.x * 10 + b.x
}

fn main(): int {
    let p: Point = Point[3, 7]
    p = Point[p.y, p.x]
    p = p
    let alias1: int = take_two(p, {
        p.x = 2
        p
    })

    let r: Rect = Rect[Point[1, 2], Point[4, 5]]
    r = Rect[r.br, r.tl]
    r.tl = r.tl
    let alias2: int = take_two(r.tl, {
        r.tl.x = 6
        r.tl
    })

    if alias1 == 72 && alias2 == 46 && r.tl.x == 6 && r.br.x == 1 && p.x == 2 && p.y == 3 {
        42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn nested_structs_field_mutation_and_compound_assignment() {
    assert_eq!(
        compile_source_and_run(
            "struct_nested_three_levels_and_compound_ops",
            "\
type Vec2[x: int, y: int]
type Bounds[min: Vec2, max: Vec2]
type Entity[id: byt, bounds: Bounds, score: dbl]

fn get_max(b: Bounds): Vec2 {
    b.max
}

fn main(): int {
    let e: Entity = Entity[250, Bounds[Vec2[2, 3], Vec2[10, 20]], 1.5]
    e.id += 10
    e.bounds.min.x += 3
    e.bounds.min.y *= 2
    e.bounds.max.x -= 4
    e.bounds.max.y /= 2
    e.bounds.max.y %= 7
    e.score += 2.5

    let m: Vec2 = get_max(e.bounds)
    e.bounds.min = e.bounds.max
    int(e.id) + m.x + m.y + e.bounds.min.x + e.bounds.min.y + int(e.score) + 16
}
",
        ),
        42
    );
}

#[test]
fn all_primitive_fields_padding_and_abi_sizes() {
    // Small structs (1, 3, 4, 8, 16 bytes) and large structs (>16 bytes) passed & returned by value.
    assert_eq!(
        compile_source_and_run(
            "struct_abi_small_odd_float_and_large",
            "\
type S1[a: byt]
type S3[a: byt, b: byt, c: byt]
type SBH[a: byt, b: sht]
type SFloat2[x: flt, y: flt]
type SMixed16[a: int, b: dbl]
type SBig[
    b: byt
    ok: bln
    s: sht
    us: usht
    i: int
    u: uint
    l: lng
    ul: ulng
    f: flt
    d: dbl
    c: chr
    name: str
]

fn fwd1(v: S1): S1 { v }
fn fwd3(v: S3): S3 { v }
fn fwdbh(v: SBH): SBH { v }
fn fwdf2(v: SFloat2): SFloat2 { v }
fn fwdm16(v: SMixed16): SMixed16 { v }
fn fwdbig(v: SBig): SBig { v }

fn main(): int {
    let a: S1 = fwd1(S1[5])
    let b: S3 = fwd3(S3[1, 2, 3])
    let c: SBH = fwdbh(SBH[4, -2])
    let d: SFloat2 = fwdf2(SFloat2[1.5, 2.5])
    let e: SMixed16 = fwdm16(SMixed16[7, 3.0])
    let big: SBig = fwdbig(SBig[
        2
        true
        -3
        4
        5
        6
        -7
        8
        1.5
        2.5
        'A'
        \"brief\"
    ])

    let alias_ok: bln = big.name == {
        big.name = \"updated\"
        \"brief\"
    }
    let big_ok: bln = big.b == 2
        && big.ok
        && big.s == -3
        && big.us == 4
        && big.i == 5
        && big.u == 6
        && big.l == -7
        && big.ul == 8
        && big.f == 1.5
        && big.d == 2.5
        && big.c == 'A'
        && alias_ok
        && big.name == \"updated\"

    if !big_ok {
        ret 1
    }

    int(a.a) + int(b.a) + int(b.b) + int(b.c) + int(c.a) + int(c.b) + int(d.x + d.y) + e.a + int(e.b) + 15
}
",
        ),
        42
    );
}

#[test]
fn structs_with_control_flow_recursion_and_zero_sized_types() {
    // Recursion returning structs, if/else producing structs, loops over struct fields,
    // diverging constructor args, and zero-sized structs/fields preserving side effects.
    assert_eq!(
        compile_source_and_run(
            "struct_control_flow_recursion_and_zst",
            "\
type Pair[a: int, b: int]
type Empty[]
type HasUnit[x: int, u: [], e: Empty, y: int]

fn fib_pair(n: int): Pair {
    if n == 0 {
        Pair[0, 1]
    } else {
        let prev: Pair = fib_pair(n - 1)
        Pair[prev.b, prev.a + prev.b]
    }
}

fn take_empty(e: Empty, x: int): Empty {
    e
}

fn diverge_in_ctor(): int {
    let p: Pair = Pair[{ ret 10 }, { ret 99 }]
    p.a
}

fn main(): int {
    let f: Pair = fib_pair(6)

    let chosen: int = (if f.a < f.b { Pair[f.a, f.b] } else { Pair[0, 0] }).b

    let bounds: Pair = Pair[1, 5]
    let sum: int = 0
    for i: int in bounds.a..bounds.b {
        sum += i
    }

    let side: int = 0
    let h: HasUnit = HasUnit[
        1
        {
            side += 5
            []
        }
        take_empty(Empty[], {
            side += 4
            0
        })
        2
    ]
    let u: Empty = {
        side += 1
        h
    }.e

    chosen + sum + side + diverge_in_ctor() - (h.y - h.x)
}
",
        ),
        42
    );
}
