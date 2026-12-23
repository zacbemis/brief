use crate::harness::{compile_source_and_run, compile_with_str_and_run};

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
    @convert(int, e.id) + m.x + m.y + e.bounds.min.x + e.bounds.min.y + @convert(int, e.score) + 16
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
        compile_with_str_and_run(
            "struct_abi_small_odd_float_and_large",
            "\
use std.Str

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
    name: Str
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

    let alias_ok: bln = big.name.eq({
        big.name = \"updated\"
        \"brief\"
    })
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
        && big.name.eq(\"updated\")

    if !big_ok {
        ret 1
    }

    @convert(int, a.a) + @convert(int, b.a) + @convert(int, b.b) + @convert(int, b.c) + @convert(int, c.a) + @convert(int, c.b) + @convert(int, d.x + d.y) + e.a + @convert(int, e.b) + 15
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

#[test]
fn unnamed_record_fields_nested_refs_mixed_and_modules() {
    assert_eq!(
        compile_source_and_run(
            "unnamed_record_fields",
            "\
type Pair [
    int
    int
]

type Deep [
    Pair
    Pair
]

type TripleDeep [
    Deep
    int
]

type Mixed [
    tag: int
    int
    ref int
]

type RefPair [
    ref int
    ref int
]

type Node [
    int
    ref Node
]

mod TupleMod {
    pub type t [
        pub int
        pub Pair
    ]

    pub fn make(a: int, b: int, c: int): t {
        t[a, Pair[b, c]]
    }

    pub fn pick(ref a: t, ref b: t): ref t {
        if a.0 >= b.0 { a } else { b }
    }
}

extern fn memcpy(ref dst: Pair, ref src: Pair, n: ulng): ref Pair

fn bump(ref x: int) {
    x += 5
}

fn first_ref(ref p: Pair): ref int {
    p.0
}

fn main(): int {
    // 1. Basic unnamed record from examples/base.brf.
    let p: Pair = Pair[10, 20]
    if p.0 + p.1 != 30 { ret 1 }

    // 2. Chained positional access (2-deep `d.0.1` and 3-deep `t.0.1.0`) and mutation.
    let d: Deep = Deep[Pair[1, 2], Pair[3, 4]]
    let td: TripleDeep = TripleDeep[d, 5]
    if d.0.0 + d.0.1 + d.1.0 + d.1.1 != 10 { ret 2 }
    if td.0.0.1 + td.0.1.0 + td.1 != 10 { ret 3 }
    td.0.1.0 = 30
    td.0.0.1 += 8
    if td.0.1.0 != 30 || td.0.0.1 != 10 { ret 4 }

    // 3. Passing & returning `ref` to unnamed fields, unary precedence, temporary access, range loop.
    bump(p.0)
    first_ref(p) += 1
    if p.0 != 16 || -p.0 != -16 || Pair[7, 9].1 != 9 { ret 5 }

    let range_sum: int = 0
    let bounds: Pair = Pair[1, 5]
    for i: int in bounds.0..bounds.1 {
        range_sum += i
    }
    if range_sum != 10 { ret 6 }

    // 4. Unnamed `ref` fields: read, write, `.adr`, and rebinding.
    let a: int = 100
    let b: int = 200
    let rp: RefPair = RefPair[a, b]
    rp.0 += 7
    rp.1 += 3
    if a != 107 || b != 203 || rp.0.adr != a.adr { ret 7 }
    rp.0.adr = b.adr
    rp.0 += 10
    if b != 213 || a != 107 { ret 8 }

    // 5. Mixed named + unnamed record fields.
    let m: Mixed = Mixed[10, 20, a]
    m.1 += 5
    m.2 += 3
    if m.tag != 10 || m.1 != 25 || a != 110 { ret 9 }

    // 6. Recursive unnamed `ref` record (linked list).
    let n2: Node = Node[12, null]
    let n1: Node = Node[30, n2]
    if n1.0 + n1.1.0 != 42 { ret 10 }

    // 7. Module-qualified unnamed record & `ref`-returning call assignment target.
    let w1: TupleMod.t = TupleMod.make(5, 6, 7)
    let w2: TupleMod.t = TupleMod.make(2, 3, 4)
    TupleMod.pick(w1, w2).1.0 += 10
    if w1.1.0 != 16 || w2.1.0 != 3 { ret 11 }

    // 8. Extern FFI with `ref Pair`.
    let src: Pair = Pair[40, 2]
    let dst: Pair = Pair[0, 0]
    memcpy(dst, src, 8)
    if dst.0 + dst.1 != 42 { ret 12 }

    0
}
",
        ),
        0
    );
}

#[test]
fn unnamed_field_deep_chains_ranges_temporaries_and_zst() {
    assert_eq!(
        compile_source_and_run(
            "unnamed_field_edge_cases",
            "\
type Empty []
type L4 [ int, int, int, int ]
type L3 [ int, int, L4 ]
type L2 [ int, L3 ]
type L1 [ L2 ]
type NamedWrap [ inner: L2 ]
type ZstTuple [ [], int, Empty, byt ]
type Link [ int, ref Link ]

fn make_pair(a: int, b: int): L4 {
    L4[a, b, a + b, b - a]
}

fn main(): int {
    // 4-level chained positional access (`p.0.1.2.3`) and mutation.
    let deep: L1 = L1[L2[1, L3[2, 3, L4[10, 20, 30, 40]]]]
    if deep.0.1.2.3 != 40 { ret 1 }
    deep.0.1.2.3 += 2
    if deep.0.1.2.3 != 42 { ret 2 }

    // Mixed named -> chained positional access (`w.inner.1.2.0`).
    let nw: NamedWrap = NamedWrap[L2[5, L3[6, 7, L4[11, 22, 33, 44]]]]
    if nw.inner.1.2.0 != 11 { ret 3 }

    // Positional field access directly before `..` and `..=` range operators.
    let bounds: L4 = L4[1, 5, 2, 4]
    let sum: int = 0
    for i: int in bounds.0..bounds.1 {
        sum += i
    }
    // 1 + 2 + 3 + 4 = 10
    if sum != 10 { ret 4 }
    let hits: int = 0
    for bounds.2..=bounds.3 {
        hits += 1
    }
    // 2, 3, 4 -> 3 iterations
    if hits != 3 { ret 5 }

    // Positional access on temporary struct literal and function call return.
    if L4[7, 8, 9, 10].2 != 9 || make_pair(3, 9).3 != 6 { ret 6 }

    // 3-node unnamed `ref` linked list (`n1.1.1.0` lexes `1.1` then `.0`) and rebinding.
    let n3: Link = Link[20, null]
    let n2: Link = Link[12, n3]
    let n1: Link = Link[10, n2]
    if n1.0 + n1.1.0 + n1.1.1.0 != 42 { ret 7 }
    n1.1.adr = n3.adr
    if n1.1.0 != 20 { ret 8 }

    // Zero-sized unnamed fields can be read and assigned without corrupting adjacent fields.
    let z: ZstTuple = ZstTuple[[], 100, Empty[], 7]
    let u: [] = z.0
    let e: Empty = z.2
    z.0 = u
    z.2 = e
    if z.1 != 100 || z.3 != 7 { ret 9 }

    0
}
",
        ),
        0
    );
}

#[test]
fn const_fields_runtime_behavior() {
    assert_eq!(
        compile_source_and_run(
            "const_fields_runtime",
            "\
use std.Arr
use std.Str
use std.Vec

mod Account {
    pub type Account [
        pub const id: int
        pub const owner: Str
        pub balance: lng
    ]

    pub fn new(id: int, owner: Str, balance: lng): Account {
        Account[id, owner, balance]
    }

    pub fn deposit(ref self: Account, amount: lng) {
        self.balance += amount
    }
}

type Pair [
    const int
    int
]

type Node [
    const value: int
    const ref next: Node
]

mod Box(T: Any) {
    pub type Box [
        pub const value: T
    ]

    pub fn new(v: T): Box { Box[v] }
    pub fn get(self: Box): T { self.value }
}

fn main(): int {
    // 1. Named `const` fields alongside mutable fields + `Str` by-value methods on `const` field.
    let acc: Account = Account.new(7, \"Ada\", 100)
    acc.deposit(50)
    if acc.id != 7 || acc.owner != \"Ada\" || acc.owner.len() != 3 || acc.balance != 150 { ret 1 }

    // 2. Reassigning a `let` variable holding a struct with `const` fields initializes a new value.
    acc = Account.new(8, \"Grace\", 200)
    if acc.id != 8 || acc.owner != \"Grace\" || acc.balance != 200 { ret 2 }

    // 3. Storing structs with `const` fields in `Arr` and `Vec`.
    let arr: Arr(Pair) = [Pair[10, 1], Pair[20, 2]]
    arr.0.1 += 5
    if arr.0.0 != 10 || arr.0.1 != 6 || arr.1.0 != 20 { ret 3 }

    let vec: Vec(Account) = Vec(Account).new()
    vec.add(Account.new(1, \"A\", 10))
    vec.add(Account.new(2, \"B\", 20))
    vec.1.deposit(30)
    let vec_ok: bln = vec.0.id == 1 && vec.1.id == 2 && vec.1.balance == 50
    vec.free()
    if !vec_ok { ret 4 }

    // 4. `const ref` fields and parameterized module `const` fields.
    let n2: Node = Node[30, null]
    let n1: Node = Node[12, n2]
    if n1.next.adr == null || n2.next.adr != null || n1.value + n1.next.value != 42 { ret 5 }

    let boxed: Box(Pair) = Box(Pair).new(Pair[9, 4])
    let copy: Pair = boxed.get()
    copy.1 = 99
    if boxed.value.0 != 9 || boxed.value.1 != 4 || copy.1 != 99 { ret 6 }

    0
}
",
        ),
        0
    );
}
