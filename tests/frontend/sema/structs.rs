use brief::check_source as compile;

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
type WithStr[flag: bln, name: str, count: int]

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
            "type Point[x: int]\nfn main(): int { let a: Point = Point[1]\n int(a) }",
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
