use super::{check_err, compile};
use brief::types::TypeId;

#[test]
fn checks_modules_nested_resolution_and_cross_module_recursion() {
    let typed = compile(
        "\
mod Empty {}

type TopTag [
    v: int
]

fn top_val(): int { 100 }

mod Point {
    pub type t [
        pub x: int
        pub y: int
    ]

    pub type Pair [
        pub a: t
        pub b: Size.t
    ]

    pub fn new(x: int, y: int): t {
        t[x, y]
    }

    pub fn sum(ref p: t): int {
        p.x + p.y
    }

    pub fn ping(n: int): int {
        if n <= 0 { 0 } else { Size.pong(n - 1) }
    }
}

mod Size {
    pub type t [
        pub w: int
        pub h: int
    ]

    pub fn new(w: int, h: int): t {
        t[w, h]
    }

    pub fn pong(n: int): int {
        if n <= 0 { 1 } else { Point.ping(n - 1) }
    }
}

mod Outer {
    pub type Box [
        pub v: int
    ]

    pub fn helper(): int { 10 }

    pub mod Inner {
        pub fn run(x: int): int {
            let b: Box = Box[x]
            let tag: TopTag = TopTag[top_val()]
            helper() + b.v + tag.v
        }

        pub fn main(x: int): int {
            x + 1
        }
    }

    pub fn call_inner(): int {
        Inner.run(1) + Inner.main(2)
    }
}

mod LibC {
    pub extern fn malloc(size: ulng): ref byt
    pub extern fn free(ref memory: byt)
    pub extern fn memcpy(ref dst: Point.t, ref src: Point.t, n: ulng): ref Point.t
}

fn main(): int {
    let p: Point.t = Point.new(10, 20)
    let p2: Point.t = Point.t[1, 2]
    let s: Size.t = Size.new(3, 4)
    let pair: Point.Pair = Point.Pair[p2, s]
    ref mem: byt = LibC.malloc(8)
    LibC.free(mem)
    LibC.memcpy(p, p2, 8)
    Point.sum(p) + pair.b.w + Outer.call_inner() + Point.ping(3)
}
",
    )
    .unwrap();

    assert_eq!(typed.extern_functions.len(), 3);
    // Extern names stay raw C symbols without module prefixes.
    let ext_names: Vec<&str> = typed
        .extern_functions
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(ext_names, vec!["malloc", "free", "memcpy"]);
    assert_eq!(typed.functions[typed.main_id.index()].name, "main");
    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );
}

#[test]
fn rejects_module_namespace_collisions_and_invalid_resolutions() {
    for (name, src, expected) in [
        // Shared declaration namespace collisions at top level.
        (
            "dup_top_modules",
            "mod A {}\nmod A {}\nfn main(): int { 0 }",
            "duplicate module `A`",
        ),
        (
            "top_mod_and_type",
            "mod A {}\ntype A [ x: int ]\nfn main(): int { 0 }",
            "cannot define type with module name `A`",
        ),
        (
            "top_mod_and_fn",
            "mod A {}\nfn A(): int { 0 }\nfn main(): int { 0 }",
            "cannot define function with module name `A`",
        ),
        (
            "top_mod_and_extern",
            "mod A {}\nextern fn A(): int\nfn main(): int { 0 }",
            "cannot define function with module name `A`",
        ),
        (
            "top_mod_primitive_name",
            "mod int {}\nfn main(): int { 0 }",
            "cannot define module with primitive type name `int`",
        ),
        // Shared declaration namespace collisions inside a module.
        (
            "dup_nested_modules",
            "mod A { pub mod B {}\n pub mod B {} }\nfn main(): int { 0 }",
            "duplicate module `B`",
        ),
        (
            "mod_nested_mod_and_type",
            "mod A { pub mod B {}\n pub type B [ pub x: int ] }\nfn main(): int { 0 }",
            "cannot define type with module name `B`",
        ),
        (
            "mod_nested_mod_and_fn",
            "mod A { pub mod B {}\n pub fn B(): int { 0 } }\nfn main(): int { 0 }",
            "cannot define function with module name `B`",
        ),
        (
            "mod_type_and_fn",
            "mod A { pub type t [ pub x: int ]\n pub fn t(): int { 0 } }\nfn main(): int { 0 }",
            "cannot define function with type name `t`",
        ),
        (
            "mod_fn_and_extern",
            "mod A { pub extern fn f(): int\n pub fn f(): int { 0 } }\nfn main(): int { 0 }",
            "duplicate function `f`",
        ),
        (
            "mod_dup_type",
            "mod A { pub type t [ pub x: int ]\n pub type t [ pub y: int ] }\nfn main(): int { 0 }",
            "duplicate type `t`",
        ),
        (
            "mod_prim_type_name",
            "mod A { pub type byt [ pub x: int ] }\nfn main(): int { 0 }",
            "cannot define type with primitive type name `byt`",
        ),
        (
            "mod_prim_fn_name",
            "mod A { pub fn byt(): int { 0 } }\nfn main(): int { 0 }",
            "cannot define function with primitive type name `byt`",
        ),
        (
            "mod_prim_submod_name",
            "mod A { pub mod lng {} }\nfn main(): int { 0 }",
            "cannot define module with primitive type name `lng`",
        ),
        // Entry point & extern rules inside modules.
        (
            "only_module_main",
            "mod A { pub fn main(): int { 0 } }",
            "missing `main` function",
        ),
        (
            "top_mod_named_main_without_fn",
            "mod main {}",
            "missing `main` function",
        ),
        (
            "module_extern_main",
            "mod LibC { pub extern fn main(): int }\nfn main(): int { 0 }",
            "cannot declare `main` as `extern`",
        ),
        (
            "module_extern_reserved_prefix",
            "mod LibC { pub extern fn __brief_fn_foo(): int }\nfn main(): int { 0 }",
            "cannot declare `extern` function with reserved `__brief_` prefix",
        ),
        (
            "module_extern_record_by_value",
            "mod M { pub type t [ pub x: int ]\n pub extern fn bad(p: t): int }\nfn main(): int { 0 }",
            "record type `M.t` cannot be passed by value in `extern` function signatures; use `ref M.t` instead",
        ),
        // Sibling modules are NOT searched implicitly; enclosing items do NOT leak through child paths.
        (
            "sibling_fn_not_visible_unqualified",
            "mod A { pub fn f(): int { 1 } }\nmod B { pub fn g(): int { f() } }\nfn main(): int { 0 }",
            "undefined function `f`",
        ),
        (
            "sibling_type_not_visible_unqualified",
            "mod A { pub type t [ pub x: int ] }\nmod B { pub fn g(p: t): int { 0 } }\nfn main(): int { 0 }",
            "unknown type `t`",
        ),
        (
            "nested_sibling_not_visible_unqualified",
            "mod Outer { pub mod A { pub fn f(): int { 1 } }\n pub mod B { pub fn g(): int { f() } } }\nfn main(): int { 0 }",
            "undefined function `f`",
        ),
        (
            "enclosing_item_not_member_of_child",
            "mod A { pub fn outer(): int { 1 }\n pub mod B {} }\nfn main(): int { A.B.outer() }",
            "no item `outer` in module `A.B`",
        ),
        // Nominal type distinctness & cross-module layout errors.
        (
            "distinct_t_types_across_modules",
            "mod Point { pub type t [ pub x: int ] }\nmod Size { pub type t [ pub x: int ] }\nfn main(): int { let p: Point.t = Size.t[1]\n 0 }",
            "expected `Point.t`, found `Size.t`",
        ),
        (
            "cross_module_recursive_value_cycle",
            "mod A { pub type t [ pub b: B.t ] }\nmod B { pub type t [ pub a: A.t ] }\nfn main(): int { 0 }",
            "recursive type `A.t` has infinite size",
        ),
        (
            "cross_module_ref_zero_sized",
            "mod A { pub type Empty [] }\nmod B { pub type Bad [ pub ref e: A.Empty ] }\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `A.Empty`",
        ),
        // Invalid path / kind usages.
        (
            "unknown_module_in_type",
            "fn main(): int { let x: Missing.t = 0\n 0 }",
            "unknown module `Missing`",
        ),
        (
            "unknown_item_in_module_call",
            "mod A {}\nfn main(): int { A.nope() }",
            "no item `nope` in module `A`",
        ),
        (
            "unknown_submod_in_path",
            "mod A {}\nfn main(): int { A.B.c() }",
            "no module `B` in module `A`",
        ),
        (
            "ordinary_t_does_not_make_a_module_a_type",
            "mod A { pub type t [pub x: int] }\nfn main(): int { let v: A = A.t[1]\n 0 }",
            "`A` is a module, not a type",
        ),
        (
            "module_as_type",
            "mod A {}\nfn main(): int { let x: A = 0\n 0 }",
            "`A` is a module, not a type",
        ),
        (
            "nested_module_as_type",
            "mod A { pub mod B {} }\nfn main(): int { let x: A.B = 0\n 0 }",
            "`A.B` is a module, not a type",
        ),
        (
            "fn_as_type",
            "mod A { pub fn f(): int { 0 } }\nfn main(): int { let x: A.f = 0\n 0 }",
            "`A.f` is a function, not a type",
        ),
        (
            "type_as_module",
            "type Point [ x: int ]\nfn main(): int { Point.foo() }",
            "`Point` is a type, not a module",
        ),
        (
            "fn_as_module",
            "fn foo(): int { 0 }\nfn main(): int { foo.bar() }",
            "undefined variable `foo`",
        ),
        (
            "prim_as_module",
            "fn main(): int { int.foo() }",
            "primitive type `int` is not a module",
        ),
        (
            "call_module",
            "mod A {}\nfn main(): int { A() }",
            "cannot call module `A` as a function",
        ),
        (
            "call_nested_module",
            "mod A { pub mod B {} }\nfn main(): int { A.B() }",
            "cannot call module `A.B` as a function",
        ),
        (
            "call_qualified_type",
            "mod Point { pub type t [ pub x: int ] }\nfn main(): int { Point.t(1)\n 0 }",
            "cannot call type `Point.t` as a function; use `Point.t[...]` to construct it",
        ),
        (
            "construct_module",
            "mod A {}\nfn main(): int { A[]\n 0 }",
            "cannot construct module `A` with `[...]`",
        ),
        (
            "construct_qualified_fn",
            "mod A { pub fn f(): int { 0 } }\nfn main(): int { A.f[]\n 0 }",
            "cannot construct function `A.f` with `[...]`",
        ),
        (
            "module_as_value",
            "mod A {}\nfn main(): int { let x: int = A\n 0 }",
            "cannot use module `A` as a value",
        ),
        (
            "module_item_bare_value",
            "mod A { pub fn f(): int { 1 } }\nfn main(): int { let x: int = A.f\n 0 }",
            "cannot use module `A` as a value",
        ),
        (
            "module_adr",
            "mod A {}\nfn main(): int { A.adr == null\n 0 }",
            "cannot use module `A` as a value",
        ),
        (
            "local_shadows_module_call",
            "mod A { pub fn f(): int { 1 } }\nfn main(): int { let A: int = 1\n A.f() }",
            "no method `f` for type `int`",
        ),
        (
            "local_shadows_module_ctor",
            "mod A { pub type t [ pub x: int ] }\nfn main(): int { let A: int = 1\n A.t[1]\n 0 }",
            "`A` is a local variable, not a module",
        ),
        (
            "range_loop_var_qualified_non_int",
            "mod Point { pub type t [ pub x: int ] }\nfn main(): int { for i: Point.t in 0..5 {}\n 0 }",
            "range loop variable must be an integer type, found `Point.t`",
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
fn checks_use_module_bindings_and_scoping() {
    let typed = compile(
        "\
use a.b
use a.b as c
use a.b.NestedModule as D
use c.NestedModule as Chained
use rev_alias.NestedModule as RevChained
use a.b as rev_alias

mod a {
    pub mod b {
        pub type Pair [
            pub x: int
            pub y: int
        ]

        pub fn sum(p: Pair): int {
            p.x + p.y
        }

        pub mod NestedModule {
            pub type Tag [
                pub v: int
            ]

            pub fn make(v: int): Tag {
                Tag[v]
            }
        }
    }
}

mod alt {
    pub mod b {
        pub fn val(): int { 99 }
    }
}

type Holder [
    p: c.Pair
    t: D.Tag
]

extern fn touch(ref p: c.Pair): int

mod Inner {
    // Inner `use` shadows outer `c`, while file-top `D` remains visible via parent lookup.
    use alt.b as c
    use a as root_a

    pub fn run(): int {
        let t: D.Tag = D.make(1)
        let p: root_a.b.Pair = root_a.b.Pair[2, 3]
        c.val() + t.v + root_a.b.sum(p)
    }
}

fn accept_pair(p: a.b.Pair): c.Pair {
    p
}

fn main(): int {
    let p1: b.Pair = c.Pair[1, 2]
    let p2: c.Pair = accept_pair(p1)
    let t1: D.Tag = Chained.make(3)
    let t2: a.b.NestedModule.Tag = RevChained.make(4)
    let h: Holder = Holder[p2, t1]
    let sz: ulng = @size(c.Pair) + @align(ref D.Tag)
    ref raw: byt = @cast(byt, h.p.adr)
    ref aliased: c.Pair = @cast(c.Pair, raw.adr)
    let local_shadow: int = {
        let c: int = 7
        c
    }
    b.sum(aliased) + h.t.v + t2.v + Inner.run() + @convert(int, sz) + local_shadow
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
fn rejects_invalid_use_declarations() {
    for (name, src, expected) in [
        (
            "use_unknown_module",
            "use missing.sub\nfn main(): int { 0 }",
            "unknown module `missing`",
        ),
        (
            "use_unknown_submodule",
            "mod a {}\nuse a.missing\nfn main(): int { 0 }",
            "no module `missing` in module `a`",
        ),
        (
            "use_type_in_module",
            "mod a { pub type T [ pub x: int ] }\nuse a.T\nfn main(): int { 0 }",
            "cannot `use` type `a.T`; `use` only binds modules",
        ),
        (
            "use_type_with_alias",
            "mod a { pub type T [ pub x: int ] }\nuse a.T as MyT\nfn main(): int { 0 }",
            "cannot `use` type `a.T`; `use` only binds modules",
        ),
        (
            "use_root_type",
            "type T [ x: int ]\nuse T as MyT\nfn main(): int { 0 }",
            "cannot `use` type `T`; `use` only binds modules",
        ),
        (
            "use_function_in_module",
            "mod a { pub fn f(): int { 1 } }\nuse a.f\nfn main(): int { 0 }",
            "cannot `use` function `a.f`; `use` only binds modules",
        ),
        (
            "use_extern_function_in_module",
            "mod a { pub extern fn puts(ref s: byt): int }\nuse a.puts as p\nfn main(): int { 0 }",
            "cannot `use` function `a.puts`; `use` only binds modules",
        ),
        (
            "use_root_function",
            "fn helper(): int { 1 }\nuse helper as h\nfn main(): int { 0 }",
            "cannot `use` function `helper`; `use` only binds modules",
        ),
        (
            "use_primitive_type",
            "use int as my_int\nfn main(): int { 0 }",
            "cannot `use` primitive type `int`; `use` only binds modules",
        ),
        (
            "use_primitive_as_path_prefix",
            "use int.sub\nfn main(): int { 0 }",
            "primitive type `int` is not a module",
        ),
        (
            "use_type_as_path_prefix",
            "mod a { pub type T [ pub x: int ] }\nuse a.T.sub\nfn main(): int { 0 }",
            "`a.T` is a type, not a module",
        ),
        (
            "use_func_as_path_prefix",
            "mod a { pub fn f(): int { 1 } }\nuse a.f.sub\nfn main(): int { 0 }",
            "`a.f` is a function, not a module",
        ),
        (
            "use_alias_is_primitive",
            "mod a { pub mod b {} }\nuse a.b as int\nfn main(): int { 0 }",
            "cannot bind `use` alias with primitive type name `int`",
        ),
        (
            "duplicate_use_binding_default",
            "mod a { pub mod b {} }\nmod c { pub mod b {} }\nuse a.b\nuse c.b\nfn main(): int { 0 }",
            "duplicate `use` binding `b`",
        ),
        (
            "duplicate_use_binding_alias",
            "mod a { pub mod b {} }\nmod c { pub mod d {} }\nuse a.b as m\nuse c.d as m\nfn main(): int { 0 }",
            "duplicate `use` binding `m`",
        ),
        (
            "use_conflicts_with_module",
            "mod a { pub mod b {} }\nmod b {}\nuse a.b\nfn main(): int { 0 }",
            "`use` binding `b` conflicts with module `b`",
        ),
        (
            "use_conflicts_with_type",
            "mod a { pub mod b {} }\ntype m [ x: int ]\nuse a.b as m\nfn main(): int { 0 }",
            "`use` binding `m` conflicts with type `m`",
        ),
        (
            "use_conflicts_with_function",
            "mod a { pub mod b {} }\nfn m(): int { 0 }\nuse a.b as m\nfn main(): int { 0 }",
            "`use` binding `m` conflicts with function `m`",
        ),
        (
            "use_does_not_reexport_from_module",
            "mod a { pub mod b { pub fn f(): int { 1 } } }\nmod app { use a.b as m }\nfn main(): int { app.m.f() }",
            "no module `m` in module `app`",
        ),
        (
            "self_cyclic_use_in_nested_module",
            "mod a { pub mod b {} }\nmod inner { use a.b as a }\nfn main(): int { 0 }",
            "cyclic `use` declaration involving `a`",
        ),
        (
            "mutual_cyclic_use",
            "use a.x as b\nuse b.y as a\nfn main(): int { 0 }",
            "cyclic `use` declaration involving `a`",
        ),
        (
            "use_alias_used_as_value",
            "mod a { pub mod b {} }\nuse a.b as m\nfn main(): int { let x: int = m\n 0 }",
            "cannot use module `m` as a value",
        ),
        (
            "use_alias_called_as_fn",
            "mod a { pub mod b {} }\nuse a.b as m\nfn main(): int { m() }",
            "cannot call module `m` as a function",
        ),
        (
            "use_alias_used_as_type",
            "mod a { pub mod b {} }\nuse a.b as m\nfn main(): int { let x: m = 0\n 0 }",
            "`m` is a module, not a type",
        ),
        (
            "use_alias_constructed_as_struct",
            "mod a { pub mod b {} }\nuse a.b as m\nfn main(): int { m[1]\n 0 }",
            "cannot construct module `m` with `[...]`",
        ),
        (
            "use_alias_in_size",
            "mod a { pub mod b {} }\nuse a.b as m\nfn main(): int { @size(m)\n 0 }",
            "`m` is a module, not a type or value",
        ),
        (
            "transitive_use_reexport_rejected",
            "mod x { pub mod y { pub fn f(): int { 1 } } }\nmod a { use x.y as y }\nuse a.y as z\nfn main(): int { 0 }",
            "no module `y` in module `a`",
        ),
        (
            "conflicting_extern_signature_across_modules",
            "mod A { pub extern fn malloc(size: ulng): ref byt }\nmod B { pub extern fn malloc(size: int): int }\nfn main(): int { 0 }",
            "conflicting `extern` declaration for `malloc`: signature does not match previous declaration",
        ),
        (
            "use_alias_in_for_loop_non_int_type",
            "mod a { pub mod b { pub type T [ pub x: int ] } }\nuse a.b as m\nfn main(): int { for i: m.T in 0..5 {}\n 0 }",
            "range loop variable must be an integer type, found `a.b.T`",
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
fn checks_order_independent_use_shadowing_and_matching_externs() {
    // `ROOT` has `mod sub`, while `inner` binds `use outer.sub as sub` AND uses `sub.deep`
    // *before* `use outer.sub as sub`. Resolution must stay order-independent and bind
    // `d` to `outer.sub.deep` rather than falling through to `ROOT.sub`.
    let typed = compile(
        "\
mod sub {
    pub mod deep {
        pub fn val(): int { 999 }
    }
}

mod outer {
    pub mod sub {
        pub mod deep {
            pub fn val(): int { 42 }
        }
    }
}

mod A {
    pub extern fn malloc(size: ulng): ref byt
}

mod B {
    pub extern fn malloc(size: ulng): ref byt
}

mod inner {
    use sub.deep as d
    use outer.sub as sub

    pub fn run(): int {
        d.val()
    }
}

fn main(): int {
    ref p1: byt = A.malloc(1)
    ref p2: byt = B.malloc(1)
    if p1.adr != null && p2.adr != null {
        inner.run()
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
