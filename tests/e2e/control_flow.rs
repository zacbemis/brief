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
