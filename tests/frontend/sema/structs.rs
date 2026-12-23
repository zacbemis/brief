use brief::check_source as compile;
use brief::types::TypeId;

use super::check_err;

#[test]
fn checks_struct_layouts_forward_refs_and_errors() {
    let typed = compile(
        "\
type Rect[tl: Point, br: Point]
type Point[x: int, y: int]
type Padded[a: byt, b: int, c: byt]
type Aligned[a: byt, b: sht, c: lng, d: byt]
type Empty[]
type WrapUnit[u: []]
type HasUnit[a: int, u: [], b: int]
mod Str { pub type Str [ pub ref data: byt, pub length: ulng ] }
type WithStr[flag: bln, name: Str, count: int]

fn main(): int {
    let p: Point = Point[1, 2]
    let r: Rect = Rect[p, Point[3, 4]]
    r.tl.x + r.br.y
}
",
    )
    .unwrap();

    let find_struct = |name: &str| {
        typed
            .types
            .struct_order()
            .iter()
            .map(|&id| typed.types.get(id).as_struct().unwrap())
            .find(|st| st.name == name)
            .unwrap()
    };

    let point = find_struct("Point");
    assert_eq!((point.size, point.align), (8, 4));
    assert_eq!(
        point.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 4]
    );

    let rect = find_struct("Rect");
    assert_eq!((rect.size, rect.align), (16, 4));
    assert_eq!(
        rect.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 8]
    );

    let padded = find_struct("Padded");
    assert_eq!((padded.size, padded.align), (12, 4));
    assert_eq!(
        padded.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 4, 8]
    );

    let aligned = find_struct("Aligned");
    assert_eq!((aligned.size, aligned.align), (24, 8));
    assert_eq!(
        aligned.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 2, 8, 16]
    );

    assert_eq!(
        (find_struct("Empty").size, find_struct("Empty").align),
        (0, 1)
    );
    assert_eq!(
        (find_struct("WrapUnit").size, find_struct("WrapUnit").align),
        (0, 1)
    );

    let has_unit = find_struct("HasUnit");
    assert_eq!((has_unit.size, has_unit.align), (8, 4));
    assert_eq!(
        has_unit.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 4, 4]
    );

    let with_str = find_struct("WithStr");
    assert_eq!((with_str.size, with_str.align), (32, 8));
    assert_eq!(
        with_str.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 8, 24]
    );

    // Point must appear before Rect in topological struct_order.
    let order_names: Vec<&str> = typed
        .types
        .struct_order()
        .iter()
        .map(|&id| typed.types.get(id).as_struct().unwrap().name.as_str())
        .collect();
    let point_pos = order_names.iter().position(|&n| n == "Point").unwrap();
    let rect_pos = order_names.iter().position(|&n| n == "Rect").unwrap();
    assert!(point_pos < rect_pos, "order: {order_names:?}");

    for (name, src, expected) in [
        (
            "duplicate_type",
            "type P[x: int]\ntype P[y: int]\nfn main(): int { 0 }",
            "duplicate type `P`",
        ),
        (
            "primitive_type_name",
            "type int[x: int]\nfn main(): int { 0 }",
            "cannot define type with primitive type name `int`",
        ),
        (
            "fn_named_like_struct",
            "type Point[x: int]\nfn Point(): int { 0 }\nfn main(): int { 0 }",
            "cannot define function with type name `Point`",
        ),
        (
            "duplicate_field",
            "type Point[x: int, x: int]\nfn main(): int { 0 }",
            "duplicate field `x` in type `Point`",
        ),
        (
            "unknown_field_type",
            "type Point[x: Missing]\nfn main(): int { 0 }",
            "unknown type `Missing`",
        ),
        (
            "direct_recursive_struct",
            "type Node[val: int, next: Node]\nfn main(): int { 0 }",
            "recursive type `Node` has infinite size",
        ),
        (
            "mutual_recursive_struct",
            "type A[b: B]\ntype B[a: A]\nfn main(): int { 0 }",
            "recursive type `A` has infinite size",
        ),
        (
            "call_struct_with_parens",
            "type Point[x: int, y: int]\nfn main(): int { let p: Point = Point(1, 2)\n p.x }",
            "cannot call type `Point` as a function; use `Point[...]` to construct it",
        ),
        (
            "construct_primitive_with_brackets",
            "fn main(): int { int[1] }",
            "cannot construct primitive type `int` with `[...]`",
        ),
        (
            "construct_unknown_type",
            "fn main(): int { Nope[1]\n 0 }",
            "unknown type `Nope`",
        ),
        (
            "wrong_field_count_few",
            "type Point[x: int, y: int]\nfn main(): int { let p: Point = Point[1]\n p.x }",
            "type `Point` expects 2 field(s), got 1",
        ),
        (
            "wrong_field_count_many",
            "type Point[x: int, y: int]\nfn main(): int { let p: Point = Point[1, 2, 3]\n p.x }",
            "type `Point` expects 2 field(s), got 3",
        ),
        (
            "field_arg_type_mismatch",
            "type Point[x: int, y: int]\nfn main(): int { let p: Point = Point[1, true]\n p.x }",
            "expected `int`, found `bln`",
        ),
        (
            "field_int_out_of_range",
            "type Small[x: byt]\nfn main(): int { let s: Small = Small[256]\n 0 }",
            "out of range for `byt`",
        ),
        (
            "field_access_missing",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n p.z }",
            "no field `z` on type `Point`",
        ),
        (
            "field_access_on_primitive",
            "fn main(): int { let x: int = 1\n x.y }",
            "cannot access field `y` on type `int`",
        ),
        (
            "field_assign_missing",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n p.z = 2\n 0 }",
            "no field `z` on type `Point`",
        ),
        (
            "field_assign_on_primitive",
            "fn main(): int { let x: int = 1\n x.y = 2\n 0 }",
            "cannot access field `y` on type `int`",
        ),
        (
            "field_assign_type_mismatch",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n p.x = true\n 0 }",
            "expected `int`, found `bln`",
        ),
        (
            "compound_assign_on_struct_field",
            "type Point[x: int]\ntype Box[p: Point]\nfn main(): int { let b: Box = Box[Point[1]]\n b.p += Point[1]\n 0 }",
            "expected numeric type, found `Point`",
        ),
        (
            "struct_eq_rejected",
            "type Point[x: int]\nfn main(): int { let a: Point = Point[1]\n let b: Point = Point[1]\n if a == b { 1 } else { 0 } }",
            "cannot compare values of type `Point`",
        ),
        (
            "struct_ne_with_never_rejected",
            "type Point[x: int]\nfn main(): int { let a: Point = Point[1]\n if { ret 0 } != a { 1 } else { 0 } }",
            "cannot compare values of type `Point`",
        ),
        (
            "struct_lt_rejected",
            "type Point[x: int]\nfn main(): int { let a: Point = Point[1]\n if a < a { 1 } else { 0 } }",
            "cannot order values of type `Point`",
        ),
        (
            "struct_add_rejected",
            "type Point[x: int]\nfn main(): int { let a: Point = Point[1]\n let b: Point = a + a\n 0 }",
            "expected numeric type, found `Point`",
        ),
        (
            "struct_cast_rejected",
            "type Point[x: int]\nfn main(): int { let a: Point = Point[1]\n @convert(int, a) }",
            "cannot convert `Point` to `int`",
        ),
        (
            "main_returns_struct",
            "type Point[x: int]\nfn main(): Point { Point[1] }",
            "`main` function must return `int`, got `Point`",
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
fn checks_unnamed_record_fields_and_mixed_records() {
    let typed = compile(
        "\
type Pair [
    int
    int
]

type Nested [
    Pair
    ref Pair
]

type Mixed [
    tag: int
    int
    ref int
]

type ZstTuple [
    []
    int
]

type Node [
    int
    ref Node
]

mod Wrap {
    pub type t [
        pub int
        pub Pair
    ]

    pub fn make(a: int, b: int): t {
        t[a, Pair[b, b + 1]]
    }
}

extern fn inspect(ref p: Pair): int

fn main(): int {
    let p: Pair = Pair[10, 20]
    let n: Nested = Nested[p, p]
    let m: Mixed = Mixed[1, 2, p.0]
    let z: ZstTuple = ZstTuple[[], 3]
    let tail: Node = Node[4, null]
    let head: Node = Node[5, tail]
    let w: Wrap.t = Wrap.make(6, 7)

    p.0 = 11
    n.0.1 += 1
    n.1.0 += 2
    m.1 = 22
    m.2 += 3
    m.2.adr = p.1.adr
    ref r: int = p.0
    let same: bln = p.0.adr == r.adr
    let u: [] = z.0
    u
    if same {
        p.0 + p.1 + n.0.0 + n.1.1 + m.tag + m.1 + m.2 + z.1 + head.0 + head.1.0 + w.0 + w.1.1 + inspect(p)
    } else {
        0
    }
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
fn rejects_invalid_unnamed_record_fields_and_positional_access() {
    for (name, src, expected) in [
        (
            "out_of_bounds_index",
            "type Pair[int, int]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.2 }",
            "no field `2` on type `Pair`",
        ),
        (
            "huge_index_out_of_bounds",
            "type Pair[int, int]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.18446744073709551615 }",
            "no field `18446744073709551615` on type `Pair`",
        ),
        (
            "empty_struct_index_zero",
            "type Empty[]\nfn main(): int { let e: Empty = Empty[]\n e.0\n 0 }",
            "no field `0` on type `Empty`",
        ),
        (
            "named_field_accessed_by_index",
            "type Point[x: int, y: int]\nfn main(): int { let p: Point = Point[1, 2]\n p.0 }",
            "field `0` on type `Point` is named `x`; access it by name",
        ),
        (
            "mixed_named_field_accessed_by_index",
            "type Mixed[int, y: int]\nfn main(): int { let m: Mixed = Mixed[1, 2]\n m.1 }",
            "field `1` on type `Mixed` is named `y`; access it by name",
        ),
        (
            "unnamed_field_accessed_by_name",
            "type Pair[int, int]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.x }",
            "no field `x` on type `Pair`",
        ),
        (
            "positional_access_on_primitive",
            "fn main(): int { let x: int = 1\n x.0 }",
            "cannot access field `0` on type `int`",
        ),
        (
            "dot_after_float_exponent_sema",
            "fn main(): int { 1e2.3\n 0 }",
            "cannot access field `3` on type `dbl`",
        ),
        (
            "positional_access_on_adr",
            "type Pair[int, int]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.adr.0 }",
            "cannot access field `0` on type `adr(Pair)`",
        ),
        (
            "positional_assign_through_adr",
            "type Pair[int, int]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.adr.0 = 5\n 0 }",
            "cannot access field on an address",
        ),
        (
            "positional_access_on_module",
            "mod A {}\nfn main(): int { A.0\n 0 }",
            "cannot use module `A` as a value",
        ),
        (
            "rebind_adr_of_non_ref_unnamed_field",
            "type Pair[int, int]\nfn main(): int { let x: int = 1\n let p: Pair = Pair[1, 2]\n p.0.adr = x.adr\n 0 }",
            "cannot assign to address of non-reference field `0`",
        ),
        (
            "ref_unnamed_zero_sized_field",
            "type Bad[ref []]\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "adr_of_unnamed_zero_sized_field",
            "type Z[[]]\nfn main(): int { let z: Z = Z[[]]\n z.0.adr == null\n 0 }",
            "cannot take address of zero-sized type `[]`",
        ),
        (
            "recursive_unnamed_value_cycle",
            "type Bad[Bad]\nfn main(): int { 0 }",
            "recursive type `Bad` has infinite size",
        ),
        (
            "unnamed_field_assign_type_mismatch",
            "type Pair[int, bln]\nfn main(): int { let p: Pair = Pair[1, true]\n p.1 = 5\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "extern_unnamed_record_by_value",
            "type Pair[int, int]\nextern fn bad(p: Pair): int\nfn main(): int { 0 }",
            "record type `Pair` cannot be passed by value in `extern` function signatures; use `ref Pair` instead",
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
fn checks_const_fields_and_rejects_modifications_and_mutable_borrows() {
    let typed = compile(
        "\
type Inner [
    a: int
    const b: int
]

type Point [
    const x: int
    y: int
]

type Pair [
    const int
    int
]

type Holder [
    ref target: int
]

type Outer [
    const inner: Inner
    const holder: Holder
    pt: Point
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

fn read_point(ref p: Point): int {
    p.x + p.y
}

fn read_inner(inner: Inner): int {
    inner.a + inner.b
}

fn main(): int {
    let p: Point = Point[10, 20]
    p.y = 25
    let sum: int = read_point(p)
    // Whole-value reassignment of a mutable `let` variable is allowed.
    p = Point[1, 2]

    let pair: Pair = Pair[3, 4]
    pair.1 = 5

    let x: int = 7
    let o: Outer = Outer[Inner[1, 2], Holder[x], Point[8, 9]]
    o.pt.y = 11
    o.pt = Point[12, 13]
    // Copying a `const` struct field by value produces an independent mutable local.
    let copy: Inner = o.inner
    copy.a = 99
    // Reading through a `ref` inside a `const` struct field, or mutating the external target, is allowed.
    let same: bln = o.holder.target.adr == x.adr
    ref rx: int = o.holder.target
    o.holder.target = 8

    let n2: Node = Node[2, null]
    let n1: Node = Node[1, n2]
    let has_next: bln = n1.next.adr != null

    let b: Box(int) = Box(int).new(42)
    let sz: ulng = @size(p.x)
    if same && has_next && sz > 0 {
        sum + pair.0 + pair.1 + read_inner(o.inner) + rx + n1.value + n1.next.value + b.get()
    } else {
        0
    }
}
",
    )
    .unwrap();
    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );

    for (name, src, expected) in [
        (
            "assign_const_named_field",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n p.x = 3\n 0 }",
            "cannot modify `const` field `x` of `Point`",
        ),
        (
            "compound_assign_const_named_field",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n p.x += 1\n 0 }",
            "cannot modify `const` field `x` of `Point`",
        ),
        (
            "assign_const_positional_field",
            "type Pair [ const int, int ]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.0 = 3\n 0 }",
            "cannot modify `const` field `0` of `Pair`",
        ),
        (
            "compound_assign_const_positional_field",
            "type Pair [ const int, int ]\nfn main(): int { let p: Pair = Pair[1, 2]\n p.0 += 1\n 0 }",
            "cannot modify `const` field `0` of `Pair`",
        ),
        (
            "assign_const_field_grouped",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n ((p).x) = 3\n 0 }",
            "cannot modify `const` field `x` of `Point`",
        ),
        (
            "assign_const_field_through_ref_local",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n ref r: Point = p\n r.x = 3\n 0 }",
            "cannot modify `const` field `x` of `Point`",
        ),
        (
            "assign_const_field_through_ref_param",
            "type Point [ const x: int, y: int ]\nfn bad(ref p: Point) { p.x = 3 }\nfn main(): int { 0 }",
            "cannot modify `const` field `x` of `Point`",
        ),
        (
            "assign_const_field_through_ref_return",
            "type Point [ const x: int, y: int ]\nfn get(ref p: Point): ref Point { p }\nfn main(): int { let p: Point = Point[1, 2]\n get(p).x = 3\n 0 }",
            "cannot modify `const` field `x` of `Point`",
        ),
        (
            "assign_nested_mutable_field_in_const_struct_field",
            "type Inner [ a: int ]\ntype Outer [ const inner: Inner ]\nfn main(): int { let o: Outer = Outer[Inner[1]]\n o.inner.a = 2\n 0 }",
            "cannot modify `const` field `inner` of `Outer`",
        ),
        (
            "rebind_nested_ref_in_const_struct_field",
            "type Holder [ ref ptr: int ]\ntype Outer [ const h: Holder ]\nfn main(): int { let x: int = 1\n let y: int = 2\n let o: Outer = Outer[Holder[x]]\n o.h.ptr.adr = y.adr\n 0 }",
            "cannot modify `const` field `h` of `Outer`",
        ),
        (
            "rebind_const_ref_field",
            "type Node [ value: int, const ref next: Node ]\nfn main(): int { let a: Node = Node[1, null]\n let b: Node = Node[2, null]\n a.next.adr = b.adr\n 0 }",
            "cannot modify `const` field `next` of `Node`",
        ),
        (
            "ptr_add_const_ref_field",
            "type Holder [ const ref ptr: int ]\nfn main(): int { let x: int = 1\n let h: Holder = Holder[x]\n h.ptr.adr += 1\n 0 }",
            "cannot modify `const` field `ptr` of `Holder`",
        ),
        (
            "rebind_grouped_const_ref_field",
            "type Holder [ const ref ptr: int ]\nfn main(): int { let x: int = 1\n let y: int = 2\n let h: Holder = Holder[x]\n (h.ptr).adr = y.adr\n 0 }",
            "cannot modify `const` field `ptr` of `Holder`",
        ),
        (
            "ref_local_to_const_field",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n ref r: int = p.x\n 0 }",
            "cannot create reference to `const` field `x` of `Point`",
        ),
        (
            "ref_if_branch_to_const_field",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n ref r: int = if true { p.x } else { p.y }\n 0 }",
            "cannot create reference to `const` field `x` of `Point`",
        ),
        (
            "ref_param_to_const_field",
            "type Point [ const x: int, y: int ]\nfn bump(ref v: int) { v += 1 }\nfn main(): int { let p: Point = Point[1, 2]\n bump(p.x)\n 0 }",
            "cannot create reference to `const` field `x` of `Point`",
        ),
        (
            "ref_return_to_const_field",
            "type Point [ const x: int, y: int ]\nfn leak(ref p: Point): ref int { p.x }\nfn main(): int { 0 }",
            "cannot create reference to `const` field `x` of `Point`",
        ),
        (
            "struct_lit_ref_to_const_field",
            "type Point [ const x: int, y: int ]\ntype Holder [ ref ptr: int ]\nfn main(): int { let p: Point = Point[1, 2]\n let h: Holder = Holder[p.x]\n 0 }",
            "cannot create reference to `const` field `x` of `Point`",
        ),
        (
            "ref_method_receiver_on_const_field",
            "mod Counter { pub type Counter [ pub n: int ]\n pub fn inc(ref self: Counter) { self.n += 1 } }\ntype Outer [ const c: Counter ]\nfn main(): int { let o: Outer = Outer[Counter[0]]\n o.c.inc()\n 0 }",
            "cannot create reference to `const` field `c` of `Outer`",
        ),
        (
            "ref_index_receiver_on_const_field",
            "mod Bag: @Index(int, int) { pub type Bag [ pub v: int ]\n pub fn @index(ref self: Bag, i: int): ref int { self.v } }\ntype Outer [ const bag: Bag ]\nfn main(): int { let o: Outer = Outer[Bag[5]]\n o.bag.(0) = 9\n 0 }",
            "cannot create reference to `const` field `bag` of `Outer`",
        ),
        (
            "adr_of_const_field",
            "type Point [ const x: int, y: int ]\nfn main(): int { let p: Point = Point[1, 2]\n let b: bln = p.x.adr == null\n 0 }",
            "cannot take address of `const` field `x` of `Point`",
        ),
        (
            "adr_of_nested_field_in_const_struct",
            "type Inner [ a: int ]\ntype Outer [ const inner: Inner ]\nfn main(): int { let o: Outer = Outer[Inner[1]]\n let b: bln = o.inner.a.adr == null\n 0 }",
            "cannot take address of `const` field `inner` of `Outer`",
        ),
        (
            "assign_const_field_in_param_module",
            "mod Box(T: Any) { pub type Box [ pub const value: T ] }\nfn main(): int { let b: Box(int) = Box(int)[1]\n b.value = 2\n 0 }",
            "cannot modify `const` field `value` of `Box(int)`",
        ),
        (
            "assign_const_zst_field",
            "type HasUnit [ const u: [] ]\nfn main(): int { let h: HasUnit = HasUnit[[]]\n h.u = []\n 0 }",
            "cannot modify `const` field `u` of `HasUnit`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
