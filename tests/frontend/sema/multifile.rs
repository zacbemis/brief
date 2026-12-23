use brief::check_sources;
use brief::diag::SourceMap;
use brief::types::TypeId;

fn sources_from(files: &[(&str, &str)]) -> SourceMap {
    let mut map = SourceMap::new();
    for (path, src) in files {
        map.add_file(*path, *src);
    }
    map
}

fn check_multi_err(files: &[(&str, &str)]) -> String {
    let map = sources_from(files);
    let err = check_sources(&map).unwrap_err();
    map.format_error(&err)
}

#[test]
fn checks_multifile_resolution_module_merging_and_cross_file_recursion() {
    let files = [
        (
            "main.brf",
            "\
fn main(): int {
    let p: Std.Math.Vec2 = Std.Math.make(3, 4)
    let sum: int = Std.Math.sum(p) + Std.Math.double(sum_pair(Pair[1, 2]))
    let a: Even.Node = Even.Node[1, null]
    let b: Odd.Node = Odd.Node[2, a]
    let sz: ulng = @size(Std.Math.Vec2) + @align(Std.Io.Tag)
    if Even.is_even(6) && Odd.is_odd(5) {
        sum + b.val + b.next.val + @convert(int, sz) + Std.Io.tag_val(Std.Io.Tag[7])
    } else {
        0
    }
}
",
        ),
        (
            "std/math_types.brf",
            "\
type Pair [
    int
    int
]

mod Std {
    pub mod Math {
        pub type Vec2 [
            pub x: int
            pub y: int
        ]

        pub fn make(x: int, y: int): Vec2 {
            Vec2[x, y]
        }
    }
}
",
        ),
        (
            "std/math_ops.brf",
            "\
fn sum_pair(p: Pair): int {
    p.0 + p.1
}

// Reopens both `Std` and nested `Std.Math` from another file.
mod Std {
    pub mod Math {
        pub fn sum(v: Vec2): int {
            v.x + v.y
        }

        pub fn double(n: int): int {
            let v: Vec2 = make(n, n)
            sum(v)
        }
    }
}
",
        ),
        (
            "std/io.brf",
            "\
// Reopens `Std` to add a sibling module `Io` that accesses `Math` via enclosing `Std`.
mod Std {
    pub mod Io {
        pub type Tag [
            pub v: int
        ]

        pub fn tag_val(t: Tag): int {
            Math.double(t.v)
        }
    }
}
",
        ),
        (
            "even.brf",
            "\
mod Even {
    pub type Node [
        pub val: int
        pub ref next: Odd.Node
    ]

    pub fn is_even(n: int): bln {
        if n == 0 { true } else { Odd.is_odd(n - 1) }
    }
}
",
        ),
        (
            "odd.brf",
            "\
mod Odd {
    pub type Node [
        pub val: int
        pub ref next: Even.Node
    ]

    pub fn is_odd(n: int): bln {
        if n == 0 { false } else { Even.is_even(n - 1) }
    }
}
",
        ),
        ("empty.brf", "// comment-only file\n"),
    ];

    // Forward order (`main.brf` first) and reversed order (`main.brf` last) both succeed.
    let typed = check_sources(&sources_from(&files)).unwrap();
    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );

    let mut reversed = files.to_vec();
    reversed.reverse();
    let typed_rev = check_sources(&sources_from(&reversed)).unwrap();
    assert_eq!(
        typed_rev.functions[typed_rev.main_id.index()].return_type,
        TypeId::INT
    );
}

#[test]
fn reports_accurate_file_locations_for_multifile_errors() {
    for (name, files, expected_prefix, expected_msg) in [
        (
            "lex_error_in_second_file",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                ("std/memory.brf", "fn ok(): int {\n    1 $ 2\n}\n"),
            ],
            "std/memory.brf:2:7: error:",
            "unexpected character `$`",
        ),
        (
            "parse_error_in_second_file",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                ("std/io.brf", "fn broken( {\n    0\n}\n"),
            ],
            "std/io.brf:1:12: error:",
            "expected parameter name",
        ),
        (
            "chained_field_index_overflow_in_second_file",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                (
                    "std/tuple.brf",
                    "type P [ int ]\nfn bad(p: P): int {\n    p.99999999999999999999999.0\n}\n",
                ),
            ],
            "std/tuple.brf:3:7: error:",
            "field index `99999999999999999999999` out of range",
        ),
        (
            "type_error_in_second_file",
            vec![
                ("main.brf", "fn main(): int { helper() }\n"),
                ("std/helper.brf", "fn helper(): int {\n    true\n}\n"),
            ],
            "std/helper.brf:1:18: error:",
            "function `helper` expects return type `int`, got `bln`",
        ),
        (
            "duplicate_main_across_files",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                ("other.brf", "\nfn main(): int { 1 }\n"),
            ],
            "other.brf:2:4: error:",
            "duplicate function `main`",
        ),
        (
            "duplicate_fn_inside_merged_module",
            vec![
                ("main.brf", "fn main(): int { Std.f() }\n"),
                ("std/a.brf", "mod Std {\n    pub fn f(): int { 1 }\n}\n"),
                ("std/b.brf", "mod Std {\n    pub fn f(): int { 2 }\n}\n"),
            ],
            "std/b.brf:2:12: error:",
            "duplicate function `f`",
        ),
        (
            "duplicate_type_across_files",
            vec![
                ("main.brf", "type Point [ x: int ]\nfn main(): int { 0 }\n"),
                ("std/geo.brf", "type Point [ y: int ]\n"),
            ],
            "std/geo.brf:1:6: error:",
            "duplicate type `Point`",
        ),
        (
            "mod_collides_with_type_across_files",
            vec![
                ("main.brf", "mod Box {}\nfn main(): int { 0 }\n"),
                ("std/box.brf", "type Box [ x: int ]\n"),
            ],
            "std/box.brf:1:6: error:",
            "cannot define type with module name `Box`",
        ),
        (
            "reopened_module_duplicated_in_second_file",
            vec![
                ("main.brf", "mod Std {}\nfn main(): int { 0 }\n"),
                ("std/dup.brf", "mod Std {}\nmod Std {}\n"),
            ],
            "std/dup.brf:2:5: error:",
            "duplicate module `Std`",
        ),
        (
            "cross_file_recursive_value_cycle",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                ("a.brf", "type A [ b: B ]\n"),
                ("b.brf", "type B [ a: A ]\n"),
            ],
            "a.brf:1:6: error:",
            "recursive type `A` has infinite size",
        ),
        (
            "cross_file_ref_to_zero_sized",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                ("empty.brf", "type Empty []\n"),
                ("bad.brf", "type Bad [\n    ref e: Empty\n]\n"),
            ],
            "bad.brf:2:12: error:",
            "cannot create reference to zero-sized type `Empty`",
        ),
        (
            "wrong_main_return_type_in_non_first_file",
            vec![
                ("std/a.brf", "fn helper(): int { 1 }\n"),
                ("entry.brf", "fn main(): bln { true }\n"),
            ],
            "entry.brf:1:12: error:",
            "`main` function must return `int`, got `bln`",
        ),
        (
            "missing_main_across_multiple_files",
            vec![
                ("std/a.brf", "fn a(): int { 1 }\n"),
                ("std/b.brf", "fn b(): int { 2 }\n"),
            ],
            "error:",
            "missing `main` function",
        ),
    ] {
        let err = check_multi_err(&files);
        assert!(
            err.starts_with(expected_prefix),
            "case `{name}`: expected prefix `{expected_prefix}`, got: {err}"
        );
        assert!(
            err.contains(expected_msg),
            "case `{name}`: expected `{expected_msg}`, got: {err}"
        );
    }
}

#[test]
fn isolates_use_bindings_per_file_and_scope() {
    // Two different files can bind the same alias `m` to different modules cleanly,
    // and `use` in one file works across CLI file orderings.
    let files = [
        (
            "main.brf",
            "\
use std.memory as m
use std.io.helpers as H

fn main(): int {
    m.alloc_val() + H.tag() + other_val()
}
",
        ),
        (
            "other.brf",
            "\
use std.io as m

fn other_val(): int {
    m.read_val()
}
",
        ),
        (
            "std/memory.brf",
            "\
mod std {
    pub mod memory {
        pub fn alloc_val(): int { 10 }
    }
}
",
        ),
        (
            "std/io.brf",
            "\
use std.memory as mem

mod std {
    pub mod io {
        pub fn read_val(): int { mem.alloc_val() + 2 }

        pub mod helpers {
            pub fn tag(): int { 30 }
        }
    }
}
",
        ),
    ];

    let typed = check_sources(&sources_from(&files)).unwrap();
    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );

    let mut reversed = files.to_vec();
    reversed.reverse();
    let typed_rev = check_sources(&sources_from(&reversed)).unwrap();
    assert_eq!(
        typed_rev.functions[typed_rev.main_id.index()].return_type,
        TypeId::INT
    );

    // `use` bindings MUST NOT leak across files, even inside a reopened module.
    for (name, files, expected_prefix, expected_msg) in [
        (
            "root_use_does_not_leak_to_other_file",
            vec![
                (
                    "main.brf",
                    "use std.memory as mem\nfn main(): int { mem.val() + other() }\n",
                ),
                ("other.brf", "fn other(): int {\n    mem.val()\n}\n"),
                (
                    "std/memory.brf",
                    "mod std { pub mod memory { pub fn val(): int { 1 } } }\n",
                ),
            ],
            "other.brf:2:5: error:",
            "unknown module `mem`",
        ),
        (
            "reopened_module_use_does_not_leak_to_other_file",
            vec![
                (
                    "main.brf",
                    "fn main(): int { std.use_mem() + std.leak() }\n",
                ),
                (
                    "std/a.brf",
                    "mod std {\n    use std.memory as mem\n    pub fn use_mem(): int { mem.val() }\n}\n",
                ),
                (
                    "std/b.brf",
                    "mod std {\n    pub fn leak(): int {\n        mem.val()\n    }\n}\n",
                ),
                (
                    "std/memory.brf",
                    "mod std { pub mod memory { pub fn val(): int { 1 } } }\n",
                ),
            ],
            "std/b.brf:3:9: error:",
            "unknown module `mem`",
        ),
        (
            "cross_file_use_error_reports_offending_file",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                (
                    "std/bad.brf",
                    "mod std { pub mod memory { pub fn alloc(): int { 1 } } }\nuse std.memory.alloc as a\n",
                ),
            ],
            "std/bad.brf:2:16: error:",
            "cannot `use` function `std.memory.alloc`; `use` only binds modules",
        ),
        (
            "cross_file_use_conflicts_with_root_fn_in_other_file",
            vec![
                ("main.brf", "use std.memory as mem\nfn main(): int { 0 }\n"),
                ("other.brf", "fn mem(): int { 1 }\n"),
                ("std/memory.brf", "mod std { pub mod memory {} }\n"),
            ],
            "main.brf:1:19: error:",
            "`use` binding `mem` conflicts with function `mem`",
        ),
        (
            "cross_file_conflicting_extern_signature",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                ("std/a.brf", "mod A { pub extern fn free(ref p: byt) }\n"),
                (
                    "std/b.brf",
                    "mod B {\n    pub extern fn free(p: int): int\n}\n",
                ),
            ],
            "std/b.brf:2:19: error:",
            "conflicting `extern` declaration for `free`: signature does not match previous declaration",
        ),
        (
            "cross_file_recursive_value_cycle_through_use_aliases",
            vec![
                ("main.brf", "fn main(): int { 0 }\n"),
                (
                    "a.brf",
                    "use BMod.Sub as BS\nmod AMod {\n    pub type A [ pub b: BS.B ]\n}\n",
                ),
                (
                    "b.brf",
                    "use AMod as AM\nmod BMod {\n    pub mod Sub {\n        pub type B [ pub a: AM.A ]\n    }\n}\n",
                ),
            ],
            "a.brf:3:14: error:",
            "recursive type `AMod.A` has infinite size",
        ),
    ] {
        let err = check_multi_err(&files);
        assert!(
            err.starts_with(expected_prefix),
            "case `{name}`: expected prefix `{expected_prefix}`, got: {err}"
        );
        assert!(
            err.contains(expected_msg),
            "case `{name}`: expected `{expected_msg}`, got: {err}"
        );
    }

    // Reopened `mod std` across 3 files + `use`-only file + cross-file recursive `ref` via `use`.
    let complex_files = [
        (
            "std/a.brf",
            "mod std { pub mod a { pub fn x(): int { 10 } } }\n",
        ),
        (
            "std/b.brf",
            "mod std { pub mod b { pub fn y(): int { 32 } } }\n",
        ),
        (
            "std/facade.brf",
            "mod std {\n    use a as xmod\n    use b as ymod\n    pub fn sum(): int { xmod.x() + ymod.y() }\n}\n",
        ),
        ("only_use.brf", "use std.a as unused_alias\n"),
        (
            "node_a.brf",
            "use NodeB as NB\nmod NodeA {\n    pub type t [ pub val: int, pub ref next: NB.t ]\n}\n",
        ),
        (
            "node_b.brf",
            "use NodeA as NA\nmod NodeB {\n    pub type t [ pub val: int, pub ref next: NA.t ]\n}\n",
        ),
        (
            "main.brf",
            "use NodeA as A\nuse NodeB as B\nfn main(): int {\n    let b: B.t = B.t[1, null]\n    let a: A.t = A.t[2, b]\n    std.sum() + a.val + a.next.val\n}\n",
        ),
    ];
    let typed = check_sources(&sources_from(&complex_files)).unwrap();
    assert_eq!(
        typed.functions[typed.main_id.index()].return_type,
        TypeId::INT
    );
}

#[test]
fn private_items_are_shared_across_files_of_the_same_module() {
    let map = sources_from(&[
        ("main.brf", "fn main(): int { Lib.public() }\n"),
        ("lib_a.brf", "mod Lib { fn helper(): int { 1 } }\n"),
        (
            "lib_b.brf",
            "mod Lib { pub fn public(): int { helper() } }\n",
        ),
    ]);
    check_sources(&map).unwrap();

    let err = check_multi_err(&[
        ("main.brf", "fn main(): int { Lib.helper() }\n"),
        ("lib.brf", "mod Lib { fn helper(): int { 1 } }\n"),
    ]);
    assert!(err.contains("`Lib.helper` is private"), "{err}");

    let err = check_multi_err(&[
        (
            "main.brf",
            "mod Lib { mod Inner {} }\nfn main(): int { 0 }\n",
        ),
        ("lib.brf", "mod Lib { pub mod Inner {} }\n"),
    ]);
    assert!(
        err.contains("module `Inner` must be declared `pub` in every file or in none"),
        "{err}"
    );
}
