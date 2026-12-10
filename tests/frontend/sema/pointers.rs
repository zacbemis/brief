use brief::check_source as compile;
use brief::types::TypeId;

use super::check_err;

#[test]
fn checks_pointers_recursive_structs_and_errors() {
    // Recursive structs through `ref` fields compute finite 8-byte-aligned layouts.
    let typed = compile(
        "\
type Node [
    val: int
    ref next: Node
]

type MutualA [ ref b: MutualB ]
type MutualB [ ref a: MutualA ]

fn main(): int {
    let n: Node = Node[1, null]
    n.val
}
",
    )
    .unwrap();

    let node = typed
        .types
        .struct_order()
        .iter()
        .map(|&id| typed.types.get(id).as_struct().unwrap())
        .find(|st| st.name == "Node")
        .unwrap();
    assert_eq!((node.size, node.align), (16, 8));
    assert_eq!(
        node.fields.iter().map(|f| f.offset).collect::<Vec<_>>(),
        vec![0, 8]
    );

    for (name, src, expected) in [
        (
            "reserved_adr_field_name",
            "type Bad[adr: int]\nfn main(): int { 0 }",
            "cannot name field `adr` in type `Bad`; `.adr` is reserved",
        ),
        (
            "reserved_ref_adr_field_name",
            "type Bad[ref adr: int]\nfn main(): int { 0 }",
            "cannot name field `adr` in type `Bad`; `.adr` is reserved",
        ),
        (
            "ref_to_unit_local",
            "fn main(): int { let u: [] = []\n ref r: [] = u\n 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "ref_to_empty_struct_field",
            "type Empty[]\ntype Wrap[ref e: Empty]\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `Empty`",
        ),
        (
            "ref_to_unit_param",
            "fn f(ref u: []) {}\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "ref_to_unit_return",
            "fn f(): ref [] { null }\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "adr_of_unit",
            "fn main(): int { let u: [] = []\n let eq: bln = u.adr == null\n 0 }",
            "cannot take address of zero-sized type `[]`",
        ),
        (
            "store_adr_in_let_ulng",
            "fn main(): int { let x: int = 1\n let p: ulng = x.adr\n 0 }",
            "expected `ulng`, found `adr(int)`",
        ),
        (
            "convert_adr_to_ulng",
            "fn main(): int { let x: int = 1\n let p: ulng = @convert(ulng, x.adr)\n 0 }",
            "cannot convert `adr(int)` to `ulng`",
        ),
        (
            "return_adr_from_unit_fn",
            "fn f(x: int) { x.adr }\nfn main(): int { 0 }",
            "function `f` expects return type `[]`, got `adr(int)`",
        ),
        (
            "ret_adr_from_unit_fn",
            "fn f(x: int) { ret x.adr }\nfn main(): int { 0 }",
            "expected `[]`, found `adr(int)`",
        ),
        (
            "return_adr_from_int_fn",
            "fn f(x: int): int { x.adr }\nfn main(): int { 0 }",
            "function `f` expects return type `int`, got `adr(int)`",
        ),
        (
            "ref_type_mismatch_from_local",
            "fn main(): int { let x: int = 1\n ref r: dbl = x\n 0 }",
            "expected `ref dbl`, found `ref int`",
        ),
        (
            "ref_type_mismatch_from_adr",
            "fn main(): int { let x: int = 1\n ref r: dbl = x.adr\n 0 }",
            "expected `ref dbl`, found `ref int`",
        ),
        (
            "rebind_adr_type_mismatch",
            "fn main(): int { let x: int = 1\n let d: dbl = 2.0\n ref r: int = x\n r.adr = d.adr\n 0 }",
            "expected `adr(int)`, found `adr(dbl)`",
        ),
        (
            "rebind_adr_with_value",
            "fn main(): int { let x: int = 1\n let z: int = 2\n ref r: int = x\n r.adr = z\n 0 }",
            "expected `adr(int)`, found `int`",
        ),
        (
            "rebind_adr_with_ref_without_adr",
            "fn main(): int { let x: int = 1\n ref a: int = x\n ref b: int = x\n b.adr = a\n 0 }",
            "expected `adr(int)`, found `int`",
        ),
        (
            "assign_adr_of_non_ref_local",
            "fn main(): int { let x: int = 1\n let z: int = 2\n x.adr = z.adr\n 0 }",
            "cannot assign to address of non-reference `x`",
        ),
        (
            "arith_adr_of_non_ref_local",
            "fn main(): int { let x: int = 1\n x.adr += 1\n 0 }",
            "cannot assign to address of non-reference `x`",
        ),
        (
            "assign_adr_of_non_ref_field",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n p.x.adr = null\n 0 }",
            "cannot assign to address of non-reference field `x`",
        ),
        (
            "rebind_temp_ref_return",
            "fn id(ref x: int): ref int { x }\nfn main(): int { let x: int = 1\n id(x).adr = null\n 0 }",
            "cannot rebind temporary reference",
        ),
        (
            "rebind_temp_struct_ref_field",
            "type C[ref v: int]\nfn mk(ref x: int): C { C[x] }\nfn main(): int { let x: int = 1\n mk(x).v.adr = null\n 0 }",
            "invalid assignment target",
        ),
        (
            "assign_to_value_call_field",
            "type Point[x: int]\nfn make(): Point { Point[1] }\nfn main(): int { make().x = 3\n 0 }",
            "invalid assignment target",
        ),
        (
            "ref_to_literal_temp",
            "fn main(): int { ref r: int = 10\n 0 }",
            "cannot create reference to temporary value",
        ),
        (
            "ref_to_arith_temp",
            "fn main(): int { let x: int = 1\n ref r: int = x + 1\n 0 }",
            "cannot create reference to temporary value",
        ),
        (
            "ref_to_struct_lit_field_temp",
            "type Point[x: int]\nfn main(): int { ref r: int = Point[1].x\n 0 }",
            "cannot create reference to temporary value",
        ),
        (
            "adr_of_literal_temp",
            "fn main(): int { let b: bln = 10.adr == null\n 0 }",
            "cannot take address of temporary value",
        ),
        (
            "adr_of_adr",
            "fn main(): int { let x: int = 1\n let b: bln = x.adr.adr == null\n 0 }",
            "cannot access `.adr` on an address",
        ),
        (
            "compare_different_adr_types",
            "fn main(): int { let x: int = 1\n let d: dbl = 1.0\n let b: bln = x.adr == d.adr\n 0 }",
            "expected `adr(int)`, found `adr(dbl)`",
        ),
        (
            "compare_ref_value_with_null",
            "fn main(): int { let x: int = 1\n ref a: int = x\n let b: bln = a == null\n 0 }",
            "expected `int`, found `null`",
        ),
        (
            "assign_null_to_value",
            "fn main(): int { let x: int = null\n 0 }",
            "expected `int`, found `null`",
        ),
        (
            "assign_null_to_deref_ref",
            "fn main(): int { let x: int = 1\n ref a: int = x\n a = null\n 0 }",
            "expected `int`, found `null`",
        ),
        (
            "null_eq_null_ambiguous",
            "fn main(): int { let b: bln = null == null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "bare_null_stmt",
            "fn main(): int { null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "adr_mul_rejected",
            "fn main(): int { let x: int = 1\n ref a: int = x\n a.adr *= 2\n 0 }",
            "operator `*=` cannot be applied to address type `adr(int)`",
        ),
        (
            "adr_add_float_rejected",
            "fn main(): int { let x: int = 1\n ref a: int = x\n a.adr += 1.5\n 0 }",
            "address arithmetic requires integer offset, found `dbl`",
        ),
        (
            "adr_add_adr_rejected",
            "fn main(): int { let x: int = 1\n ref a: int = x\n let b: bln = (a.adr + a.adr) == null\n 0 }",
            "address arithmetic requires integer offset, found `adr(int)`",
        ),
        (
            "main_returns_ref_int",
            "fn main(): ref int { null }",
            "`main` function must return `int`, got `ref int`",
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
fn checks_ref_and_adr_edge_cases() {
    // Regression test: checking `.field` / `.adr` on a temporary struct call must not
    // double-check subexpressions or duplicate locals inside call argument blocks.
    let no_dup = compile(
        "\
type Container [ ref value: int ]

fn make_container(ref v: int, tag: int): Container {
    Container[v]
}

fn main(): int {
    let x: int = 10
    ref r: int = make_container(x, {
        let y: int = 1
        y
    }).value
    let same: bln = make_container(x, {
        let z: int = 2
        z
    }).value.adr == x.adr
    if same { r } else { 0 }
}
",
    )
    .unwrap();
    let main_fn = no_dup.functions.iter().find(|f| f.name == "main").unwrap();
    assert_eq!(
        main_fn.locals.len(),
        5,
        "expected exactly 5 locals (x, y, r, z, same), got {}",
        main_fn.locals.len()
    );

    // Mutually recursive structs are valid when the cycle is broken by a `ref` field,
    // returning a `ref` binding from a value-returning function copies via auto-deref,
    // and diverging `if` without `else` is allowed in a `ref` context.
    let valid_edges = compile(
        "\
type A [ b: B ]
type B [ ref a: A ]

fn read_copy(ref x: int): int { x }

fn main(): int {
    let x: int = 42
    if false {
        ref r: int = if { ret 0 } { }
    }
    read_copy(x)
}
",
    )
    .unwrap();
    let find_struct = |name: &str| {
        valid_edges
            .types
            .struct_order()
            .iter()
            .map(|&id| valid_edges.types.get(id).as_struct().unwrap())
            .find(|st| st.name == name)
            .unwrap()
    };
    assert_eq!((find_struct("A").size, find_struct("A").align), (8, 8));
    assert_eq!((find_struct("B").size, find_struct("B").align), (8, 8));
    let read_copy = valid_edges
        .functions
        .iter()
        .find(|f| f.name == "read_copy")
        .unwrap();
    assert_eq!(read_copy.return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "compare_struct_refs_by_value_rejected",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n ref a: Point = p\n ref b: Point = p\n let eq: bln = a == b\n 0 }",
            "cannot compare values of type `Point`",
        ),
        (
            "ref_if_branch_type_mismatch",
            "fn main(): int { let x: int = 1\n let d: dbl = 2.0\n ref r: int = if true { x } else { d }\n 0 }",
            "expected `ref int`, found `ref dbl`",
        ),
        (
            "ref_if_null_and_wrong_type",
            "fn main(): int { let d: dbl = 2.0\n ref r: int = if true { null } else { d }\n 0 }",
            "expected `ref int`, found `ref dbl`",
        ),
        (
            "ref_if_adr_branch_mismatch",
            "fn main(): int { let x: int = 1\n let d: dbl = 2.0\n ref r: int = if true { x.adr } else { d.adr }\n 0 }",
            "expected `ref int`, found `ref dbl`",
        ),
        (
            "ref_if_without_else_in_return",
            "fn f(ref a: int): ref int { if a > 0 { ret a } }\nfn main(): int { 0 }",
            "expected `ref int`, found `[]`",
        ),
        (
            "adr_lt_null",
            "fn main(): int { let x: int = 1\n let b: bln = x.adr < null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "adr_le_null",
            "fn main(): int { let x: int = 1\n let b: bln = x.adr <= null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "adr_gt_null",
            "fn main(): int { let x: int = 1\n let b: bln = x.adr > null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "adr_ge_null",
            "fn main(): int { let x: int = 1\n let b: bln = x.adr >= null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "null_lt_adr",
            "fn main(): int { let x: int = 1\n let b: bln = null < x.adr\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "null_add_int",
            "fn main(): int { let x: int = 1\n let b: bln = (null + 1) == x.adr\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "null_adr_access",
            "fn main(): int { let b: bln = null.adr == null\n 0 }",
            "cannot take address of temporary value",
        ),
        (
            "null_field_access",
            "fn main(): int { let x: int = null.x\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "if_null_cond",
            "fn main(): int { if null { 1 } else { 2 } }",
            "expected `bln`, found `null`",
        ),
        (
            "null_eq_never",
            "fn main(): int { let b: bln = null == { ret 0 }\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "never_eq_null",
            "fn main(): int { let b: bln = { ret 0 } == null\n 0 }",
            "cannot infer type of `null`",
        ),
        (
            "neg_adr",
            "fn main(): int { let x: int = 1\n let b: bln = (-x.adr) == x.adr\n 0 }",
            "expected signed numeric type, found `adr(int)`",
        ),
        (
            "pos_adr",
            "fn main(): int { let x: int = 1\n let b: bln = (+x.adr) == x.adr\n 0 }",
            "expected numeric type, found `adr(int)`",
        ),
        (
            "not_adr",
            "fn main(): int { let x: int = 1\n let b: bln = !x.adr\n 0 }",
            "expected `bln`, found `adr(int)`",
        ),
        (
            "if_adr_cond",
            "fn main(): int { let x: int = 1\n if x.adr { 1 } else { 2 } }",
            "expected `bln`, found `adr(int)`",
        ),
        (
            "adr_mul_expr",
            "fn main(): int { let x: int = 1\n let b: bln = (x.adr * 2) == x.adr\n 0 }",
            "expected numeric type, found `adr(int)`",
        ),
        (
            "adr_div_expr",
            "fn main(): int { let x: int = 1\n let b: bln = (x.adr / 2) == x.adr\n 0 }",
            "expected numeric type, found `adr(int)`",
        ),
        (
            "adr_rem_expr",
            "fn main(): int { let x: int = 1\n let b: bln = (x.adr % 2) == x.adr\n 0 }",
            "operator `%` requires integer type, found `adr(int)`",
        ),
        (
            "adr_div_assign",
            "fn main(): int { let x: int = 1\n ref r: int = x\n r.adr /= 2\n 0 }",
            "operator `/=` cannot be applied to address type `adr(int)`",
        ),
        (
            "adr_rem_assign",
            "fn main(): int { let x: int = 1\n ref r: int = x\n r.adr %= 2\n 0 }",
            "operator `%=` cannot be applied to address type `adr(int)`",
        ),
        (
            "int_plus_adr",
            "fn main(): int { let x: int = 1\n let b: bln = (5 + x.adr) == x.adr\n 0 }",
            "expected `int`, found `adr(int)`",
        ),
        (
            "adr_sub_adr",
            "fn main(): int { let x: int = 1\n let y: int = 2\n let d: lng = x.adr - y.adr\n 0 }",
            "address arithmetic requires integer offset, found `adr(int)`",
        ),
        (
            "order_mismatched_adr_types",
            "fn main(): int { let x: int = 1\n let d: dbl = 1.0\n let b: bln = x.adr < d.adr\n 0 }",
            "expected `adr(int)`, found `adr(dbl)`",
        ),
        (
            "field_access_on_adr",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n p.adr.x }",
            "cannot access field `x` on type `adr(Point)`",
        ),
        (
            "field_assign_on_adr",
            "type Point[x: int]\nfn main(): int { let p: Point = Point[1]\n p.adr.x = 2\n 0 }",
            "cannot access field on an address",
        ),
        (
            "forward_empty_struct_ref_field",
            "type Box[ref e: Empty]\ntype Empty[]\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `Empty`",
        ),
        (
            "adr_of_zst_struct_field",
            "type Empty[]\ntype HasEmpty[x: int, e: Empty]\nfn main(): int { let h: HasEmpty = HasEmpty[1, Empty[]]\n let b: bln = h.e.adr == null\n 0 }",
            "cannot take address of zero-sized type `Empty`",
        ),
        (
            "assign_to_struct_lit_field",
            "type Point[x: int, y: int]\nfn main(): int { Point[1, 2].x = 3\n 0 }",
            "invalid assignment target",
        ),
        (
            "assign_to_grouped_rvalue",
            "fn main(): int { (1 + 2) = 3\n 0 }",
            "invalid assignment target",
        ),
        (
            "discarded_if_else_branch_mismatch",
            "fn main(): int { if true { 1 } else { false }\n 0 }",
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
