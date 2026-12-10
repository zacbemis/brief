use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn arithmetic_precedence_boundaries_and_wrapping() {
    assert_eq!(
        compile_source_and_run(
            "basics_arithmetic",
            "\
fn main(): int {
    // Precedence, associativity, grouping, unary +/-, and leading zeros.
    if 1 + 2 * 3 != 7 { ret 1 }
    if (1 + 2) * 3 != 9 { ret 2 }
    if (10 + 2) * 3 - 4 / 2 != 34 { ret 3 }
    if 20 - 7 - 3 != 10 { ret 4 }
    if 24 / 6 / 2 != 2 { ret 5 }
    if 17 % 5 != 2 { ret 6 }
    if -3 + 10 != 7 { ret 7 }
    if --5 != 5 || +-5 != -5 || -+5 != -5 { ret 8 }
    if 0000000000000000042 != 42 { ret 9 }

    // Signed division and remainder across all 4 sign quadrants (truncation toward zero).
    if 17 / 5 != 3 || 17 % 5 != 2 { ret 10 }
    if 17 / -5 != -3 || 17 % -5 != 2 { ret 11 }
    if -17 / 5 != -3 || -17 % 5 != -2 { ret 12 }
    if -17 / -5 != 3 || -17 % -5 != -2 { ret 13 }

    // 32-bit two's complement boundaries and wrapping.
    let min: int = -2147483648
    let max: int = 2147483647
    if max + 1 != min { ret 14 }
    if min - 1 != max { ret 15 }
    if -min != min { ret 16 }
    if min + min != 0 || max + max != -2 { ret 17 }
    if min / 2 != -1073741824 || min % 2 != 0 { ret 18 }
    if min / min != 1 || min % min != 0 { ret 19 }
    if -00000000002147483648 != min { ret 20 }

    // Newline continuation rules: `*`/`/`/`%` continue outside parens; trailing `+`/`-` continue;
    // leading `+`/`-` on a new line outside parens starts a new statement.
    let a: int = 6
        * 7
    let b: int = a
        / 2
    let c: int = b
        % 5
    let d: int = c +
        10 -
        3
    let e: int = 100
    let cont_res: int = {
        e
        -e + d + a + b + 30
    }
    if cont_res != 1 { ret 21 }

    // Deeply nested parens/blocks/unary.
    let deep: int = ((((((((42))))))))
    if deep != 42 { ret 22 }

    0
}
"
        ),
        0
    );
}

#[test]
fn variables_scoping_shadowing_and_assignments() {
    assert_eq!(
        compile_source_and_run(
            "basics_vars_scoping_assignments",
            "\
fn main(): int {
    // Plain and compound assignments with RHS precedence.
    let x: int = 10
    x = x + 5
    if x != 15 { ret 1 }
    x += 2 * 3
    if x != 21 { ret 2 }
    x -= 1 + 4
    if x != 16 { ret 3 }
    x *= 1 + 2
    if x != 48 { ret 4 }
    x /= 2 + 4
    if x != 8 { ret 5 }
    x %= 2 + 3
    if x != 3 { ret 6 }

    // Compound assignment evaluates LHS old value before RHS mutates LHS.
    let a: int = 3
    a += {
        a = 100
        5
    }
    let b: int = 20
    b -= {
        b = 100
        7
    }
    let c: int = 3
    c *= {
        c += 2
        c
    }
    let d: int = 40
    d /= {
        d = 100
        8
    }
    let e: int = 23
    e %= {
        e = 100
        7
    }
    if a != 8 || b != 13 || c != 15 || d != 5 || e != 2 { ret 7 }

    // Plain assignment operand eval order (left-to-right).
    let lhs_mut: int = 1
    lhs_mut = {
        lhs_mut = 10
        lhs_mut + 5
    } + lhs_mut
    let rhs_mut: int = 1
    rhs_mut = rhs_mut + {
        rhs_mut = 10
        rhs_mut + 5
    }
    if lhs_mut != 25 || rhs_mut != 16 { ret 8 }

    // Nested block shadowing, initializer mutating outer variable, and cross-type shadowing.
    let outer: int = 5
    let inner: int = {
        let outer: int = {
            outer += 10
            outer * 2
        }
        outer += 1
        outer
    }
    if outer != 15 || inner != 31 { ret 9 }

    let flag: bln = true
    let cross_ok: bln = {
        let outer: bln = flag
        outer = false
        !outer
    }
    let cross_int: int = {
        let flag: int = outer + 7
        flag *= 2
        flag
    }
    if !cross_ok || !flag || cross_int != 44 { ret 10 }

    // Self-operations on i32::MIN must wrap/succeed without trapping.
    let m: int = -2147483648
    let s1: int = m
    s1 -= s1
    let s2: int = m
    s2 /= s2
    let s3: int = m
    s3 %= s3
    let s4: int = m
    s4 += s4
    if s1 != 0 || s2 != 1 || s3 != 0 || s4 != 0 { ret 11 }

    // Block inside grouping parens followed by newline ops.
    let grouped: int = (
        {
            let t: int = 20
            -t
        }
        + 35
        - {
            let u: int = 5
            +u
        }
    )
    if grouped != 10 { ret 12 }

    0
}
"
        ),
        0
    );
}

#[test]
fn booleans_comparisons_and_short_circuit() {
    assert_eq!(
        compile_source_and_run(
            "basics_booleans_and_short_circuit",
            "\
fn check_de_morgan(a: bln, b: bln): bln {
    !(a && b) == (!a || !b) && !(a || b) == (!a && !b)
}

fn check_rel_neg(x: int, y: int): bln {
    !(x < y) == (x >= y)
        && !(x <= y) == (x > y)
        && !(x == y) == (x != y)
}

fn safe_div_gt(a: int, b: int, limit: int): bln {
    b != 0 && !(a == -2147483648 && b == -1) && a / b > limit
}

fn main(): int {
    // Literals, `!`, comparisons, and signed boundary ordering.
    let min: int = -2147483648
    let max: int = 2147483647
    if !true || !!false { ret 1 }
    if !(min < max && min <= min && max > min && max >= max) { ret 2 }
    if !(min != max && min == min && (true == true) && (true != false)) { ret 3 }

    // C operator precedence: arithmetic > relational > equality > `&&` > `||`.
    if !(true || false && false) { ret 4 }
    if !(1 + 2 == 3 && 4 * 2 > 7 || false) { ret 5 }
    if (1 < 2) != (3 > 2) { ret 6 }

    // De Morgan and relational negation identities.
    if !(check_de_morgan(false, false)
        && check_de_morgan(false, true)
        && check_de_morgan(true, false)
        && check_de_morgan(true, true))
    {
        ret 7
    }
    if !(check_rel_neg(min, max) && check_rel_neg(max, min) && check_rel_neg(-5, -5)) {
        ret 8
    }

    // Short-circuit side effects and div-by-zero / i32::MIN / -1 guards.
    let ticks: int = 0
    let sc1: bln = false && {
        ticks += 1
        true
    }
    let sc2: bln = true || {
        ticks += 10
        false
    }
    let sc3: bln = true && {
        ticks += 100
        true
    }
    let sc4: bln = false || {
        ticks += 1000
        false
    }
    if sc1 || !sc2 || !sc3 || sc4 || ticks != 1100 { ret 9 }

    if !safe_div_gt(20, 4, 3) { ret 10 }
    if safe_div_gt(20, 0, 3) { ret 11 }
    if safe_div_gt(min, -1, 0) { ret 12 }
    if !safe_div_gt(-20, -4, 4) { ret 13 }

    // Left-to-right evaluation inside `==`.
    let x: int = 2
    let eq_mut: bln = {
        x += 3
        x * 2
    } == {
        x += 1
        x * 2 - 2
    }
    if !eq_mut || x != 6 { ret 14 }

    0
}
"
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn runtime_arithmetic_and_short_circuit_traps() {
    for (name, src) in [
        ("trap_div_zero", "fn main(): int { 42 / (5 - 5) }\n"),
        ("trap_rem_zero", "fn main(): int { 42 % (5 - 5) }\n"),
        (
            "trap_min_div_neg1",
            "fn main(): int { let a: int = -2147483648\n a /= -1\n a }\n",
        ),
        (
            "trap_min_rem_neg1",
            "fn main(): int { let a: int = -2147483648\n a %= -1\n a }\n",
        ),
        (
            "trap_sht_min_div_neg1",
            "fn main(): int { let a: sht = -32768\n let b: sht = -1\n @convert(int, a / b) }\n",
        ),
        (
            "trap_sht_min_rem_neg1",
            "fn main(): int { let a: sht = -32768\n @convert(int, a % -1) }\n",
        ),
        (
            "trap_lng_min_div_neg1",
            "fn main(): int { let a: lng = -9223372036854775808\n let b: lng = -1\n if a / b == 0 { 0 } else { 1 } }\n",
        ),
        (
            "trap_lng_min_rem_neg1",
            "fn main(): int { let a: lng = -9223372036854775808\n if a % -1 == 0 { 0 } else { 1 } }\n",
        ),
        (
            "trap_byt_div_zero",
            "fn main(): int { let a: byt = 10\n let b: byt = 0\n @convert(int, a / b) }\n",
        ),
        (
            "trap_non_skipped_and_rhs",
            "fn main(): int { let z: int = 0\n if true && (1 / z == 0) { 1 } else { 0 } }\n",
        ),
        (
            "trap_non_skipped_or_rhs",
            "fn main(): int { let z: int = 0\n if false || (1 / z == 0) { 1 } else { 0 } }\n",
        ),
    ] {
        let sig = compile_source_expect_signal(name, src);
        assert!(
            sig > 0,
            "case `{name}` did not terminate with a trap signal"
        );
    }
}
