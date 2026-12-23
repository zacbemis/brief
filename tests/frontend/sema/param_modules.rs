use brief::check_sources;
use brief::diag::SourceMap;

use super::{check_err, compile};

#[test]
fn checks_valid_parameterized_modules_aliases_and_builtins() {
    let program = compile(
        r#"
mod Vec(T: Any) {
    pub type Vec [
        pub ref data: T
        pub len: ulng
        pub capacity: ulng
    ]

    pub fn empty(): Vec {
        Vec[null, 0, 0]
    }

    pub fn elem_size(): ulng {
        @size(T)
    }

    pub fn elem_align(): ulng {
        @align(T)
    }
}

mod Box(T: Any) {
    pub type Box [
        pub value: T
    ]

    pub fn wrap(v: T): Box {
        Box[v]
    }
}

mod Node(T: Any) {
    pub type Node [
        pub value: T
        pub ref next: Node(T)
    ]
}

mod Geo {
    pub mod Point {
        pub type Point [ pub x: int, pub y: int ]
    }
}
mod Outer(T: Any) {
    pub mod Inner(U: Any) {
        pub type Inner [ pub x: T, pub y: U ]
    }
}

mod IntVec = Vec(int)
mod BoxedPoint = Box(Point)
use Vec(int) as SameIntVec
use Geo.Point
use Box(Outer(int).Inner(lng)) as BoxedInner

fn make_point(a: int): Point {
    Point[a, a]
}

fn main(): int {
    let a: IntVec = SameIntVec.empty()
    let b: Vec(int) = a
    let boxed: BoxedPoint = BoxedPoint.wrap(make_point(1))
    let qualified: Geo.Point = boxed.value
    let nested: Vec(Box(int)) = Vec(Box(int)).empty()
    let inner: Outer(int).Inner(lng) = Outer(int).Inner(lng)[1, 2]
    let boxed_inner: BoxedInner = BoxedInner.wrap(inner)
    let empty_box: Box([]) = Box([]).wrap([])
    let n: Node(int) = Node(int)[1, null]
    let x: int = 5
    // Value call inside @size must not be confused with parameterized module instantiation.
    let s: ulng = @size(make_point(x).x) + @size(Vec(int)) + @align(Vec(int))
        + @size(Point) + @align(Geo.Point) + @size(Outer(int).Inner(lng)) + @align(BoxedInner)
    let _u: [] = empty_box.value
    @convert(int, b.len + Vec(int).elem_size() + Vec(int).elem_align() + s) + n.value
}
"#,
    )
    .unwrap();
    assert!(program.functions.len() >= 4);
}

#[test]
fn same_named_type_keeps_the_module_available_inside_its_body() {
    compile(
        r#"
mod Box(T: Any) {
    pub type Box [pub value: T]
    pub type t [pub other: int]
    pub mod IntBox = Box(int)

    pub fn make(x: T): Box { Box[x] }
    pub fn copy(x: Box): Box { Box.make(x.value) }
    pub fn number(x: int): IntBox { Box(int)[x] }
}
use Box as Wrapper
mod Bytes = Wrapper(byt)
fn main(): int {
    let b: Bytes = Wrapper(byt)[1]
    let other: Bytes.t = Bytes.t[2]
    let n: Box(int) = Bytes.number(other.other)
    n.value + @convert(int, Bytes.copy(b).value)
}
"#,
    )
    .unwrap();
}

#[test]
fn rejects_parameterized_module_arity_and_type_arg_errors() {
    for (name, src, expected) in [
        (
            "too_many_type_args",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nfn main(): int { let v: Vec(int, byt).t = Vec(int).t[1]\n 0 }",
            "module `Vec` expects 1 type argument(s), got 2",
        ),
        (
            "too_few_type_args",
            "mod Pair(A: Any, B: Any) { pub type t [ pub a: A, pub b: B ] }\nfn main(): int { let p: Pair(int).t = Pair(int, int).t[1, 2]\n 0 }",
            "module `Pair` expects 2 type argument(s), got 1",
        ),
        (
            "missing_type_args_in_type",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nfn main(): int { let v: Vec.t = Vec(int).t[1]\n 0 }",
            "module `Vec` requires type arguments",
        ),
        (
            "missing_type_args_in_call",
            "mod Vec(T: Any) { pub fn id(x: T): T { x } }\nfn main(): int { Vec.id(1) }",
            "module `Vec` requires type arguments",
        ),
        (
            "type_args_on_plain_module",
            "mod Plain { pub type t [ pub x: int ] }\nfn main(): int { let p: Plain(int).t = Plain.t[1]\n 0 }",
            "module `Plain` does not take type arguments",
        ),
        (
            "type_args_on_type",
            "type Box [ x: int ]\nfn main(): int { let b: Box(int) = Box[1]\n 0 }",
            "type `Box` does not take type arguments",
        ),
        (
            "type_args_on_primitive",
            "fn main(): int { let x: int(byt) = 1\n x }",
            "primitive type `int` does not take type arguments",
        ),
        (
            "ordinary_t_does_not_bind_the_module_name",
            "mod Vec(T: Any) { pub type t [pub x: T] }\nfn main(): int { let v: Vec(int) = Vec(int).t[1]\n 0 }",
            "`Vec(int)` is a module, not a type",
        ),
        (
            "same_named_parameter_is_not_a_type_declaration",
            "mod A(A: Any) {}\nfn main(): int { let x: A(int) = 1\n 0 }",
            "`A(int)` is a module, not a type",
        ),
        (
            "param_module_as_type",
            "mod Vec(T: Any) { pub type other [ pub x: T ] }\nfn main(): int { let v: Vec(int) = 0\n 0 }",
            "`Vec(int)` is a module, not a type",
        ),
        (
            "param_module_called_directly",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nfn main(): int { Vec(int)\n 0 }",
            "cannot call module `Vec` as a function",
        ),
        (
            "param_module_as_value",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nfn main(): int { let x: int = Vec\n x }",
            "cannot use module `Vec` as a value",
        ),
        (
            "size_of_param_module",
            "mod Vec(T: Any) { pub type other [ pub x: T ] }\nfn main(): int { @convert(int, @size(Vec(int))) }",
            "`Vec(int)` is a module, not a type or value",
        ),
        (
            "size_of_invalid_qualified_instantiation",
            "mod Outer(T: Any) { pub type t [ pub ref x: T ]\n pub mod Inner(U: Any) { pub type t [ pub x: U ] } }\nfn main(): int { @convert(int, @size(Outer([]).Inner(int))) }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "any_as_concrete_type",
            "fn main(): int { let x: Any = 0\n 0 }",
            "`Any` can only be used as a type parameter constraint",
        ),
        (
            "any_in_use_type_arg",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nuse Vec(Any) as BadVec\nfn main(): int { 0 }",
            "`Any` can only be used as a type parameter constraint",
        ),
        (
            "size_of_any",
            "fn main(): int { @convert(int, @size(Any)) }",
            "`Any` can only be used as a type parameter constraint",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got:\n{err}"
        );
    }
}

#[test]
fn rejects_invalid_type_parameter_declarations() {
    for (name, src, expected) in [
        (
            "duplicate_type_param",
            "mod Bad(T: Any, T: Any) { pub type t [ pub x: T ] }\nfn main(): int { 0 }",
            "duplicate type parameter `T` in module `Bad`",
        ),
        (
            "primitive_type_param",
            "mod Bad(int: Any) { pub type t [ pub x: int ] }\nfn main(): int { 0 }",
            "cannot name type parameter with primitive type name `int`",
        ),
        (
            "any_type_param_name",
            "mod Bad(Any: Any) { pub type t [ pub x: int ] }\nfn main(): int { 0 }",
            "cannot name type parameter with built-in name `Any`",
        ),
        (
            "define_type_named_any",
            "type Any [ x: int ]\nfn main(): int { 0 }",
            "cannot define type with built-in name `Any`",
        ),
        (
            "define_mod_named_any",
            "mod Any {}\nfn main(): int { 0 }",
            "cannot define module with built-in name `Any`",
        ),
        (
            "use_alias_named_any",
            "mod Other {}\nuse Other as Any\nfn main(): int { 0 }",
            "cannot bind `use` alias with built-in name `Any`",
        ),
        (
            "type_collides_with_param",
            "mod Bad(T: Any) { pub type T [ pub x: int ] }\nfn main(): int { 0 }",
            "cannot define type with type parameter name `T`",
        ),
        (
            "fn_collides_with_param",
            "mod Bad(T: Any) { pub fn T(): int { 0 } }\nfn main(): int { 0 }",
            "cannot define function with type parameter name `T`",
        ),
        (
            "mod_collides_with_param",
            "mod Bad(T: Any) { pub mod T {} }\nfn main(): int { 0 }",
            "cannot define module with type parameter name `T`",
        ),
        (
            "alias_collides_with_param",
            "mod Other {}\nmod Bad(T: Any) { pub mod T = Other }\nfn main(): int { 0 }",
            "cannot define module with type parameter name `T`",
        ),
        (
            "use_collides_with_param",
            "mod Other {}\nmod Bad(T: Any) { use Other as T }\nfn main(): int { 0 }",
            "`use` binding `T` conflicts with type parameter `T`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got:\n{err}"
        );
    }
}

#[test]
fn rejects_instantiation_semantic_errors() {
    for (name, src, expected) in [
        (
            "zst_ref_in_instantiation",
            "mod Vec(T: Any) { pub type t [ pub ref data: T, pub len: ulng ] }\nfn main(): int { let v: Vec([]).t = Vec([]).t[null, 0]\n 0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "zst_struct_ref_in_instantiation",
            "type Empty []\nmod Vec(T: Any) { pub type t [ pub ref data: T ] }\nfn main(): int { let v: Vec(Empty).t = Vec(Empty).t[null]\n 0 }",
            "cannot create reference to zero-sized type `Empty`",
        ),
        (
            "recursive_value_cycle_through_param_module",
            "mod Box(T: Any) { pub type t [ pub value: T ] }\ntype Loop [ inner: Box(Loop).t ]\nfn main(): int { 0 }",
            "recursive type `Loop` has infinite size",
        ),
        (
            "infinite_instantiation_depth",
            "mod Inf(T: Any) { pub type t [ pub x: T ]\n pub fn go(): int { Inf(t).go() } }\nfn main(): int { Inf(int).go() }",
            "module instantiation depth limit (64) exceeded while instantiating `Inf`",
        ),
        (
            "construct_primitive_type_param_with_brackets",
            "mod Bad(T: Any) { pub fn make(x: T): T { T[x] } }\nfn main(): int { Bad(int).make(1) }",
            "cannot construct primitive type `int` with `[...]`",
        ),
        (
            "call_primitive_type_param_as_function",
            "mod Bad(T: Any) { pub fn from_double(x: dbl): T { T(x) } }\nfn main(): int { Bad(int).from_double(1.5) }",
            "cannot call type `T` as a function",
        ),
        (
            "call_qualified_primitive_type_param_as_function",
            "mod Bad(T: Any) {}\nfn main(): int { Bad(int).T(1.5) }",
            "cannot call type `Bad(int).T` as a function",
        ),
        (
            "conflicting_extern_across_instantiations",
            "mod Ffi(T: Any) { pub extern fn c_sink(x: T)\n pub fn send(x: T) { c_sink(x) } }\nfn main(): int { Ffi(int).send(1)\n Ffi(dbl).send(1.0)\n 0 }",
            "conflicting `extern` declaration for `c_sink`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got:\n{err}"
        );
    }
}

#[test]
fn rejects_invalid_module_aliases() {
    for (name, src, expected) in [
        (
            "cyclic_module_alias",
            "mod A = B\nmod B = A\nfn main(): int { 0 }",
            "cyclic module alias `A`",
        ),
        (
            "duplicate_module_alias",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nmod IntVec = Vec(int)\nmod IntVec = Vec(int)\nfn main(): int { 0 }",
            "duplicate module `IntVec`",
        ),
        (
            "alias_collides_with_type",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nmod IntVec = Vec(int)\ntype IntVec [ x: int ]\nfn main(): int { 0 }",
            "cannot define module with type name `IntVec`",
        ),
        (
            "use_collides_with_module_alias",
            "mod Vec(T: Any) { pub type t [ pub x: T ] }\nmod IntVec = Vec(int)\nuse Vec(int) as IntVec\nfn main(): int { 0 }",
            "`use` binding `IntVec` conflicts with module `IntVec`",
        ),
        (
            "alias_type_as_module",
            "type Point [ x: int ]\nmod Bad = Point\nfn main(): int { 0 }",
            "cannot alias type `Point` as a module",
        ),
        (
            "alias_function_as_module",
            "fn helper(): int { 1 }\nmod Bad = helper\nfn main(): int { 0 }",
            "cannot alias function `helper` as a module",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got:\n{err}"
        );
    }
}

#[test]
fn preserves_lexical_use_hygiene_across_files() {
    let mut sources = SourceMap::new();
    sources.add_file(
        "lib.brf",
        r#"
mod Helper {
    pub fn base(): int { 40 }
}

use Helper as H

mod Wrap(T: Any) {
    pub fn plus_base(x: int): int {
        H.base() + x
    }
}
"#,
    );
    sources.add_file(
        "main.brf",
        r#"
mod Wrong {
    pub fn base(): int { 0 }
}

use Wrong as H

fn main(): int {
    Wrap(byt).plus_base(2)
}
"#,
    );

    check_sources(&sources).unwrap();
}
