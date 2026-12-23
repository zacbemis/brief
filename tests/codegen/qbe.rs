use std::path::Path;

use brief::diag::SourceMap;
use brief::{compile_sources_to_qbe, compile_to_qbe};

const STR_SOURCE: &str = include_str!("../../std/str.brf");
const ARR_SOURCE: &str = include_str!("../../std/collections/arr.brf");
const VEC_SOURCE: &str = include_str!("../../std/collections/vec.brf");
const MEM_SOURCE: &str = include_str!("../../std/mem/memory.brf");

fn compile_with_str_to_qbe(path: &str, source: &str) -> String {
    let mut sources = SourceMap::new();
    sources.add_file(path, source);
    sources.add_file("std/str.brf", STR_SOURCE);
    compile_sources_to_qbe(&sources).unwrap()
}

fn compile_with_vec_to_qbe(path: &str, source: &str) -> String {
    let mut sources = SourceMap::new();
    sources.add_file(path, source);
    sources.add_file("std/collections/arr.brf", ARR_SOURCE);
    sources.add_file("std/collections/vec.brf", VEC_SOURCE);
    sources.add_file("std/mem/memory.brf", MEM_SOURCE);
    compile_sources_to_qbe(&sources).unwrap()
}

fn function_body<'a>(qbe: &'a str, signature: &str) -> &'a str {
    let start = qbe.find(signature).unwrap_or_else(|| {
        panic!(
            "missing `{signature}`:
{qbe}"
        )
    });
    let rest = &qbe[start..];
    let end = rest.find("\n}\n").expect("unterminated function");
    &rest[..end + 3]
}

#[test]
fn emits_core_ir_structure() {
    let qbe = compile_to_qbe(
        Path::new("add.brf"),
        "\
fn add(x: int, y: int): int {
    x + y
}

fn main(): int {
    let x: int = 10
    let y: int = 10
    add(x, y)
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function w $__brief_fn_add(w %p0, w %p1) {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    storew %p0, %l0
    storew %p1, %l1
    %t0 =w loadw %l0
    %t1 =w loadw %l1
    %t2 =w add %t0, %t1
    ret %t2
}

export function w $main() {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    storew 10, %l0
    storew 10, %l1
    %t0 =w loadw %l0
    %t1 =w loadw %l1
    %t2 =w call $__brief_fn_add(w %t0, w %t1)
    ret %t2
}
"
    );
}

#[test]
fn emits_control_flow_short_circuit_and_recursion_ir() {
    let qbe = compile_to_qbe(
        Path::new("cf.brf"),
        "\
fn noop(x: int): [] {
    if x > 0 {
        x += 1
    }
}

fn fact(n: int): int {
    if n <= 1 {
        ret 1
    }
    n * fact(n - 1)
}

fn main(): int {
    let acc: int = 0
    for i: int in 0..5 {
        if i > 1 && i < 4 {
            acc += fact(i)
        }
    }
    noop(acc)
    acc
}
",
    )
    .unwrap();

    assert!(
        qbe.contains("function $__brief_fn_noop(w %p0)"),
        "unit fn should have no QBE return type:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_fn_fact(w %p0)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("call $__brief_fn_fact("),
        "recursive call missing:\n{qbe}"
    );
    assert!(
        qbe.contains("call $__brief_fn_noop("),
        "unit call missing:\n{qbe}"
    );
    assert!(qbe.contains("jnz "), "conditional branch missing:\n{qbe}");
    assert!(qbe.contains("jmp @"), "unconditional jump missing:\n{qbe}");
    assert!(qbe.contains("csgtw "), "comparison missing:\n{qbe}");
}

#[test]
fn emits_primitive_widths_floats_conversions_and_strings() {
    let qbe = compile_with_str_to_qbe(
        "primitives.brf",
        "\
use std.Str

fn mix(a: byt, b: sht, c: usht, d: uint, e: lng, f: ulng, g: flt, h: dbl, s: Str): Str {
    let x: byt = a + 1
    let y: ulng = f / 2
    let z: dbl = @convert(dbl, g) + h
    let n: int = @convert(int, z)
    let ok: bln = s.eq(\"hi\") && x > 0 && y >= 0 && n == 0 && b < 0 && c > 0 && d > 0 && e < 0
    if ok { s } else { \"hi\" }
}

fn main(): int {
    let s: Str = mix(1, -1, 1, 1, -1, 4, 1.5, 2.5, \"hi\")
    if s.eq(\"hi\") { 0 } else { 1 }
}
",
    );
    assert!(
        qbe.contains("type :__brief_mty_3std_3Str = { l, l }\n"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("data $__brief_str_0 = align 1 { b \"hi\", b 0 }\n"),
        "qbe:\n{qbe}"
    );
    // String literal "hi" should be deduplicated into a single $__brief_str_0 symbol.
    assert!(!qbe.contains("$__brief_str_1"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("call $__brief_gfn_std_2eStr_2e_40str_5fliteral(l $__brief_str_0, l 2)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function :__brief_mty_3std_3Str $__brief_fn_mix(ub %p0, sh %p1, uh %p2, w %p3, l %p4, l %p5, s %p6, d %p7, :__brief_mty_3std_3Str %p8)"),
        "qbe:\n{qbe}"
    );
    assert!(qbe.contains("extub"), "qbe:\n{qbe}");
    assert!(qbe.contains("udiv"), "qbe:\n{qbe}");
    assert!(qbe.contains("exts"), "qbe:\n{qbe}");
    assert!(qbe.contains("dtosi"), "qbe:\n{qbe}");
    assert!(qbe.contains("hlt\n"), "qbe:\n{qbe}");
}

#[test]
fn escapes_string_data_and_avoids_redundant_aggregate_slots() {
    let qbe = compile_with_str_to_qbe(
        "strings.brf",
        "\
use std.Str

fn str0(): Str {
    let s: Str = \"hi\\n\\\"\\\\\"
    s
}

fn main(): int {
    let a: Str = str0()
    let b: Str = a
    if b.eq(\"hi\\n\\\"\\\\\") { 0 } else { 1 }
}
",
    );
    assert!(
        qbe.contains("data $__brief_str_0 = align 1 { b \"hi\", b 10, b \"\\\"\\\\\", b 0 }\n"),
        "qbe:\n{qbe}"
    );
    // `let s: Str = "..."` + tail `s` should need only a single `%l0` slot in `str0`.
    let str0_fn = qbe
        .split("function :__brief_mty_3std_3Str $__brief_fn_str0()")
        .nth(1)
        .unwrap()
        .split("\n}\n")
        .next()
        .unwrap();
    assert_eq!(str0_fn.matches("alloc8 16").count(), 1, "str0:\n{str0_fn}");
}

#[test]
fn emits_struct_types_topologically_and_direct_construction() {
    let qbe = compile_with_str_to_qbe(
        "structs.brf",
        "\
type Rect[
    tl: Point
    br: Point
    label: std.Str
    u: []
]
type Point[x: int, y: int]
type Empty[]

fn new(x: int, y: int): Point {
    Point[x, y]
}

fn sum(self: Point): int {
    self.x + self.y
}

fn main(): int {
    let p: Point = Point[1, 2]
    let e: Empty = Empty[]
    sum(p) + sum(new(3, 4))
}
",
    );

    // `std.Str`, `Point`, and `Rect` are emitted in dependency order;
    // zero-sized `Empty` and `u: []` omitted from QBE aggregate definitions.
    let str_pos = qbe
        .find("type :__brief_mty_3std_3Str = { l, l }\n")
        .expect("Str type");
    let point_pos = qbe
        .find("type :__brief_ty_Point = { w, w }\n")
        .expect("Point type");
    let rect_pos = qbe
        .find("type :__brief_ty_Rect = { :__brief_ty_Point, :__brief_ty_Point, :__brief_mty_3std_3Str }\n")
        .expect("Rect type");
    assert!(str_pos < rect_pos && point_pos < rect_pos, "qbe:\n{qbe}");
    assert!(!qbe.contains(":__brief_ty_Empty"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("function :__brief_ty_Point $__brief_fn_new(w %p0, w %p1)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_fn_sum(:__brief_ty_Point %p0)"),
        "qbe:\n{qbe}"
    );

    // Direct `let p: Point = Point[1, 2]` allocates only one 8-byte slot in `main` (no temp blit).
    let main_fn = qbe.split("export function w $main()").nth(1).unwrap();
    assert_eq!(main_fn.matches("alloc4 8").count(), 1, "main:\n{main_fn}");
}

#[test]
fn emits_ref_abi_recursive_struct_null_and_scaled_ptr_arith() {
    let qbe = compile_to_qbe(
        Path::new("pointers.brf"),
        "\
type Node [
    val: int
    ref next: Node
]

fn pick(ref a: int, ref b: int): ref int {
    if a > b {
        ret a
    }
    b
}

fn main(): int {
    let x: int = 10
    ref r: int = x
    r.adr += 3
    ref empty: int = null
    if empty.adr != null {
        ret 1
    }
    let n: Node = Node[x, null]
    pick(r, r)
    n.val
}
",
    )
    .unwrap();

    assert!(
        qbe.contains("type :__brief_ty_Node = { w, l }\n"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function l $__brief_fn_pick(l %p0, l %p1)"),
        "qbe:\n{qbe}"
    );
    // `r.adr += 3` on `ref int` scales 3 * 4 = 12 bytes.
    assert!(qbe.contains("add %t"), "qbe:\n{qbe}");
    assert!(qbe.contains(", 12\n"), "qbe:\n{qbe}");
    // `ref empty: int = null` and `empty.adr != null`.
    assert!(qbe.contains("storel 0, %l"), "qbe:\n{qbe}");
    assert!(qbe.contains("cnel %t"), "qbe:\n{qbe}");
}

#[test]
fn emits_extern_calls_with_c_symbols_and_subword_abi() {
    let qbe = compile_to_qbe(
        Path::new("extern.brf"),
        "\
extern fn malloc(size: ulng): ref byt
extern fn memset(ref dst: byt, c: int, n: ulng): ref byt
extern fn free(ref memory: byt)
extern fn get_byt(x: byt): byt
extern fn get_bln(x: bln): bln
extern fn get_sht(x: sht): sht
extern fn get_usht(x: usht): usht
extern fn never_called(x: int): int

fn main(): int {
    ref mem: byt = malloc(8)
    memset(mem, 65, 8)
    let a: byt = get_byt(1)
    let b: bln = get_bln(true)
    let c: sht = get_sht(-2)
    let d: usht = get_usht(3)
    free(mem)
    if b { @convert(int, a) + @convert(int, c) + @convert(int, d) } else { 0 }
}
",
    )
    .unwrap();

    // Extern declarations emit direct C symbols with no function bodies and no `__brief_fn_` prefix.
    assert!(!qbe.contains("$__brief_fn_malloc"), "qbe:\n{qbe}");
    assert!(!qbe.contains("function l $malloc"), "qbe:\n{qbe}");
    assert!(!qbe.contains("never_called"), "qbe:\n{qbe}");
    assert!(qbe.contains("=l call $malloc(l 8)\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("call $free(l %t"), "qbe:\n{qbe}");

    // Discarded `memset(...)` returning `ref byt` must NOT emit a `loadub` dereference.
    assert!(qbe.contains("=l call $memset("), "qbe:\n{qbe}");
    assert!(!qbe.contains("loadub %t"), "qbe:\n{qbe}");

    // Subword C ABI returns emit ABI return types followed by sign/zero extension.
    assert!(qbe.contains("=ub call $get_byt(ub 1)\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("=ub call $get_bln(ub 1)\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("=sh call $get_sht(sh -2)\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("=uh call $get_usht(uh 3)\n"), "qbe:\n{qbe}");
    assert_eq!(qbe.matches("=w extub %t").count(), 2, "qbe:\n{qbe}");
    assert_eq!(qbe.matches("=w extsh %t").count(), 1, "qbe:\n{qbe}");
    assert_eq!(qbe.matches("=w extuh %t").count(), 1, "qbe:\n{qbe}");
}

#[test]
fn emits_module_mangled_symbols_and_raw_extern_symbols() {
    let qbe = compile_to_qbe(
        Path::new("modules.brf"),
        "\
mod A {
    pub type t [
        pub d: Dep.t
    ]
    pub type Empty []

    pub mod B {
        pub type t [
            pub v: int
        ]
        pub fn c(): int { 1 }
    }

    pub fn B_c(): int { 2 }
}

mod A_B {
    pub type t [
        pub v: int
    ]
    pub fn c(): int { 3 }
}

mod Dep {
    pub type t [
        pub x: int
    ]
}

mod LibC {
    pub extern fn malloc(size: ulng): ref byt
    pub extern fn free(ref memory: byt)
    pub extern fn get_u8(): byt
}

fn A_B_c(): int { 4 }

fn main(): int {
    let a: A.t = A.t[Dep.t[10]]
    let ab: A.B.t = A.B.t[20]
    let u: A_B.t = A_B.t[30]
    ref mem: byt = LibC.malloc(4)
    let byte: byt = LibC.get_u8()
    LibC.free(mem)
    a.d.x + ab.v + u.v + A.B.c() + A.B_c() + A_B.c() + A_B_c() + @convert(int, byte)
}
",
    )
    .unwrap();

    // Cross-module dependency order: `Dep.t` must be emitted before `A.t`; zero-sized `A.Empty` omitted.
    let dep_t_pos = qbe
        .find("type :__brief_mty_3Dep_1t = { w }\n")
        .unwrap_or_else(|| panic!("missing Dep.t:\n{qbe}"));
    let a_t_pos = qbe
        .find("type :__brief_mty_1A_1t = { :__brief_mty_3Dep_1t }\n")
        .unwrap_or_else(|| panic!("missing A.t:\n{qbe}"));
    assert!(dep_t_pos < a_t_pos, "Dep.t must precede A.t:\n{qbe}");
    assert!(!qbe.contains("Empty"), "qbe:\n{qbe}");

    // Injective mangling separates `A.B.t` from `A_B.t`, and `A.B.c` / `A.B_c` / `A_B.c` / `A_B_c`.
    assert!(
        qbe.contains("type :__brief_mty_1A_1B_1t = { w }\n"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("type :__brief_mty_3A_B_1t = { w }\n"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_mfn_1A_1B_1c()"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_mfn_1A_3B_c()"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_mfn_3A_B_1c()"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_fn_A_B_c()"),
        "qbe:\n{qbe}"
    );

    // `extern fn` inside a module still emits raw unmangled C symbols and subword normalization.
    assert!(qbe.contains("=l call $malloc(l 4)\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("call $free(l %t"), "qbe:\n{qbe}");
    assert!(qbe.contains("=ub call $get_u8()\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("=w extub %t"), "qbe:\n{qbe}");
    assert!(!qbe.contains("LibC"), "qbe:\n{qbe}");
}

#[test]
fn emits_unnamed_record_layout_and_offsets() {
    let qbe = compile_to_qbe(
        Path::new("unnamed.brf"),
        "\
type Pair [
    int
    []
    lng
]

fn main(): int {
    let p: Pair = Pair[10, [], 20]
    p.0 + @convert(int, p.2)
}
",
    )
    .unwrap();

    // Zero-sized unnamed `[]` field is omitted from the QBE aggregate layout; `lng` sits at offset 8.
    assert!(
        qbe.contains("type :__brief_ty_Pair = { w, l }\n"),
        "qbe:\n{qbe}"
    );
    assert!(qbe.contains("add %l0, 8\n"), "qbe:\n{qbe}");
}

#[test]
fn emits_compiler_builtins_cleanly() {
    let qbe = compile_with_str_to_qbe(
        "builtins.brf",
        "\
type Padded [
    a: byt
    b: lng
]

extern fn malloc(size: ulng): ref byt
extern fn free(ref memory: byt)

fn never_called(): int { 99 }

fn main(): int {
    let s: ulng = @size(Padded)
    let a: ulng = @align(Padded)
    let u: ulng = @size({ never_called() }) + @size({ let text: std.Str = \"never_interned\"\n text })
    ref mem: byt = malloc(s)
    if mem.adr == null {
        @trap()
    }
    ref p: Padded = @cast(Padded, mem.adr)
    p.a = @convert(byt, a)
    let res: int = @convert(int, p.a) + @convert(int, u)
    free(@cast(byt, p.adr))
    res
}
",
    );

    // `@size(Padded)` = 16, `@align(Padded)` = 8, `@size(never_called())` = 4, `@size(Str)` = 16.
    assert!(qbe.contains("storel 16, %l0\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("storel 8, %l1\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("add 4, 16\n"), "qbe:\n{qbe}");

    // Unevaluated `@size(...)` operands must not emit calls or intern string data.
    assert!(
        !qbe.contains("call $__brief_fn_never_called"),
        "qbe:\n{qbe}"
    );
    assert!(!qbe.contains("never_interned"), "qbe:\n{qbe}");
    assert!(
        !qbe.contains("call $__brief_gfn_std_2eStr_2e_40str_5fliteral("),
        "qbe:\n{qbe}"
    );

    // `@trap()` lowers to QBE `hlt`.
    assert!(qbe.contains("    hlt\n"), "qbe:\n{qbe}");
}

#[test]
fn emits_constant_stack_allocations_in_the_entry_block() {
    let qbe = compile_to_qbe(
        Path::new("stack_constant.brf"),
        r#"
fn main(): int {
    ref ints: int = @stack(int, 16)
    ref doubles: dbl = @stack(dbl, 3)
    ref empty: int = @stack(int, 0)
    let layout: ulng = @size(@stack(int, 16)) + @align(@stack(dbl, 3))
    0
}
"#,
    )
    .unwrap();

    let allocs: Vec<_> = qbe
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("%t") && line.contains(" =l alloc"))
        .filter_map(|line| line.split_once(" =l ").map(|(_, alloc)| alloc))
        .collect();
    assert_eq!(allocs, ["alloc4 64", "alloc8 24"], "qbe:\n{qbe}");
    assert_eq!(
        qbe.lines().filter(|line| line.starts_with('@')).count(),
        1,
        "qbe:\n{qbe}"
    );
    assert!(qbe.contains("storel 0, %l2\n"), "qbe:\n{qbe}");
    assert!(qbe.contains("add 8, 8\n"), "qbe:\n{qbe}");
}

#[test]
fn emits_guarded_dynamic_stack_allocations() {
    let qbe = compile_to_qbe(
        Path::new("stack_dynamic.brf"),
        r#"
fn allocate(n: ulng): bln {
    ref ints: int = @stack(int, n)
    ref doubles: dbl = @stack(dbl, n)
    ints.adr == null && doubles.adr == null
}

fn main(): int {
    if allocate(0) { 0 } else { 1 }
}
"#,
    )
    .unwrap();

    assert_eq!(qbe.matches(" =w ceql ").count(), 4, "qbe:\n{qbe}");
    assert!(qbe.contains(" =w cugtl "), "qbe:\n{qbe}");
    assert!(qbe.contains(", 536870907\n"), "qbe:\n{qbe}");
    assert!(qbe.contains(", 268435453\n"), "qbe:\n{qbe}");
    assert_eq!(qbe.matches("    hlt\n").count(), 2, "qbe:\n{qbe}");
    assert_eq!(qbe.matches(" =l mul ").count(), 2, "qbe:\n{qbe}");
    assert!(qbe.contains(" =l alloc4 %t"), "qbe:\n{qbe}");
    assert!(qbe.contains(" =l alloc8 %t"), "qbe:\n{qbe}");
}

#[test]
fn emits_multifile_program_with_merged_modules_and_shared_strings() {
    let mut sources = SourceMap::new();
    sources.add_file(
        "main.brf",
        "\
fn main(): int {
    let same: bln = Std.Io.greeting().eq(\"hello\")
    if same {
        Std.Math.add(20, 22)
    } else {
        0
    }
}
",
    );
    sources.add_file(
        "std/math.brf",
        "\
mod Std {
    pub mod Math {
        pub fn add(a: int, b: int): int { a + b }
    }
}
",
    );
    sources.add_file(
        "std/io.brf",
        "\
mod Std {
    pub mod Io {
        pub fn greeting(): std.Str { \"hello\" }
    }
}
",
    );
    sources.add_file("std/str.brf", STR_SOURCE);

    let qbe = compile_sources_to_qbe(&sources).unwrap();
    assert!(qbe.contains("export function w $main()"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("function w $__brief_mfn_3Std_4Math_3add(w %p0, w %p1)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function :__brief_mty_3std_3Str $__brief_mfn_3Std_2Io_8greeting()"),
        "qbe:\n{qbe}"
    );
    // Identical string literal across files is interned once.
    assert_eq!(qbe.matches("data $__brief_str_").count(), 1, "qbe:\n{qbe}");
}

#[test]
fn emits_valid_injective_qbe_symbols_for_parameterized_modules() {
    let qbe = compile_to_qbe(
        Path::new("generics.brf"),
        r#"
mod Point {
    pub type t [
        pub x: int
        pub y: int
    ]
}

mod Vec(T: Any) {
    pub type t [
        pub ref data: T
        pub len: ulng
    ]

    pub fn empty(): t {
        t[null, 0]
    }
}

mod Pair(A: Any, B: Any) {
    pub type t [
        pub first: A
        pub second: B
    ]

    pub fn make(a: A, b: B): t {
        t[a, b]
    }
}

mod IntVec = Vec(int)

fn main(): int {
    let v1: IntVec.t = Vec(int).empty()
    let v2: Vec(Point.t).t = Vec(Point.t).empty()
    let p: Pair(int, []).t = Pair(int, []).make(42, [])
    @convert(int, v1.len + v2.len) + p.first
}
"#,
    )
    .unwrap();

    // Generic types and functions use injective hex-escaped `__brief_gty_` / `__brief_gfn_` names.
    assert!(
        qbe.contains("type :__brief_gty_Vec_28int_29_2et ="),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("type :__brief_gty_Vec_28Point_2et_29_2et ="),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("type :__brief_gty_Pair_28int_2c_20_5b_5d_29_2et ="),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function :__brief_gty_Vec_28int_29_2et $__brief_gfn_Vec_28int_29_2eempty()"),
        "qbe:\n{qbe}"
    );
    // `IntVec` and `Vec(int)` share one canonical monomorphized definition.
    assert_eq!(
        qbe.matches("function :__brief_gty_Vec_28int_29_2et $__brief_gfn_Vec_28int_29_2eempty()")
            .count(),
        1,
        "qbe:\n{qbe}"
    );
}

#[test]
fn emits_c_entry_wrapper_for_main_with_cli_args() {
    let mut sources = SourceMap::new();
    sources.add_file(
        "main.brf",
        r#"
use std.Arr
use std.Str

fn unused(): int { 9 }

fn main(args: Arr(Str)): int {
    @convert(int, args.len())
}
"#,
    );
    let qbe = brief::compile_sources_with_std_to_qbe(&mut sources).unwrap();

    assert!(
        qbe.contains("function w $__brief_fn_main(:__brief_gty_std_2eArr_28std_2eStr_29 %p0)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("export function w $main(w %argc, l %argv)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("call $__brief_fn_main(:__brief_gty_std_2eArr_28std_2eStr_29 %args)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function :__brief_mty_3std_3Str $__brief_mfn_3std_3Str_4from(l %p0, l %p1)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains(
            "function :__brief_gty_std_2eArr_28std_2eStr_29 $__brief_gfn_std_2eArr_28std_2eStr_29_2efrom(l %p0, l %p1)"
        ),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("call $__brief_mfn_3std_3Str_4from(l %cstr, l %slen)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains(
            "call $__brief_gfn_std_2eArr_28std_2eStr_29_2efrom(l %final_buf, l %final_len)"
        ),
        "qbe:\n{qbe}"
    );
    assert!(!qbe.contains("__brief_fn_unused"), "qbe:\n{qbe}");
}

#[test]
fn prunes_unreachable_functions_and_unused_strings() {
    let qbe = compile_with_str_to_qbe(
        "dce.brf",
        r#"
use std.Str

fn unused(): Str { "dead-string" }
fn also_unused(): int { @convert(int, unused().len()) }

fn main(): int {
    let s: Str = "live-string"
    if s == "live-string" { 0 } else { 1 }
}
"#,
    );

    assert!(!qbe.contains("__brief_fn_unused"), "qbe:\n{qbe}");
    assert!(!qbe.contains("__brief_fn_also_unused"), "qbe:\n{qbe}");
    assert!(!qbe.contains("dead-string"), "qbe:\n{qbe}");
    // Unused strings are skipped without renumbering the live string symbol.
    assert!(!qbe.contains("$__brief_str_0"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("data $__brief_str_1 = align 1 { b \"live-string\", b 0 }"),
        "qbe:\n{qbe}"
    );
    assert!(qbe.contains("$__brief_str_1, l 11"), "qbe:\n{qbe}");
}

#[test]
fn elides_redundant_struct_and_parameter_copies() {
    let qbe = compile_with_vec_to_qbe(
        "copies.brf",
        r#"
use std.Arr
use std.memory
use std.Vec

type Point[x: int, y: int]

fn sum(self: Point): int {
    self.x + self.y
}

fn mutate(self: Point): int {
    self.x = 99
    self.x + self.y
}

fn main(): int {
    let v: Vec(int) = Vec(int).new()
    v.add(1)
    let n: ulng = v.len()
    let x: int = v.(0)
    let p: Point = Point[10, 20]
    let s: int = sum(p) + mutate(p)
    @convert(int, n) + x + s
}
"#,
    );

    let sum = function_body(&qbe, "function w $__brief_fn_sum(:__brief_ty_Point %p0) {");
    assert!(!sum.contains("blit "), "sum:\n{sum}");
    assert!(!sum.contains("alloc"), "sum:\n{sum}");
    assert!(sum.contains("loadw %p0"), "sum:\n{sum}");
    assert!(sum.contains("add %p0, 4"), "sum:\n{sum}");

    let mutate = function_body(
        &qbe,
        "function w $__brief_fn_mutate(:__brief_ty_Point %p0) {",
    );
    assert!(!mutate.contains("blit "), "mutate:\n{mutate}");
    assert!(!mutate.contains("alloc"), "mutate:\n{mutate}");
    // Writes go through the callee-owned QBE parameter storage directly.
    assert!(mutate.contains("storew 99, %p0"), "mutate:\n{mutate}");

    let len = function_body(
        &qbe,
        "function l $__brief_gfn_std_2eVec_28int_29_2elen(:__brief_gty_std_2eVec_28int_29 %p0) {",
    );
    assert!(!len.contains("blit "), "len:\n{len}");
    assert!(!len.contains("alloc8 24"), "len:\n{len}");

    let index = function_body(
        &qbe,
        "function l $__brief_gfn_std_2eVec_28int_29_2e_40index(:__brief_gty_std_2eVec_28int_29 %p0, l %p1) {",
    );
    assert!(!index.contains("blit "), "index:\n{index}");
    assert!(!index.contains("alloc8 24"), "index:\n{index}");

    let main = function_body(&qbe, "export function w $main() {");
    // Only the `let v = Vec.new()` initialization needs a blit; call
    // arguments, receivers, and indexing use the source address directly.
    assert_eq!(main.matches("blit ").count(), 1, "main:\n{main}");
    assert!(
        main.contains(
            "call $__brief_gfn_std_2eVec_28int_29_2elen(:__brief_gty_std_2eVec_28int_29 %l0)"
        ),
        "main:\n{main}"
    );
    assert!(
        main.contains(
            "call $__brief_gfn_std_2eVec_28int_29_2e_40index(:__brief_gty_std_2eVec_28int_29 %l0, l 0)"
        ),
        "main:\n{main}"
    );
    assert!(
        main.contains("call $__brief_fn_sum(:__brief_ty_Point %l"),
        "main:\n{main}"
    );
    assert!(
        main.contains("call $__brief_fn_mutate(:__brief_ty_Point %l"),
        "main:\n{main}"
    );
}
