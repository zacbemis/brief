use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn base_brf_if_else_example() {
    assert_eq!(
        compile_source_and_run(
            "base_if_else_true",
            "\
fn main(): int {
    if 10 > 5 {
        20
    } else {
        30
    }
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "base_if_else_false",
            "\
fn main(): int {
    if 3 > 5 {
        20
    } else {
        30
    }
}
"
        ),
        30
    );
}

#[test]
fn if_else_with_true_false_and_bool_results() {
    assert_eq!(
        compile_source_and_run(
            "if_true_false_keywords_and_bool_branches",
            "\
fn pick(cond: bool, a: int, b: int) {
    if cond {
        a
    } else {
        b
    }
}

fn as_bool(x: int): bool {
    if x > 0 {
        true
    } else {
        false
    }
}

fn main(): int {
    let a: int = if true { 10 } else { 99 }
    let b: int = if false { 99 } else { 20 }
    let c: int = if !false { 5 } else { 99 }
    let flag: bool = if as_bool(3) && !as_bool(0) {
        true
    } else {
        false
    }
    let d: int = pick(flag, 7, 99)
    let e: int = if if true { false } else { true } { 99 } else { 3 }
    a + b + c + d + e
}
"
        ),
        45 // 10 + 20 + 5 + 7 + 3
    );
}

#[test]
fn else_if_chains_nesting_and_formatting() {
    assert_eq!(
        compile_source_and_run(
            "if_else_if_chain",
            "\
fn grade(score: int) {
    if score >= 90 {
        5
    } else if score >= 80 {
        4
    } else if score >= 70 {
        3
    } else if score >= 60 {
        2
    } else {
        1
    }
}

fn main(): int {
    grade(95) * 1 + grade(85) * 2 + grade(72) * 4 + grade(60) * 8 + grade(40) * 16
}
"
        ),
        5 + 8 + 12 + 16 + 16 // 57
    );

    // Nested if/else inside both branches, newline before `else`, parenthesized condition,
    // and block expression as condition.
    assert_eq!(
        compile_source_and_run(
            "if_nested_newline_else_and_block_cond",
            "\
fn main(): int {
    let x: int = 8
    let r1: int = if (x > 5) {
        if x % 2 == 0 {
            10
        }
        else {
            20
        }
    }
    else {
        if x < 0 {
            30
        } else {
            40
        }
    }

    let r2: int = if {
        let doubled: int = x * 2
        doubled == 16
    } {
        15
    } else {
        99
    }

    r1 + r2
}
"
        ),
        25
    );
}

#[test]
fn if_else_as_first_class_expression() {
    assert_eq!(
        compile_source_and_run(
            "if_in_arith_calls_and_assignments",
            "\
fn add(a: int, b: int) {
    a + b
}

fn main(): int {
    let x: int = 10 + if true { 2 } else { 5 } * 4
    x = if x == 18 { x + 2 } else { 0 }
    x += if false { 100 } else { 5 }
    let y: int = -if true { 3 } else { 9 }
    let z: int = add(
        if true {
            let t: int = 5
            -t
        } else {
            1
        }
        + 10,
        if false { 1 } else { 4 }
    )
    x + y + z
}
"
        ),
        // x = 10 + 2*4 = 18 -> 20 -> 25; y = -3; z = add(-5 + 10, 4) = 9; 25 - 3 + 9 = 31
        31
    );

    // Compact zero-whitespace if/else and newline `-` after if/else starts a new statement.
    assert_eq!(
        compile_source_and_run(
            "if_compact_and_newline_unary_after",
            "\
fn pick(c:bool):int{if c{1}else{2}}

fn main(): int {
    let x: int = pick(true)
    if x == 1 {
        x += 40
        x
    } else {
        x += 99
        x
    }
    -x + 100
}
"
        ),
        59 // x becomes 41; -41 + 100 = 59
    );
}

#[test]
fn if_else_branch_isolation_and_side_effects() {
    // Untaken branch never runs mutations or division-by-zero; inner shadowing stays scoped.
    assert_eq!(
        compile_source_and_run(
            "if_untaken_branch_skips_side_effects_and_div_zero",
            "\
fn main(): int {
    let x: int = 10
    let zero: int = 0
    let a: int = if true {
        x += 5
        let x: int = 99
        x - 89
    } else {
        x += 100
        1 / zero
    }

    let b: int = if false {
        x += 100
        1 / zero
    } else {
        x += 3
        x
    }

    a + b + x
}
"
        ),
        // a: outer x 10->15, inner x=99, returns 10
        // b: outer x 15->18, returns 18
        // a + b + x = 10 + 18 + 18 = 46
        46
    );
}

#[cfg(unix)]
#[test]
fn if_else_taken_branch_trap() {
    const SIGFPE: i32 = 8;

    assert_eq!(
        compile_source_expect_signal(
            "if_taken_then_traps",
            "\
fn main(): int {
    let z: int = 0
    if 10 > 5 {
        1 / z
    } else {
        0
    }
}
"
        ),
        SIGFPE
    );

    assert_eq!(
        compile_source_expect_signal(
            "if_taken_else_traps",
            "\
fn main(): int {
    let z: int = 0
    if 3 > 5 {
        0
    } else {
        1 / z
    }
}
"
        ),
        SIGFPE
    );
}

#[test]
fn recursive_algorithms_with_if_else() {
    assert_eq!(
        compile_source_and_run(
            "if_recursive_fact_fib_gcd_collatz",
            "\
fn fact(n: int): int {
    if n <= 1 {
        1
    } else {
        n * fact(n - 1)
    }
}

fn fib(n: int): int {
    if n <= 1 {
        n
    } else {
        fib(n - 1) + fib(n - 2)
    }
}

fn gcd(a: int, b: int): int {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn collatz_steps(n: int): int {
    if n <= 1 {
        0
    } else if n % 2 == 0 {
        1 + collatz_steps(n / 2)
    } else {
        1 + collatz_steps(3 * n + 1)
    }
}

fn main(): int {
    fact(5) + fib(10) + gcd(48, 18) + collatz_steps(6)
}
"
        ),
        120 + 55 + 6 + 8 // 189
    );

    // Mutual recursion between `is_even` and `is_odd` returning `bool`.
    assert_eq!(
        compile_source_and_run(
            "if_mutual_recursion_even_odd",
            "\
fn is_even(n: int): bool {
    if n == 0 {
        true
    } else {
        is_odd(n - 1)
    }
}

fn is_odd(n: int): bool {
    if n == 0 {
        false
    } else {
        is_even(n - 1)
    }
}

fn main(): int {
    let mask: int = 0
    if is_even(10) { mask += 1\n 0 } else { 0 }
    if is_odd(10) { mask += 2\n 0 } else { 0 }
    if is_even(7) { mask += 4\n 0 } else { 0 }
    if is_odd(7) { mask += 8\n 0 } else { 0 }
    if is_even(0) { mask += 16\n 0 } else { 0 }
    if is_odd(1) { mask += 32\n 0 } else { 0 }
    mask
}
"
        ),
        1 + 8 + 16 + 32 // 57
    );
}

#[test]
fn standalone_if_and_statement_block_mutations() {
    assert_eq!(
        compile_source_and_run(
            "standalone_if_compound_assign_bool_and_unit_helper",
            "\
fn noop(x: int): [] {
    if x > 0 {
        x += 99
    }
}

fn empty_unit(): [] {}

fn with_unit_param(u: [], x: int): int {
    let copy: [] = u
    copy = []
    x
}

fn main(): int {
    let x: int = 10
    if x > 5 {
        x += 15
    }
    if x > 100 {
        x = 999
    }
    if x == 25 {
        x -= 5
    }
    if true {
        x *= 3
    }
    let zero: int = 0
    if false {
        x /= zero
    }
    if x >= 60 {
        x /= 4
    }
    if x > 10 {
        x %= 6
    }

    let flag: bool = false
    if x == 3 {
        flag = true
    }
    if !flag {
        x = 0
    }
    if flag {
        x += 7
    }

    if true {}
    if false {
        x = 999
    } else {
        []
    }
    {
        x += 4
    }
    noop(x)
    empty_unit()
    let u: [] = if x > 0 { x += 1 }
    with_unit_param({ x += 2 }, x)
}
"
        ),
        // x reaches 14, then +1 in `let u: [] = ...` -> 15, then +2 in first call arg -> 17
        17
    );
}

#[test]
fn if_else_assignment_and_one_arm_mutation_joins() {
    assert_eq!(
        compile_source_and_run(
            "if_else_one_arm_and_both_arm_mutations",
            "\
fn transform(mode: int, a: int, b: int): int {
    let c: int = 100
    if mode == 0 {
        a = 7
    }
    if mode == 1 {
        a += 5
    } else {
        b += 3
    }
    if mode == 2 {
        b = b * 2
        c -= 40
    } else {
        a += 1
        c = 50
    }
    if mode == 3 {
    } else {
        c += 2
    }
    a + b + c
}

fn main(): int {
    let a: int = 10
    let b: int = 20
    let r0: int = transform(0, a, b)
    let r1: int = transform(1, a, b)
    let r2: int = transform(2, a, b)
    let r3: int = transform(3, a, b)

    let ok: int = 0
    if r0 == 83 { ok += 1 }
    if r1 == 88 { ok += 2 }
    if r2 == 118 { ok += 4 }
    if r3 == 84 { ok += 8 }
    if a == 10 && b == 20 { ok += 16 }
    ok
}
"
        ),
        31
    );
}

#[test]
fn chained_else_if_mutations_and_eval_count() {
    assert_eq!(
        compile_source_and_run(
            "else_if_chains_with_and_without_final_else",
            "\
fn classify_and_mutate(v: int): int {
    let bucket: int = 0
    let bonus: int = 1
    if v < 0 {
        bucket = 1
        bonus += 10
    } else if v == 0 {
        bucket = 2
        bonus += 20
    } else if v < 10 {
        bucket = 3
        bonus += 30
    } else if v < 100 {
        bucket = 4
        bonus += 40
    } else {
        bucket = 5
        bonus += 50
    }
    bucket * 100 + bonus
}

fn partial_chain_no_else(v: int): int {
    let x: int = 7
    if v == 1 {
        x += 10
    } else if v == 2 {
        x += 20
    } else if v == 3 {
        x += 30
    }
    x
}

fn eval_count_chain(target: int): int {
    let checks: int = 0
    let out: int = 0
    if { checks += 1\n target == 1 } {
        out = 10
    } else if { checks += 1\n target == 2 } {
        out = 20
    } else if { checks += 1\n target == 3 } {
        out = 30
    } else {
        out = 40
    }
    out + checks
}

fn main(): int {
    let ok: int = 0
    if classify_and_mutate(-5) == 111 { ok += 1 }
    if classify_and_mutate(0) == 221 { ok += 2 }
    if classify_and_mutate(7) == 331 { ok += 4 }
    if classify_and_mutate(42) == 441 { ok += 8 }
    if classify_and_mutate(500) == 551 { ok += 16 }

    if partial_chain_no_else(1) == 17 { ok += 32 }
    if partial_chain_no_else(2) == 27 { ok += 64 }
    if partial_chain_no_else(3) == 37 { ok += 128 }

    let ok2: int = 0
    if partial_chain_no_else(99) == 7 { ok2 += 1 }
    if eval_count_chain(1) == 11 { ok2 += 2 }
    if eval_count_chain(2) == 22 { ok2 += 4 }
    if eval_count_chain(3) == 33 { ok2 += 8 }
    if eval_count_chain(9) == 43 { ok2 += 16 }

    if ok == 255 {
        100 + ok2
    } else {
        ok % 100
    }
}
"
        ),
        131
    );
}

#[test]
fn dangling_else_disambiguation_and_nested_shadowing() {
    assert_eq!(
        compile_source_and_run(
            "dangling_else_outer_vs_inner_binding",
            "\
fn outer_else(a: bool, b: bool): int {
    let x: int = 1
    if a {
        if b {
            x += 10
        }
    } else {
        x += 100
    }
    x
}

fn inner_else(a: bool, b: bool): int {
    let x: int = 1
    if a {
        if b {
            x += 10
        } else {
            x += 100
        }
    }
    x
}

fn main(): int {
    let ok: int = 0
    if outer_else(true, true) == 11 { ok += 1 }
    if outer_else(true, false) == 1 { ok += 2 }
    if outer_else(false, true) == 101 { ok += 4 }
    if outer_else(false, false) == 101 { ok += 8 }

    if inner_else(true, true) == 11 { ok += 16 }
    if inner_else(true, false) == 101 { ok += 32 }
    if inner_else(false, true) == 1 { ok += 64 }
    if inner_else(false, false) == 1 { ok += 128 }
    ok
}
"
        ),
        255
    );

    // Shadowing inside one branch must not clobber outer variable, while sibling arms mutate outer.
    assert_eq!(
        compile_source_and_run(
            "nested_branch_shadowing_vs_outer_mutation",
            "\
fn run(mode: int): int {
    let x: int = 10
    if mode == 0 {
        let x: int = 50
        x += 5
    } else if mode == 1 {
        x += 20
        {
            let x: int = 1
            x += 99
        }
    } else {
        if mode == 2 {
            x = x * 3
        } else {
            let x: int = x + 7
            x += 1
        }
    }
    x
}

fn main(): int {
    let ok: int = 0
    if run(0) == 10 { ok += 1 }
    if run(1) == 30 { ok += 2 }
    if run(2) == 30 { ok += 4 }
    if run(3) == 10 { ok += 8 }
    ok
}
"
        ),
        15
    );
}

#[test]
fn condition_side_effects_and_short_circuit_branch_guards() {
    assert_eq!(
        compile_source_and_run(
            "if_condition_mutations_and_short_circuit_guards",
            "\
fn cond_mutates(start: int): int {
    let x: int = start
    if { x += 5\n x > 10 } {
        x *= 2
    } else {
        x -= 1
    }
    x
}

fn guarded_div(z: int): int {
    let touched: int = 0
    let out: int = 0
    if z != 0 && { touched += 1\n 100 / z > 5 } {
        out = 10
    } else if z == 0 || { touched += 10\n 100 / z == 5 } {
        out = 20
    } else {
        out = 30
    }
    out + touched
}

fn main(): int {
    let ok: int = 0
    if cond_mutates(6) == 22 { ok += 1 }
    if cond_mutates(4) == 8 { ok += 2 }
    if guarded_div(0) == 20 { ok += 4 }
    if guarded_div(10) == 11 { ok += 8 }
    if guarded_div(20) == 31 { ok += 16 }
    if guarded_div(25) == 41 { ok += 32 }
    ok
}
"
        ),
        63
    );
}

#[test]
fn register_pressure_and_qbe_ssa_joins_across_branches() {
    assert_eq!(
        compile_source_and_run(
            "if_else_if_register_pressure_and_ssa_joins",
            "\
fn mix(a: int, b: int, c: int, d: int): int {
    (a + b) - (c % d)
}

fn stress(branch: int): int {
    let v0: int = 1
    let v1: int = 2
    let v2: int = 3
    let v3: int = 4
    let v4: int = 5
    let v5: int = 6
    let v6: int = 7
    let v7: int = 8
    let v8: int = 9
    let v9: int = 10
    let v10: int = 11
    let v11: int = 12

    if branch == 0 {
        v0 += mix(v1, v2, v11, v3)
        v4 = v5 * v6 / v2
        v8 %= v3
    } else if branch == 1 {
        v1 += mix(v3, v4, v10, v2)
        v7 -= v2
        v11 = v9 / v2 + v0
    } else {
        v2 += mix(v5, v6, v9, v4)
        v6 = v11 % v4 + v3
        v10 -= v5
    }

    if branch != 1 {
        v3 += 2
    }

    v0 + v1 + v2 + v3 + v4 + v5 + v6 + v7 + v8 + v9 + v10 + v11
}

fn main(): int {
    let ok: int = 0
    if stress(0) == 86 { ok += 1 }
    if stress(1) == 74 { ok += 2 }
    if stress(2) == 86 { ok += 4 }
    ok
}
"
        ),
        7
    );
}
