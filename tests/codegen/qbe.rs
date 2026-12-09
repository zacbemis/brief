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
function w $add(w %p0, w %p1) {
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
    %t2 =w call $add(w %t0, w %t1)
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
function w $add(w %p0, w %p1) {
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

function w $multiply(w %p0, w %p1) {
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
    %t0 =w call $add(w 2, w 3)
    %t1 =w call $add(w 4, w 5)
    %t2 =w call $multiply(w %t0, w %t1)
    ret %t2
}
"
    );
}

#[test]
fn emits_bool_locals_params_and_calls() {
    let qbe = compile_to_qbe(
        Path::new("bool.brf"),
        "\
fn is_valid(): bool {
    true
}

fn main(): int {
    let valid: bool = is_valid()
    0
}
",
    )
    .unwrap();
    assert_eq!(
        qbe,
        "\
function ub $is_valid() {
@start
    ret 1
}

export function w $main() {
@start
    %l0 =l alloc4 1
    %t0 =w call $is_valid()
    storeb %t0, %l0
    ret 0
}
"
    );

    let param_qbe = compile_to_qbe(
        Path::new("bool_param.brf"),
        "\
fn passthrough(flag: bool): bool {
    flag = false
    flag
}

fn main(): int {
    let b: bool = passthrough(true)
    0
}
",
    )
    .unwrap();
    assert_eq!(
        param_qbe,
        "\
function ub $passthrough(ub %p0) {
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
    %t0 =w call $passthrough(ub 1)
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
fn in_range(x: int, min: int, max: int): bool {
    x >= min && x <= max
}

fn is_invalid(x: int): bool {
    x < 0 || x > 100
}

fn invert(x: bool): bool {
    !x
}

fn compare(x: int, y: int): bool {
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
function ub $in_range(w %p0, w %p1, w %p2) {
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

function ub $is_invalid(w %p0) {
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

function ub $invert(ub %p0) {
@start
    %l0 =l alloc4 1
    storeb %p0, %l0
    %t0 =w loadub %l0
    %t1 =w ceqw %t0, 0
    ret %t1
}

function ub $compare(w %p0, w %p1) {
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
function $noop(w %p0) {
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
    call $noop(w %t10)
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
function w $pick(w %p0) {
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
    %t16 =w call $pick(w %t15)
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
function w $fact(w %p0) {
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
    %t5 =w call $fact(w %t4)
    %t6 =w mul %t2, %t5
    ret %t6
}

export function w $main() {
@start
    %t0 =w call $fact(w 5)
    ret %t0
}
"
    );
}
