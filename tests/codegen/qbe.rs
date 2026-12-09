use std::path::Path;

use brief::compile_to_qbe;

#[test]
fn emits_int_literal() {
    let qbe = compile_to_qbe(Path::new("base.brf"), "fn main(): int {\n    1\n}\n").unwrap();
    assert_eq!(qbe, "export function w $main() {\n@start\n    ret 1\n}\n");
}

#[test]
fn emits_basic_arithmetic() {
    let add = compile_to_qbe(Path::new("add.brf"), "fn main(): int { 1 + 1 }").unwrap();
    assert_eq!(
        add,
        "export function w $main() {\n@start\n    %t0 =w add 1, 1\n    ret %t0\n}\n"
    );

    let sub = compile_to_qbe(Path::new("sub.brf"), "fn main(): int { 1 - 1 }").unwrap();
    assert_eq!(
        sub,
        "export function w $main() {\n@start\n    %t0 =w sub 1, 1\n    ret %t0\n}\n"
    );

    let mul = compile_to_qbe(Path::new("mul.brf"), "fn main(): int { 1 * 1 }").unwrap();
    assert_eq!(
        mul,
        "export function w $main() {\n@start\n    %t0 =w mul 1, 1\n    ret %t0\n}\n"
    );

    let div = compile_to_qbe(Path::new("div.brf"), "fn main(): int { 1 / 1 }").unwrap();
    assert_eq!(
        div,
        "export function w $main() {\n@start\n    %t0 =w div 1, 1\n    ret %t0\n}\n"
    );

    let rem = compile_to_qbe(Path::new("rem.brf"), "fn main(): int { 7 % 4 }").unwrap();
    assert_eq!(
        rem,
        "export function w $main() {\n@start\n    %t0 =w rem 7, 4\n    ret %t0\n}\n"
    );
}

#[test]
fn emits_precedence_and_grouping() {
    let prec = compile_to_qbe(Path::new("prec.brf"), "fn main(): int { 1 + 2 * 3 }").unwrap();
    assert_eq!(
        prec,
        "export function w $main() {\n@start\n    %t0 =w mul 2, 3\n    %t1 =w add 1, %t0\n    ret %t1\n}\n"
    );

    let grouped = compile_to_qbe(Path::new("group.brf"), "fn main(): int { (1 + 2) * 3 }").unwrap();
    assert_eq!(
        grouped,
        "export function w $main() {\n@start\n    %t0 =w add 1, 2\n    %t1 =w mul %t0, 3\n    ret %t1\n}\n"
    );

    let combined = compile_to_qbe(
        Path::new("combined.brf"),
        "fn main(): int {\n    (10 + 2) * 3 - 4 / 2\n}\n",
    )
    .unwrap();
    assert_eq!(
        combined,
        "export function w $main() {\n@start\n    %t0 =w add 10, 2\n    %t1 =w mul %t0, 3\n    %t2 =w div 4, 2\n    %t3 =w sub %t1, %t2\n    ret %t3\n}\n"
    );
}

#[test]
fn emits_unary_and_i32_min() {
    let neg = compile_to_qbe(Path::new("neg.brf"), "fn main(): int { -(1 + 2) }").unwrap();
    assert_eq!(
        neg,
        "export function w $main() {\n@start\n    %t0 =w add 1, 2\n    %t1 =w neg %t0\n    ret %t1\n}\n"
    );

    let min = compile_to_qbe(Path::new("min.brf"), "fn main(): int { -2147483648 }").unwrap();
    assert_eq!(
        min,
        "export function w $main() {\n@start\n    ret -2147483648\n}\n"
    );
}

#[test]
fn emits_stack_slot_locals_and_assignments() {
    let qbe = compile_to_qbe(
        Path::new("vars.brf"),
        "fn main(): int {\n    let x: int = 10\n    let y: int = 10\n    x + y\n}\n",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
export function w $main() {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    storew 10, %l0
    storew 10, %l1
    %t0 =w loadw %l0
    %t1 =w loadw %l1
    %t2 =w add %t0, %t1
    ret %t2
}
"
    );

    let reassigned = compile_to_qbe(
        Path::new("reassign.brf"),
        "fn main(): int {\n    let x: int = 10\n    x = x * 2 - 5\n    x\n}\n",
    )
    .unwrap();
    assert_eq!(
        reassigned,
        "\
export function w $main() {
@start
    %l0 =l alloc4 4
    storew 10, %l0
    %t0 =w loadw %l0
    %t1 =w mul %t0, 2
    %t2 =w sub %t1, 5
    storew %t2, %l0
    %t3 =w loadw %l0
    ret %t3
}
"
    );

    let compound = compile_to_qbe(
        Path::new("compound.brf"),
        "fn main(): int {\n    let x: int = 10\n    x += 5\n    x *= 2 + 1\n    x\n}\n",
    )
    .unwrap();
    assert_eq!(
        compound,
        "\
export function w $main() {
@start
    %l0 =l alloc4 4
    storew 10, %l0
    %t0 =w loadw %l0
    %t1 =w add %t0, 5
    storew %t1, %l0
    %t2 =w loadw %l0
    %t3 =w add 2, 1
    %t4 =w mul %t2, %t3
    storew %t4, %l0
    %t5 =w loadw %l0
    ret %t5
}
"
    );
}

#[test]
fn emits_functions_params_and_calls() {
    let qbe = compile_to_qbe(
        Path::new("add.brf"),
        "\
fn add(x: int, y: int) {
    x + y
}

fn main() {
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
fn emits_nested_function_calls() {
    let qbe = compile_to_qbe(
        Path::new("nested.brf"),
        "\
fn add(x: int, y: int) {
    x + y
}

fn multiply(x: int, y: int): int {
    x * y
}

fn main(): int {
    multiply(add(2, 3), add(4, 5))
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

function w $__brief_fn_multiply(w %p0, w %p1) {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    storew %p0, %l0
    storew %p1, %l1
    %t0 =w loadw %l0
    %t1 =w loadw %l1
    %t2 =w mul %t0, %t1
    ret %t2
}

export function w $main() {
@start
    %t0 =w call $__brief_fn_add(w 2, w 3)
    %t1 =w call $__brief_fn_add(w 4, w 5)
    %t2 =w call $__brief_fn_multiply(w %t0, w %t1)
    ret %t2
}
"
    );
}

#[test]
fn emits_bool_locals_params_and_calls() {
    let qbe = compile_to_qbe(
        Path::new("bln.brf"),
        "\
fn is_valid(): bln {
    true
}

fn main(): int {
    let valid: bln = is_valid()
    0
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function ub $__brief_fn_is_valid() {
@start
    ret 1
}

export function w $main() {
@start
    %l0 =l alloc4 1
    %t0 =w call $__brief_fn_is_valid()
    storeb %t0, %l0
    ret 0
}
"
    );

    let param_qbe = compile_to_qbe(
        Path::new("bool_param.brf"),
        "\
fn passthrough(flag: bln): bln {
    flag = false
    flag
}

fn main(): int {
    let b: bln = passthrough(true)
    0
}
",
    )
    .unwrap();
    assert_eq!(
        param_qbe,
        "\
function ub $__brief_fn_passthrough(ub %p0) {
@start
    %l0 =l alloc4 1
    storeb %p0, %l0
    storeb 0, %l0
    %t0 =w loadub %l0
    ret %t0
}

export function w $main() {
@start
    %l0 =l alloc4 1
    %t0 =w call $__brief_fn_passthrough(ub 1)
    storeb %t0, %l0
    ret 0
}
"
    );
}

#[test]
fn emits_comparisons_not_and_short_circuit_logical() {
    let qbe = compile_to_qbe(
        Path::new("bool_ops.brf"),
        "\
fn in_range(x: int, min: int, max: int): bln {
    x >= min && x <= max
}

fn is_invalid(x: int): bln {
    x < 0 || x > 100
}

fn invert(x: bln): bln {
    !x
}

fn compare(x: int, y: int): bln {
    x == y
}

fn main(): int {
    0
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function ub $__brief_fn_in_range(w %p0, w %p1, w %p2) {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    %l2 =l alloc4 4
    %l3 =l alloc4 1
    storew %p0, %l0
    storew %p1, %l1
    storew %p2, %l2
    %t0 =w loadw %l0
    %t1 =w loadw %l1
    %t2 =w csgew %t0, %t1
    storeb %t2, %l3
    jnz %t2, @b1, @b2
@b1
    %t3 =w loadw %l0
    %t4 =w loadw %l2
    %t5 =w cslew %t3, %t4
    storeb %t5, %l3
    jmp @b2
@b2
    %t6 =w loadub %l3
    ret %t6
}

function ub $__brief_fn_is_invalid(w %p0) {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 1
    storew %p0, %l0
    %t0 =w loadw %l0
    %t1 =w csltw %t0, 0
    storeb %t1, %l1
    jnz %t1, @b2, @b1
@b1
    %t2 =w loadw %l0
    %t3 =w csgtw %t2, 100
    storeb %t3, %l1
    jmp @b2
@b2
    %t4 =w loadub %l1
    ret %t4
}

function ub $__brief_fn_invert(ub %p0) {
@start
    %l0 =l alloc4 1
    storeb %p0, %l0
    %t0 =w loadub %l0
    %t1 =w ceqw %t0, 0
    ret %t1
}

function ub $__brief_fn_compare(w %p0, w %p1) {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    storew %p0, %l0
    storew %p1, %l1
    %t0 =w loadw %l0
    %t1 =w loadw %l1
    %t2 =w ceqw %t0, %t1
    ret %t2
}

export function w $main() {
@start
    ret 0
}
"
    );
}

#[test]
fn emits_if_else_branching() {
    let qbe = compile_to_qbe(
        Path::new("if_else.brf"),
        "\
fn main(): int {
    if 10 > 5 {
        20
    } else {
        30
    }
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
export function w $main() {
@start
    %l0 =l alloc4 4
    %t0 =w csgtw 10, 5
    jnz %t0, @b1, @b2
@b1
    storew 20, %l0
    jmp @b3
@b2
    storew 30, %l0
    jmp @b3
@b3
    %t1 =w loadw %l0
    ret %t1
}
"
    );
}

#[test]
fn emits_standalone_if_and_unit_mutation_branches() {
    let qbe = compile_to_qbe(
        Path::new("unit_if.brf"),
        "\
fn noop(x: int): [] {
    if x > 0 {
        x += 1
    }
}

fn main(): int {
    let x: int = 10
    if x > 5 {
        x += 1
    }
    if x > 20 {
        x += 2
    } else {
        x -= 3
    }
    noop(x)
    x
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function $__brief_fn_noop(w %p0) {
@start
    %l0 =l alloc4 4
    storew %p0, %l0
    %t0 =w loadw %l0
    %t1 =w csgtw %t0, 0
    jnz %t1, @b1, @b2
@b1
    %t2 =w loadw %l0
    %t3 =w add %t2, 1
    storew %t3, %l0
    jmp @b2
@b2
    ret
}

export function w $main() {
@start
    %l0 =l alloc4 4
    storew 10, %l0
    %t0 =w loadw %l0
    %t1 =w csgtw %t0, 5
    jnz %t1, @b1, @b2
@b1
    %t2 =w loadw %l0
    %t3 =w add %t2, 1
    storew %t3, %l0
    jmp @b2
@b2
    %t4 =w loadw %l0
    %t5 =w csgtw %t4, 20
    jnz %t5, @b3, @b4
@b3
    %t6 =w loadw %l0
    %t7 =w add %t6, 2
    storew %t7, %l0
    jmp @b5
@b4
    %t8 =w loadw %l0
    %t9 =w sub %t8, 3
    storew %t9, %l0
    jmp @b5
@b5
    %t10 =w loadw %l0
    call $__brief_fn_noop(w %t10)
    %t11 =w loadw %l0
    ret %t11
}
"
    );
}

#[test]
fn emits_for_loops_and_early_return() {
    let qbe = compile_to_qbe(
        Path::new("loops.brf"),
        "\
fn pick(x: int): int {
    if x > 0 {
        ret 1
    } else {
        ret 2
    }
}

fn main(): int {
    let sum: int = 0
    for i: int in 0..5 {
        if i == 2 {
            cont
        }
        if i == 4 {
            break
        }
        sum += i
    }
    sum + pick(sum)
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function w $__brief_fn_pick(w %p0) {
@start
    %l0 =l alloc4 4
    storew %p0, %l0
    %t0 =w loadw %l0
    %t1 =w csgtw %t0, 0
    jnz %t1, @b1, @b2
@b1
    ret 1
@b2
    ret 2
}

export function w $main() {
@start
    %l0 =l alloc4 4
    %l1 =l alloc4 4
    %l2 =l alloc4 4
    storew 0, %l0
    storew 0, %l1
    storew 5, %l2
    jmp @b1
@b1
    %t0 =w loadw %l1
    %t1 =w loadw %l2
    %t2 =w csltw %t0, %t1
    jnz %t2, @b2, @b4
@b2
    %t3 =w loadw %l1
    %t4 =w ceqw %t3, 2
    jnz %t4, @b5, @b6
@b5
    jmp @b3
@b6
    %t5 =w loadw %l1
    %t6 =w ceqw %t5, 4
    jnz %t6, @b7, @b8
@b7
    jmp @b4
@b8
    %t7 =w loadw %l0
    %t8 =w loadw %l1
    %t9 =w add %t7, %t8
    storew %t9, %l0
    jmp @b3
@b3
    %t10 =w loadw %l1
    %t11 =w loadw %l2
    %t12 =w csltw %t10, %t11
    jnz %t12, @b9, @b4
@b9
    %t13 =w add %t10, 1
    storew %t13, %l1
    jmp @b1
@b4
    %t14 =w loadw %l0
    %t15 =w loadw %l0
    %t16 =w call $__brief_fn_pick(w %t15)
    %t17 =w add %t14, %t16
    ret %t17
}
"
    );
}

#[test]
fn emits_direct_and_mutual_recursion() {
    let qbe = compile_to_qbe(
        Path::new("rec.brf"),
        "\
fn fact(n: int): int {
    if n <= 1 {
        ret 1
    }
    n * fact(n - 1)
}

fn main(): int {
    fact(5)
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function w $__brief_fn_fact(w %p0) {
@start
    %l0 =l alloc4 4
    storew %p0, %l0
    %t0 =w loadw %l0
    %t1 =w cslew %t0, 1
    jnz %t1, @b1, @b2
@b1
    ret 1
@b2
    %t2 =w loadw %l0
    %t3 =w loadw %l0
    %t4 =w sub %t3, 1
    %t5 =w call $__brief_fn_fact(w %t4)
    %t6 =w mul %t2, %t5
    ret %t6
}

export function w $main() {
@start
    %t0 =w call $__brief_fn_fact(w 5)
    ret %t0
}
"
    );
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
