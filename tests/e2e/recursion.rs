use crate::harness::compile_source_and_run;

#[test]
fn direct_recursion_with_early_ret_and_unit() {
    assert_eq!(
        compile_source_and_run(
            "recursion_direct_ret_and_unit",
            "\
fn fact(n: int): int {
    if n <= 1 {
        ret 1
    }
    ret n * fact(n - 1)
}

fn fib(n: int): int {
    if n <= 1 {
        ret n
    }
    fib(n - 1) + fib(n - 2)
}

fn gcd(a: int, b: int): int {
    if b == 0 {
        ret a
    }
    gcd(b, a % b)
}

fn countdown_unit(n: int): [] {
    if n <= 0 {
        ret
    }
    countdown_unit(n - 1)
}

fn main(): int {
    countdown_unit(10)
    let ok: int = 0
    if fact(0) == 1 && fact(5) == 120 && fact(7) == 5040 { ok += 1 }
    if fib(0) == 0 && fib(1) == 1 && fib(10) == 55 { ok += 2 }
    if gcd(1071, 462) == 21 && gcd(17, 13) == 1 { ok += 4 }
    ok
}
"
        ),
        7
    );
}

#[test]
fn nested_recursion_mccarthy_ackermann_and_tarai() {
    assert_eq!(
        compile_source_and_run(
            "recursion_mccarthy91_ackermann_tarai",
            "\
fn mc91(n: int): int {
    if n > 100 {
        ret n - 10
    }
    mc91(mc91(n + 11))
}

fn ack(m: int, n: int): int {
    if m == 0 {
        ret n + 1
    }
    if n == 0 {
        ret ack(m - 1, 1)
    }
    ack(m - 1, ack(m, n - 1))
}

fn tarai(x: int, y: int, z: int): int {
    if x <= y {
        ret y
    }
    tarai(
        tarai(x - 1, y, z),
        tarai(y - 1, z, x),
        tarai(z - 1, x, y)
    )
}

fn main(): int {
    let ok: int = 0
    if mc91(0) == 91 && mc91(50) == 91 && mc91(99) == 91 && mc91(100) == 91 { ok += 1 }
    if mc91(101) == 91 && mc91(115) == 105 { ok += 2 }
    if ack(0, 0) == 1 && ack(1, 2) == 4 && ack(2, 3) == 9 { ok += 4 }
    if ack(3, 2) == 29 && ack(3, 3) == 61 && ack(3, 4) == 125 { ok += 8 }
    if tarai(8, 4, 0) == 8 && tarai(6, 2, 3) == 3 && tarai(3, 5, 1) == 5 { ok += 16 }
    ok
}
"
        ),
        31
    );
}

#[test]
fn mutual_recursion_cycles_and_mixed_annotations() {
    assert_eq!(
        compile_source_and_run(
            "recursion_three_way_mutual_and_inferred_cycle_members",
            "\
fn step_a(n: int): int {
    if n <= 0 {
        ret 1
    }
    1 + step_b(n - 1)
}

fn step_b(n: int) {
    if n <= 0 {
        ret 2
    }
    2 + step_c(n - 1)
}

fn step_c(n: int) {
    if n <= 0 {
        ret 3
    }
    3 + step_a(n - 1)
}

fn is_mult3(n: int): bool {
    if n == 0 {
        ret true
    }
    rem2(n - 1)
}

fn rem1(n: int) {
    if n == 0 {
        ret false
    }
    is_mult3(n - 1)
}

fn rem2(n: int) {
    if n == 0 {
        ret false
    }
    rem1(n - 1)
}

fn main(): int {
    let ok: int = 0
    if step_a(4) == 9 && step_a(6) == 13 && step_b(5) == 12 { ok += 1 }
    if is_mult3(0) && is_mult3(9) && !is_mult3(10) { ok += 2 }
    if rem1(10) && !rem1(9) && rem2(11) && !rem2(10) { ok += 4 }
    ok
}
"
        ),
        7
    );
}

#[test]
fn frame_isolation_pass_by_value_and_abi_stack_args() {
    assert_eq!(
        compile_source_and_run(
            "recursion_frame_isolation_and_10_arg_stack_abi",
            "\
fn isolate(n: int, x: int): int {
    let local_before: int = n * 10 + x
    if n <= 0 {
        x = 999
        ret local_before
    }
    n -= 1
    x += 100
    let sub: int = isolate(n, x)
    local_before + sub + x
}

fn abi_rec(
    n: int,
    flag: bool,
    u1: [],
    a: int,
    b: int,
    c: int,
    d: int,
    e: int,
    f: int,
    g: int
): int {
    let l0: int = a + b
    let l1: int = c + d
    let l2: int = e + f
    let l3: int = g + n
    if n <= 0 {
        if flag {
            ret l0 + l1 + l2 + l3
        } else {
            ret l0 - l1 + l2 - l3
        }
    }
    let sub: int = abi_rec(n - 1, !flag, [], b, c, d, e, f, g, a)
    sub + l0 + l1 + l2 + l3
}

fn main(): int {
    let ok: int = 0
    if isolate(2, 1) == 635 { ok += 1 }
    if abi_rec(4, true, [], 1, 2, 3, 4, 5, 6, 7) == 150 { ok += 2 }
    if abi_rec(3, true, [], 1, 2, 3, 4, 5, 6, 7) == 86 { ok += 4 }
    ok
}
"
        ),
        7
    );
}

#[test]
fn recursion_inside_loops_short_circuit_and_main() {
    assert_eq!(
        compile_source_and_run(
            "recursion_with_for_loops_and_short_circuit_guards",
            "\
fn partitions(n: int, max_k: int): int {
    if n == 0 {
        ret 1
    }
    let ways: int = 0
    for k: int in 1..=max_k {
        if k > n {
            break
        }
        ways += partitions(n - k, k)
    }
    ways
}

fn infinite_bomb(n: int): bool {
    infinite_bomb(n + 1)
}

fn has_mult7(lo: int, hi: int): bool {
    if lo > hi {
        ret false
    }
    lo % 7 == 0 || has_mult7(lo + 1, hi)
}

fn main(): int {
    let ok: int = 0
    if partitions(5, 5) == 7 && partitions(6, 6) == 11 && partitions(10, 10) == 42 { ok += 1 }
    if !(false && infinite_bomb(0)) { ok += 2 }
    if true || infinite_bomb(0) { ok += 4 }
    if has_mult7(10, 16) && !has_mult7(15, 20) { ok += 8 }
    ok
}
"
        ),
        15
    );

    assert_eq!(
        compile_source_and_run(
            "recursion_guarded_main_self_call",
            "\
fn main(): int {
    if false {
        ret main()
    }
    42
}
"
        ),
        42
    );
}

#[test]
fn deep_recursion_stack_frames() {
    assert_eq!(
        compile_source_and_run(
            "recursion_deep_direct_and_mutual_frames",
            "\
fn sum_down(n: int): int {
    if n <= 0 {
        ret 0
    }
    n + sum_down(n - 1)
}

fn even_deep(n: int): bool {
    if n == 0 {
        ret true
    }
    odd_deep(n - 1)
}

fn odd_deep(n: int): bool {
    if n == 0 {
        ret false
    }
    even_deep(n - 1)
}

fn main(): int {
    let ok: int = 0
    if sum_down(5000) == 12502500 { ok += 1 }
    if even_deep(2000) && !even_deep(1999) { ok += 2 }
    if odd_deep(1999) && !odd_deep(2000) { ok += 4 }
    ok
}
"
        ),
        7
    );
}
