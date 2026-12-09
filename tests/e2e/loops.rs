use crate::harness::compile_source_and_run;

#[test]
fn base_brf_loop_examples() {
    // Conditional loop from docs/examples/base.brf
    assert_eq!(
        compile_source_and_run(
            "base_for_cond",
            "\
fn main(): int {
    let i: int = 0
    let sum: int = 0

    for i < 10 {
        sum += i
        i += 1
    }

    sum
}
"
        ),
        45
    );

    // Range loop from docs/examples/base.brf
    assert_eq!(
        compile_source_and_run(
            "base_for_range",
            "\
fn main(): int {
    let sum: int = 0

    for i: int in 0..10 {
        sum += i
    }

    sum
}
"
        ),
        45
    );

    // Range loop with `break` from docs/examples/base.brf
    assert_eq!(
        compile_source_and_run(
            "base_for_break",
            "\
fn main(): int {
    let sum: int = 0

    for i: int in 0..10 {
        if i == 5 {
            break
        }

        sum += i
    }

    sum
}
"
        ),
        10
    );

    // Range loop with `cont` from docs/examples/base.brf
    assert_eq!(
        compile_source_and_run(
            "base_for_cont",
            "\
fn main(): int {
    let sum: int = 0

    for i: int in 0..10 {
        if i % 2 == 0 {
            cont
        }

        sum += i
    }

    sum
}
"
        ),
        25
    );

    // Range loop with `ret` from docs/examples/base.brf (plus non-zero match & fallthrough).
    assert_eq!(
        compile_source_and_run(
            "base_for_ret_zero",
            "\
fn main(): int {
    for i: int in 0..10 {
        if i % 2 == 0 {
            ret i
        }
    }
    0
}
"
        ),
        0
    );

    assert_eq!(
        compile_source_and_run(
            "base_for_ret_match_and_fallthrough",
            "\
fn first_even_gt(min: int): int {
    for i: int in 0..10 {
        if i > min && i % 2 == 0 {
            ret i
        }
    }
    77
}

fn main(): int {
    first_even_gt(3) + first_even_gt(20)
}
"
        ),
        4 + 77
    );
}

#[test]
fn infinite_loops_and_conditional_loop_edge_cases() {
    assert_eq!(
        compile_source_and_run(
            "infinite_and_cond_loop_edge_cases",
            "\
fn inf_odd_sum(): int {
    let i: int = 0
    let sum: int = 0
    for {
        i += 1
        if i % 2 == 0 {
            cont
        }
        sum += i
        if i >= 9 {
            break
        }
    }
    sum
}

fn inf_direct_ret(): int {
    let i: int = 0
    for {
        i += 1
        if i * i > 50 {
            ret i
        }
    }
}

fn zero_iter_cond(): int {
    let x: int = 10
    for false {
        x += 99
    }
    for x < 0 {
        x += 99
    }
    x
}

fn cond_eval_count(): int {
    let checks: int = 0
    let sum: int = 0
    for ({
        checks += 1
        checks <= 5
    }) {
        sum += checks
    }
    sum * 10 + checks
}

fn short_circuit_cond_guard(): int {
    let z: int = 4
    let count: int = 0
    for z > 0 && 100 / z >= 20 {
        count += 1
        z -= 2
    }
    count
}

fn main(): int {
    let ok: int = 0
    if inf_odd_sum() == 25 { ok += 1 }
    if inf_direct_ret() == 8 { ok += 2 }
    if zero_iter_cond() == 10 { ok += 4 }
    if cond_eval_count() == 156 { ok += 8 }
    if short_circuit_cond_guard() == 2 { ok += 16 }
    ok
}
"
        ),
        31
    );
}

#[test]
fn range_loop_inclusive_exclusive_and_boundary_edge_cases() {
    assert_eq!(
        compile_source_and_run(
            "range_inclusive_empty_negative_and_i32_limits",
            "\
fn sum_inclusive(a: int, b: int): int {
    let s: int = 0
    for i: int in a..=b {
        s += i
    }
    s
}

fn sum_exclusive(a: int, b: int): int {
    let s: int = 0
    for i: int in a..b {
        s += i
    }
    s
}

fn count_i32_max_inclusive(): int {
    let count: int = 0
    for i: int in 2147483645..=2147483647 {
        count += 1
    }
    count
}

fn count_i32_max_single_and_cont(): int {
    let count: int = 0
    for i: int in 2147483647..=2147483647 {
        count += 1
    }
    for i: int in 2147483645..=2147483647 {
        count += 1
        cont
    }
    count
}

fn count_i32_min_bounds(): int {
    let count: int = 0
    for i: int in -2147483648..=-2147483646 {
        count += 1
    }
    for i: int in -2147483648..-2147483645 {
        count += 1
    }
    count
}

fn main(): int {
    let ok: int = 0
    if sum_inclusive(0, 10) == 55 { ok += 1 }
    if sum_inclusive(5, 5) == 5 { ok += 2 }
    if sum_inclusive(6, 5) == 0 && sum_exclusive(5, 5) == 0 && sum_exclusive(10, 2) == 0 {
        ok += 4
    }
    if sum_exclusive(-5, 5) == -5 && sum_inclusive(-5, 5) == 0 { ok += 8 }
    if count_i32_max_inclusive() == 3 { ok += 16 }
    if count_i32_max_single_and_cont() == 4 { ok += 32 }
    if count_i32_min_bounds() == 6 { ok += 64 }
    ok
}
"
        ),
        127
    );

    // Single evaluation of range bounds, bound snapshot isolation, outer var shadowing,
    // and mutating the loop variable inside the body.
    assert_eq!(
        compile_source_and_run(
            "range_bounds_eval_once_shadowing_and_counter_mutation",
            "\
fn main(): int {
    let starts: int = 0
    let ends: int = 0
    let sum: int = 0
    for i: int in { starts += 1\n 0 }..{ ends += 1\n 5 } {
        sum += i
    }

    let n: int = 4
    let n_iters: int = 0
    for i: int in 0..n {
        n += 10
        n_iters += 1
    }

    let i: int = 5
    let shadow_sum: int = 0
    for i: int in 0..i {
        shadow_sum += i
    }

    let step_count: int = 0
    for k: int in 0..=10 {
        step_count += 1
        k += 1
    }

    let ok: int = 0
    if starts == 1 && ends == 1 && sum == 10 { ok += 1 }
    if n_iters == 4 && n == 44 { ok += 2 }
    if shadow_sum == 10 && i == 5 { ok += 4 }
    if step_count == 6 { ok += 8 }
    ok
}
"
        ),
        15
    );
}

#[test]
fn nested_loops_break_cont_and_early_ret() {
    assert_eq!(
        compile_source_and_run(
            "nested_loops_primes_break_cont_and_deep_ret",
            "\
fn count_primes(limit: int): int {
    let primes: int = 0
    for n: int in 2..=limit {
        let is_prime: bool = true
        let d: int = 2
        for d * d <= n {
            if n % d == 0 {
                is_prime = false
                break
            }
            d += 1
        }
        if !is_prime {
            cont
        }
        primes += 1
    }
    primes
}

fn nested_break_and_cont(): int {
    let total: int = 0
    for i: int in 0..5 {
        if i == 1 {
            cont
        }
        if i == 4 {
            break
        }
        for j: int in 0..5 {
            if j == 2 {
                cont
            }
            if j == 4 {
                break
            }
            total += i * 10 + j
        }
    }
    total
}

fn pythagorean_first(): int {
    for a: int in 1..=5 {
        for b: int in a..=5 {
            for c: int in b..=5 {
                if a * a + b * b == c * c {
                    ret a * 10 + b + c
                }
            }
        }
    }
    0
}

fn main(): int {
    let ok: int = 0
    if count_primes(30) == 10 { ok += 1 }
    if nested_break_and_cont() == 162 { ok += 2 }
    if pythagorean_first() == 39 { ok += 4 }
    ok
}
"
        ),
        7
    );
}

#[test]
fn early_return_diverging_branches_and_dead_code() {
    assert_eq!(
        compile_source_and_run(
            "early_ret_diverging_if_and_unreachable_dead_code",
            "\
fn direct_ret(x: int): int {
    ret x + 1
}

fn exhaustive_if_ret(x: int): int {
    if x > 0 {
        ret 1
    } else {
        ret 2
    }
}

fn dead_code_after_terminators(zero: int): int {
    let sum: int = 0
    for i: int in 0..5 {
        if i == 1 {
            cont
            sum += 1 / zero
        }
        if i == 3 {
            break
            sum += 1 / zero
        }
        sum += i
    }
    ret sum + 10
    1 / zero
}

fn unit_bare_ret(flag: bool): [] {
    let zero: int = 0
    if flag {
        ret
    }
    let dummy: int = 1 / (zero + 1)
}

fn inferred_early_ret(x: int) {
    if x < 0 {
        ret -x
    }
    x * 2
}

fn diverging_if_expr(x: int): int {
    let v: int = if x > 0 {
        x * 3
    } else {
        ret 99
    }
    v + 1
}

fn main(): int {
    unit_bare_ret(true)
    unit_bare_ret(false)

    let ok: int = 0
    if direct_ret(9) == 10 { ok += 1 }
    if exhaustive_if_ret(5) == 1 && exhaustive_if_ret(-1) == 2 { ok += 2 }
    if dead_code_after_terminators(0) == 12 { ok += 4 }
    if inferred_early_ret(-4) == 4 && inferred_early_ret(5) == 10 { ok += 8 }
    if diverging_if_expr(4) == 13 && diverging_if_expr(0) == 99 { ok += 16 }
    ok
}
"
        ),
        31
    );
}

#[test]
fn loop_register_pressure_and_qbe_ssa_joins() {
    assert_eq!(
        compile_source_and_run(
            "loop_register_pressure_and_calls",
            "\
fn step_fn(a: int, b: int, c: int): int {
    (a + b) % c
}

fn main(): int {
    let v0: int = 1
    let v1: int = 2
    let v2: int = 3
    let v3: int = 4
    let v4: int = 5
    let v5: int = 6
    let v6: int = 7
    let v7: int = 8

    for i: int in 1..=6 {
        if i == 3 {
            v0 += step_fn(v1, v2, v4)
            cont
        }
        v1 += i
        v2 += v3 / 2
        v4 += v5 % 4
        if i == 5 {
            v6 += step_fn(v7, i, 5)
            break
        }
        v7 += 1
    }

    v0 + v1 + v2 + v3 + v4 + v5 + v6 + v7
}
"
        ),
        // i=1: v1=3, v2=5, v4=7, v7=9
        // i=2: v1=5, v2=7, v4=9, v7=10
        // i=3: v0 = 1 + (5+7)%9 = 4, cont
        // i=4: v1=9, v2=9, v4=11, v7=11
        // i=5: v1=14, v2=11, v4=13, v6 = 7 + (11+5)%5 = 8, break
        // sum = 4 + 14 + 11 + 4 + 13 + 6 + 8 + 11 = 71
        71
    );
}

#[test]
fn qbe_parallel_phi_swaps_and_high_iteration_stack_stability() {
    assert_eq!(
        compile_source_and_run(
            "qbe_cyclic_phi_swaps_reinit_and_100k_iters",
            "\
fn cyclic_rotate_6(): int {
    let a: int = 1
    let b: int = 2
    let c: int = 3
    let d: int = 4
    let e: int = 5
    let f: int = 6

    for i: int in 0..7 {
        let t: int = a
        a = b
        b = c
        c = d
        d = e
        e = f
        f = t
    }

    if a == 2 && b == 3 && c == 4 && d == 5 && e == 6 && f == 1 {
        1
    } else {
        0
    }
}

fn fib_iter(n: int): int {
    let a: int = 0
    let b: int = 1
    for i: int in 0..n {
        let next: int = a + b
        a = b
        b = next
    }
    a
}

fn loop_local_reinit(): int {
    let sum: int = 0
    for i: int in 0..5 {
        let local: int = i * 2
        if i == 2 {
            local += 100
        }
        sum += local
    }
    sum
}

fn high_iter_constant_stack(): int {
    let acc: int = 0
    for i: int in 0..100000 {
        let step: int = if i % 2 == 0 && i >= 0 { 1 } else { 0 }
        for j: int in 0..2 {
            acc += step
        }
    }
    acc
}

fn main(): int {
    let ok: int = 0
    if cyclic_rotate_6() == 1 { ok += 1 }
    if fib_iter(10) == 55 && fib_iter(11) == 89 { ok += 2 }
    if loop_local_reinit() == 120 { ok += 4 }
    if high_iter_constant_stack() == 100000 { ok += 8 }
    ok
}
"
        ),
        15
    );
}

#[test]
fn exclusive_range_counter_i32_max_wrap_guard_and_complex_bounds() {
    assert_eq!(
        compile_source_and_run(
            "range_i32_max_counter_mutation_rewind_and_complex_bounds",
            "\
fn add(a: int, b: int): int {
    a + b
}

fn mutate_to_i32_max_exclusive(): int {
    let count: int = 0
    for i: int in 0..10 {
        count += 1
        i = 2147483647
    }
    for i: int in 0..2147483647 {
        count += 1
        i = 2147483647
    }
    count
}

fn mutate_to_i32_max_inclusive(): int {
    let count: int = 0
    for i: int in 0..=10 {
        count += 1
        i = 2147483647
    }
    count
}

fn rewind_counter_once(): int {
    let rewound: bool = false
    let count: int = 0
    for i: int in 0..5 {
        count += 1
        if i == 2 && !rewound {
            rewound = true
            i = 0
        }
    }
    count
}

fn complex_and_compact_ranges(): int {
    let s: int = 0
    for i: int in 0..-1 {
        s += 99
    }
    for i: int in (if true { 1 } else { 9 })..(add(2, 3) + 1) {
        s += i
    }
    for{break}
    let a:int=0
    for a<3{a+=1}
    for i:int in 0..4{s+=i}
    for i:int in 0..=4{s+=i}
    s + a
}

fn main(): int {
    let ok: int = 0
    if mutate_to_i32_max_exclusive() == 2 { ok += 1 }
    if mutate_to_i32_max_inclusive() == 1 { ok += 2 }
    if rewind_counter_once() == 7 { ok += 4 }
    if complex_and_compact_ranges() == 34 { ok += 8 }
    ok
}
"
        ),
        15
    );
}

#[test]
fn control_flow_inside_conditions_bounds_ret_and_call_args() {
    assert_eq!(
        compile_source_and_run(
            "break_cont_ret_in_subexpressions_bounds_and_calls",
            "\
fn add(a: int, b: int): int {
    a + b
}

fn break_in_inner_cond_breaks_outer(): int {
    let sum: int = 0
    for i: int in 0..5 {
        for ({
            if i == 3 {
                break
            }
            false
        }) {
            sum += 100
        }
        sum += i
    }
    sum
}

fn cont_in_inner_bound_continues_outer(): int {
    let sum: int = 0
    for i: int in 0..5 {
        for j: int in 0..({
            if i == 2 {
                cont
            }
            2
        }) {
            sum += 1
        }
    }
    sum
}

fn break_inside_ret_expr(): int {
    for i: int in 0..5 {
        ret {
            if i == 0 {
                break
            }
            i + 10
        }
    }
    99
}

fn cont_inside_ret_expr(): int {
    for i: int in 0..5 {
        ret {
            if i < 3 {
                cont
            }
            i * 10
        }
    }
    99
}

fn ret_in_call_args(x: int): int {
    add(
        {
            if x == 0 {
                ret 100
            }
            x
        },
        {
            if x == 1 {
                ret 200
            }
            x * 2
        }
    )
}

fn ret_in_binary_and_logical(flag: bool): int {
    let skipped: bool = false && {
        ret 99
    }
    let a: int = 10 + {
        if flag {
            ret 77
        }
        5
    }
    if skipped { 0 } else { a }
}

fn ret_in_logical_rhs(flag: bool): int {
    let ok: bool = true && {
        if flag {
            ret 88
        }
        true
    }
    if ok { 1 } else { 0 }
}

fn nested_ret(): int {
    ret {
        ret 42
    }
}

fn main(): int {
    let ok: int = 0
    if break_in_inner_cond_breaks_outer() == 3 { ok += 1 }
    if cont_in_inner_bound_continues_outer() == 8 { ok += 2 }
    if break_inside_ret_expr() == 99 { ok += 4 }
    if cont_inside_ret_expr() == 30 { ok += 8 }
    if ret_in_call_args(0) == 100 && ret_in_call_args(1) == 200 && ret_in_call_args(5) == 15 {
        ok += 16
    }
    if ret_in_binary_and_logical(true) == 77 && ret_in_binary_and_logical(false) == 15 {
        ok += 32
    }
    if ret_in_logical_rhs(true) == 88 && ret_in_logical_rhs(false) == 1 { ok += 64 }
    if nested_ret() == 42 { ok += 128 }
    ok
}
"
        ),
        255
    );
}

#[test]
fn critical_edges_multi_exit_loops_and_inferred_ret_only() {
    assert_eq!(
        compile_source_and_run(
            "critical_edges_nested_inf_and_newline_unary_after_for",
            "\
fn multi_exit(limit: int, skip_ret: bool): int {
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

fn nested_infinite_break_inner_ret_outer(): int {
    let x: int = 0
    for {
        for {
            x += 7
            break
        }
        ret x * 6
    }
}

fn inferred_ret_only(x: int) {
    if x > 0 {
        ret 10
    } else {
        ret 20
    }
}

fn ret_neg_and_bare_ret_newline(x: int): int {
    ret -x
}

fn bare_ret_then_dead_neg(x: int): [] {
    ret
    -x
}

fn unary_after_for(): int {
    let x: int = 0
    for i: int in 0..4 {
        x += i
    }
    -x + 50
}

fn main(): int {
    bare_ret_then_dead_neg(5)
    let ok: int = 0
    if multi_exit(12, false) == 117 { ok += 1 }
    if multi_exit(12, true) == 260 && multi_exit(6, false) == 86 { ok += 2 }
    if nested_infinite_break_inner_ret_outer() == 42 { ok += 4 }
    if inferred_ret_only(1) == 10 && inferred_ret_only(0) == 20 { ok += 8 }
    if ret_neg_and_bare_ret_newline(-15) == 15 { ok += 16 }
    if unary_after_for() == 44 { ok += 32 }
    ok
}
"
        ),
        63
    );
}
