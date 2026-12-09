use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn if_else_expressions_chains_and_branch_mutations() {
    assert_eq!(
        compile_source_and_run(
            "cf_if_else",
            "\
fn pick(cond: bln, a: int, b: int): int {
    if cond { a } else { b }
}

fn grade(score: int): int {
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
    // Basic if/else, else-if chains, nested conditions, and newline before `else`.
    if pick(true, 10, 20) != 10 || pick(false, 10, 20) != 20 { ret 1 }
    if grade(95) != 5 || grade(85) != 4 || grade(72) != 3 || grade(60) != 2 || grade(40) != 1 {
        ret 2
    }

    let x: int = 8
    let nested: int = if (x > 5) {
        if x % 2 == 0 {
            10
        }
        else {
            20
        }
    }
    else {
        30
    }
    let block_cond: int = if {
        let d: int = x * 2
        d == 16
    } {
        15
    } else {
        99
    }
    if nested + block_cond != 25 { ret 3 }

    // First-class if/else in arithmetic, unary, assignment, and call arguments.
    let v: int = 10 + if true { 2 } else { 5 } * 4
    v = if v == 18 { v + 2 } else { 0 }
    v += if false { 100 } else { 5 }
    let neg_if: int = -if true { 3 } else { 9 }
    if v != 25 || neg_if != -3 { ret 4 }

    // Standalone unit `if`, one-arm mutations, SSA joins, and dangling-else binding.
    let acc: int = 10
    if acc > 5 {
        acc += 7
    }
    if acc < 0 {
        acc += 100
    }
    if acc == 17 {
        acc *= 2
    } else {
        acc = 0
    }
    if acc != 34 { ret 5 }

    // Dangling else binds to inner if; condition side effects evaluate once.
    let evals: int = 0
    let branch_out: int = 0
    if { evals += 1\n false } {
        branch_out = 1
    } else if { evals += 1\n true } {
        branch_out = 2
    } else if { evals += 1\n true } {
        branch_out = 3
    }
    if evals != 2 || branch_out != 2 { ret 6 }

    // Untaken branch with div-by-zero must not execute.
    let safe: int = if true { 42 } else { 1 / (2 - 2) }
    if safe != 42 { ret 7 }

    // Branch isolation: inner shadowing must not leak or mutate outer.
    let outer: int = 10
    let shadowed: int = if true {
        let outer: int = 99
        outer + 1
    } else {
        0
    }
    if outer != 10 || shadowed != 100 { ret 8 }

    0
}
"
        ),
        0
    );
}

#[test]
fn for_loops_ranges_break_cont_and_early_ret() {
    assert_eq!(
        compile_source_and_run(
            "cf_loops_and_ret",
            "\
fn early_ret_with_tail(x: int): int {
    if x < 0 {
        ret -x
    }
    x * 2
}

fn unit_early_ret(flag: bln) {
    if flag {
        ret
    }
    let unreachable_if_flag: int = 1
}

fn dead_code_after_terminators(x: int): int {
    let acc: int = 0
    for i: int in 0..5 {
        if i == 3 {
            break
            acc += 1000
        }
        acc += i
        if i == 1 {
            cont
            acc += 500
        }
        acc += 10
    }
    if x == 0 {
        ret acc
        acc += 999
    }
    ret 0
}

fn diverging_exprs(x: int): int {
    let v: int = if x > 0 {
        x * 3
    } else {
        ret 99
    }
    v + 1
}

fn dead_break_after_ret(): int {
    for {
        ret 17
        break
    }
}

fn sink(x: int): [] {}

fn call_arg_diverges(): int {
    sink({ ret 19 })
}

fn if_cond_diverges(): int {
    if { ret 6 } {
        []
    }
}

fn multi_exit(limit: int, skip_ret: bln): int {
    let a: int = 0
    let b: int = 0
    for i: int in 0..limit {
        if i % 4 == 0 {
            a += 1
            cont
        } else if i % 4 == 1 {
            b += 2
            cont
        } else if i == 10 {
            a += 10
            break
        } else if i == 7 && !skip_ret {
            ret a * 10 + b
        } else {
            a += 3
            b += 1
        }
    }
    a * 10 + b
}

fn main(): int {
    // Exclusive, inclusive, negative, and empty ranges.
    let s1: int = 0
    for i: int in 0..5 { s1 += i }
    if s1 != 10 { ret 1 }

    let s2: int = 0
    for i: int in 0..=5 { s2 += i }
    if s2 != 15 { ret 2 }

    let s3: int = 0
    for i: int in -3..=3 { s3 += i }
    if s3 != 0 { ret 3 }

    let empty_count: int = 0
    for i: int in 5..5 { empty_count += 1 }
    for i: int in 5..2 { empty_count += 1 }
    for i: int in 5..=4 { empty_count += 1 }
    if empty_count != 0 { ret 4 }

    // Exclusive/inclusive boundary at i32::MAX must not wrap into an infinite loop.
    let max: int = 2147483647
    let max_excl: int = 0
    for i: int in (max - 2)..max { max_excl += 1 }
    let max_incl: int = 0
    for i: int in (max - 2)..=max { max_incl += 1 }
    if max_excl != 2 || max_incl != 3 { ret 5 }

    // Anonymous range loops (`for start..end` and `for start..=end`), including typed bounds,
    // empty ranges, `break`/`cont`, and nesting.
    let anon_excl: int = 0
    for 0..10 { anon_excl += 1 }
    let anon_incl: int = 0
    for 0..=4 { anon_incl += 1 }
    let limit: ulng = 6
    let anon_ulng: int = 0
    for 0..limit {
        anon_ulng += 1
        if anon_ulng == 4 { break }
    }
    let anon_empty: int = 0
    for 5..5 { anon_empty += 1 }
    for 5..=4 { anon_empty += 1 }
    let anon_nested: int = 0
    for 0..3 {
        for 0..=2 {
            anon_nested += 1
        }
    }
    if anon_excl != 10 || anon_incl != 5 || anon_ulng != 4 || anon_empty != 0 || anon_nested != 9 {
        ret 14
    }

    // Conditional loop and infinite loop with break/cont, plus parallel phi swaps.
    let n: int = 0
    let a: int = 0
    let b: int = 1
    for n < 10 {
        let next: int = a + b
        a = b
        b = next
        n += 1
    }
    if a != 55 { ret 6 }

    // Nested loops: inner break/cont only affects inner loop.
    let grid: int = 0
    for r: int in 0..4 {
        for c: int in 0..5 {
            if c == 1 { cont }
            if c == 4 { break }
            grid += 1
        }
    }
    if grid != 12 { ret 7 }

    // Early returns, diverging expressions, and multi-exit loops.
    unit_early_ret(true)
    unit_early_ret(false)
    if early_ret_with_tail(-4) != 4 || early_ret_with_tail(5) != 10 { ret 8 }
    if dead_code_after_terminators(0) != 23 { ret 9 }
    if diverging_exprs(4) != 13 || diverging_exprs(0) != 99 { ret 10 }
    if dead_break_after_ret() + call_arg_diverges() + if_cond_diverges() != 42 { ret 11 }
    if multi_exit(12, false) != 117 || multi_exit(12, true) != 260 { ret 12 }

    // Unary minus on newline after `for` loop starts a new expression, not subtraction.
    let sum: int = 0
    for i: int in 0..4 { sum += i }
    let after_for: int = {
        for i: int in 0..1 {}
        -sum + 50
    }
    if after_for != 44 { ret 13 }

    0
}
"
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn if_else_taken_branch_trap() {
    const SIGFPE: i32 = 8;
    assert_eq!(
        compile_source_expect_signal(
            "cf_taken_branch_trap",
            "fn main(): int { if true { 1 / (2 - 2) } else { 0 } }\n"
        ),
        SIGFPE
    );
}
