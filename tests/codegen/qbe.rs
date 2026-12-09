use std::path::Path;

use brief::compile_to_qbe;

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
    let qbe = compile_to_qbe(
        Path::new("primitives.brf"),
        "\
fn mix(a: byt, b: sht, c: usht, d: uint, e: lng, f: ulng, g: flt, h: dbl, s: str): str {
    let x: byt = a + 1
    let y: ulng = f / 2
    let z: dbl = dbl(g) + h
    let n: int = int(z)
    let ok: bln = s == \"hi\" && x > 0 && y >= 0 && n == 0 && b < 0 && c > 0 && d > 0 && e < 0
    if ok { s } else { \"hi\" }
}

fn main(): int {
    let s: str = mix(1, -1, 1, 1, -1, 4, 1.5, 2.5, \"hi\")
    if s == \"hi\" { 0 } else { 1 }
}
",
    )
    .unwrap();
    assert!(qbe.contains("type :str = { l, l }\n"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("data $__brief_str_0 = align 1 { b \"hi\", b 0 }\n"),
        "qbe:\n{qbe}"
    );
    // String literal "hi" should be deduplicated into a single $__brief_str_0 symbol.
    assert!(!qbe.contains("$__brief_str_1"), "qbe:\n{qbe}");
    // String equality uses a single shared runtime helper rather than inlining loops.
    assert_eq!(qbe.matches("function w $__brief_rt_str_eq").count(), 1);
    assert!(
        qbe.contains("function :str $__brief_fn_mix(ub %p0, sh %p1, uh %p2, w %p3, l %p4, l %p5, s %p6, d %p7, :str %p8)"),
        "qbe:\n{qbe}"
    );
    assert!(qbe.contains("extub"), "qbe:\n{qbe}");
    assert!(qbe.contains("udiv"), "qbe:\n{qbe}");
    assert!(qbe.contains("exts"), "qbe:\n{qbe}");
    assert!(qbe.contains("dtosi"), "qbe:\n{qbe}");
    assert!(qbe.contains("hlt\n"), "qbe:\n{qbe}");
}

#[test]
fn isolates_user_symbols_from_internal_str_symbols_and_avoids_redundant_str_slots() {
    let qbe = compile_to_qbe(
        Path::new("sym.brf"),
        "\
fn str0(): str {
    let s: str = \"hi\\n\\\"\\\\\"
    s
}

fn main(): int {
    let a: str = str0()
    let b: str = a
    if b == \"hi\\n\\\"\\\\\" { 0 } else { 1 }
}
",
    )
    .unwrap();
    assert!(
        qbe.contains("data $__brief_str_0 = align 1 { b \"hi\", b 10, b \"\\\"\\\\\", b 0 }\n"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function :str $__brief_fn_str0()"),
        "qbe:\n{qbe}"
    );
    // `let s: str = "..."` + tail `s` should need only a single `%l0` slot in `str0`.
    let str0_fn = qbe
        .split("function :str $__brief_fn_str0()")
        .nth(1)
        .unwrap()
        .split("export function w $main()")
        .next()
        .unwrap();
    assert_eq!(str0_fn.matches("alloc8 16").count(), 1, "str0:\n{str0_fn}");
}

#[test]
fn emits_struct_types_topologically_and_direct_construction() {
    let qbe = compile_to_qbe(
        Path::new("structs.brf"),
        "\
type Rect[
    tl: Point
    br: Point
    label: str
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
    sum(p)
}
",
    )
    .unwrap();

    // `:str`, `:__brief_ty_Point`, and `:__brief_ty_Rect` emitted in dependency order;
    // zero-sized `Empty` and `u: []` omitted from QBE aggregate definitions.
    let str_pos = qbe.find("type :str = { l, l }\n").expect("str type");
    let point_pos = qbe
        .find("type :__brief_ty_Point = { w, w }\n")
        .expect("Point type");
    let rect_pos = qbe
        .find("type :__brief_ty_Rect = { :__brief_ty_Point, :__brief_ty_Point, :str }\n")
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
    if b { int(a) + int(c) + int(d) } else { 0 }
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
