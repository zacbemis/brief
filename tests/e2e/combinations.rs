use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn parser_newline_and_block_combinations() {
    // Block inside call args resets paren_depth for `-x`, then restores paren_depth for `+ 15`.
    assert_eq!(
        compile_source_and_run(
            "combo_block_in_call_arg_paren_depth",
            "\
fn add(a: int, b: int) {
    a + b
}

fn main() {
    add(
        {
            let x: int = 10
            -x
        }
        + 15,
        7
    )
}
"
        ),
        12
    );

    // Block inside grouping parens followed by newline `+` and `-`.
    assert_eq!(
        compile_source_and_run(
            "combo_block_in_parens_newline_ops",
            "\
fn main() {
    (
        {
            let a: int = 20
            -a
        }
        + 35
        - {
            let b: int = 5
            +b
        }
    )
}
"
        ),
        10
    );

    // `*`, `/`, `%` on a new line outside parens continue the expression; `+`/`-` start a new statement;
    // trailing binary ops before a newline continue onto the next line.
    assert_eq!(
        compile_source_and_run(
            "combo_newline_continuation_rules",
            "\
fn main() {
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
    -e + d + a + b + 30
}
"
        ),
        1 // a=42, b=21, c=1, d=8, e=100 => -100 + 8 + 42 + 21 + 30 = 1
    );

    // `ident\n(expr)` outside parens is NOT a call; inside parens or call args it IS a call.
    assert_eq!(
        compile_source_and_run(
            "combo_newline_lparen_in_and_out_of_parens",
            "\
fn triple(x: int) {
    x * 3
}

fn add(a: int, b: int) {
    a + b
}

fn main() {
    let x: int = 5
    let a: int = {
        x
        (x + 7)
    }
    let b: int = (triple
        (4))
    let c: int = add(
        triple
        (2),
        1
    )
    a + b + c
}
"
        ),
        31 // a=12, b=12, c=7 => 31
    );

    // Chained expression blocks directly inside binary and unary arithmetic.
    assert_eq!(
        compile_source_and_run(
            "combo_chained_expr_blocks",
            "\
fn main() {
    {
        let a: int = 3
        a
    } + {
        let a: int = 4
        a
    } * -{
        let a: int = 2
        -a
    }
}
"
        ),
        11 // 3 + 4 * 2
    );

    // Multiple functions on a single line with zero extra whitespace and compact unary/compound ops.
    assert_eq!(
        compile_source_and_run(
            "combo_single_line_fns_and_compact_ops",
            "fn f(a:int,b:int){a+-b} fn g(x:int){f(x,-3)} fn main(){let x:int=10\nx+=--g(5)\nx}\n"
        ),
        18 // g(5) = 5 + 3 = 8; x = 10 + 8 = 18
    );

    // CRLF line endings, tabs, blank lines, and no trailing newline at EOF.
    assert_eq!(
        compile_source_and_run(
            "combo_crlf_tabs_no_trailing_nl",
            "fn add(a: int, b: int) {\r\n\r\n\ta += b\r\n\ta\r\n}\r\n\r\nfn main() {\r\n\tlet x: int = 12\r\n\tadd(x, 30)\r\n}"
        ),
        42
    );

    // Leading zeros on integer literals including i32::MIN.
    assert_eq!(
        compile_source_and_run(
            "combo_leading_zeros_and_min",
            "\
fn id(x: int) { x }

fn main() {
    let a: int = 00000000000000000000000000000000000000042
    let b: int = -00000000002147483648
    id(b) + 0000002147483647 + a + 000001
}
"
        ),
        42 // -2147483648 + 2147483647 + 42 + 1 = 42
    );
}

#[test]
fn eval_order_mutation_and_compound_combinations() {
    // Compound assignment desugars to `x = x op rhs` evaluated left-to-right:
    // LHS loads old `x` BEFORE `rhs` block mutates `x`.
    assert_eq!(
        compile_source_and_run(
            "combo_compound_rhs_mutates_lhs_all_ops",
            "\
fn main() {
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
    a + b + c + d + e
}
"
        ),
        43 // a=8, b=13, c=15, d=5, e=2 => 43
    );

    // Plain assignment: compare `lhs_mut + x` vs `x + rhs_mut`.
    assert_eq!(
        compile_source_and_run(
            "combo_assign_operand_eval_order",
            "\
fn main() {
    let x: int = 1
    x = {
        x = 10
        x + 5
    } + x

    let y: int = 1
    y = y + {
        y = 10
        y + 5
    }

    x + y
}
"
        ),
        41 // x = 15 + 10 = 25; y = 1 + 15 = 16; 25 + 16 = 41
    );

    // Compound assignment whose RHS is a call whose arguments mutate the LHS variable.
    assert_eq!(
        compile_source_and_run(
            "combo_compound_with_mutating_call_args",
            "\
fn mix(a: int, b: int) {
    a * 10 + b
}

fn main() {
    let x: int = 2
    x += mix(
        {
            x *= 3
            x
        },
        {
            x -= 1
            x
        }
    )
    x
}
"
        ),
        67 // old x=2; arg0 -> x=6 (6); arg1 -> x=5 (5); mix(6,5)=65; 2+65=67
    );

    // 4-argument call mutating a shared local left-to-right, plus post-call check.
    assert_eq!(
        compile_source_and_run(
            "combo_four_mutating_args_ltr",
            "\
fn encode(a: int, b: int, c: int, d: int) {
    a * 1 + b * 2 + c * 4 + d * 8
}

fn main() {
    let x: int = 1
    let r: int = encode(
        {
            x += 1
            x
        },
        {
            x *= 2
            x
        },
        {
            x += 3
            x
        },
        {
            x -= 1
            x
        }
    )
    r + x
}
"
        ),
        92 // x: 2, 4, 7, 6 => r = 2 + 8 + 28 + 48 = 86; 86 + 6 = 92
    );

    // Unary minus on a mutating block passed before reading the mutated local.
    assert_eq!(
        compile_source_and_run(
            "combo_unary_mutating_block_in_call",
            "\
fn sub(a: int, b: int) {
    a - b
}

fn main() {
    let x: int = 5
    sub(
        -{
            x += 3
            x
        },
        x
    ) + 20
}
"
        ),
        4 // sub(-8, 8) + 20 = 4
    );
}

#[test]
fn shadowing_scoping_and_namespace_combinations() {
    // Shadowing initializer mutates outer `x`, then inner `x` is mutated independently.
    assert_eq!(
        compile_source_and_run(
            "combo_shadow_init_mutates_outer",
            "\
fn main() {
    let x: int = 5
    let inner: int = {
        let x: int = {
            x += 10
            x * 2
        }
        x += 1
        x
    }
    inner + x
}
"
        ),
        46 // outer x becomes 15; inner x = 30 -> 31; 31 + 15 = 46
    );

    // 3-level nested shadowing starting from a function parameter.
    assert_eq!(
        compile_source_and_run(
            "combo_three_level_param_shadowing",
            "\
fn nested(x: int) {
    let level1: int = {
        let x: int = x + 10
        let level2: int = {
            let x: int = x * 2
            let level3: int = {
                let x: int = x - 5
                x += 1
                x
            }
            x += 3
            level3 + x
        }
        x += 2
        level2 + x
    }
    x += 1
    level1 + x
}

fn main() {
    nested(3)
}
"
        ),
        70 // param x=3 -> l1 x=13 -> l2 x=26 -> l3 x=21->22; l2 x->29, level2=51; l1 x->15, level1=66; param x->4 -> 70
    );
}

#[test]
fn shadowing_functions_and_isolation() {
    // Parameter sharing its own function's name, plus inner block shadowing a function name
    // and calling the function again once the inner block exits.
    assert_eq!(
        compile_source_and_run(
            "combo_fn_name_shadowed_by_param_and_local",
            "\
fn bump(bump: int) {
    bump + 1
}

fn main() {
    let a: int = {
        let bump: int = bump(10)
        bump * 2
    }
    bump(a)
}
"
        ),
        23 // bump(10)=11; a=22; bump(22)=23
    );

    // Local variable named `main` inside `main()`.
    assert_eq!(
        compile_source_and_run(
            "combo_local_named_main",
            "\
fn main() {
    let main: int = 40
    main += 2
    main
}
"
        ),
        42
    );

    // Multiple functions with identical param/local names calling each other with mutations.
    assert_eq!(
        compile_source_and_run(
            "combo_same_local_names_across_frames",
            "\
fn leaf(x: int, y: int) {
    let z: int = x + y
    x = 99
    y = 88
    z
}

fn mid(x: int, y: int) {
    let z: int = leaf(x + 1, y + 2)
    x += z
    y += 1
    x + y
}

fn main() {
    let x: int = 3
    let y: int = 4
    let z: int = mid(x, y)
    z + x + y
}
"
        ),
        25 // leaf(4,6)=10; mid: x=3+10=13, y=5 -> 18; main: 18+3+4 = 25
    );

    // Shadowing inside a call argument does NOT mutate outer variable.
    assert_eq!(
        compile_source_and_run(
            "combo_shadow_inside_call_arg",
            "\
fn add(a: int, b: int) {
    a + b
}

fn main() {
    let x: int = 10
    add(
        {
            let x: int = x + 5
            x += 100
            x
        },
        x
    )
}
"
        ),
        125 // 115 + 10
    );
}

#[test]
fn abi_register_pressure_and_spilling() {
    // 20 live locals held across multiple multi-arg calls that also do div/rem and have locals.
    assert_eq!(
        compile_source_and_run(
            "combo_high_register_pressure_across_calls",
            "\
fn clobber(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int) {
    let t1: int = (a + b + c + d) / 2
    let t2: int = (e + f + g + h) % 7
    let t3: int = (a * h - b * g) / 3
    let t4: int = (c * f + d * e) % 11
    t1 + t2 + t3 + t4
}

fn main() {
    let v1: int = 1
    let v2: int = 2
    let v3: int = 3
    let v4: int = 4
    let v5: int = 5
    let v6: int = 6
    let v7: int = 7
    let v8: int = 8
    let v9: int = 9
    let v10: int = 10
    let v11: int = 11
    let v12: int = 12
    let v13: int = 13
    let v14: int = 14
    let v15: int = 15
    let v16: int = 16
    let v17: int = 17
    let v18: int = 18
    let v19: int = 19
    let v20: int = 20

    let c1: int = clobber(v1, v2, v3, v4, v5, v6, v7, v8)
    let c2: int = clobber(v13, v14, v15, v16, v17, v18, v19, v20)

    let sum: int = (v1 + v2 + v3 + v4 + v5 + v6 + v7 + v8 + v9 + v10
        + v11 + v12 + v13 + v14 + v15 + v16 + v17 + v18 + v19 + v20)

    (sum + c1 + c2) % 200
}
"
        ),
        // sum = 210
        // c1: t1=(1+2+3+4)/2=5, t2=(5+6+7+8)%7=26%7=5, t3=(8-14)/3=-2, t4=(18+20)%11=5 => 13
        // c2: t1=(13+14+15+16)/2=29, t2=(17+18+19+20)%7=74%7=4, t3=(260-266)/3=-2, t4=(270+272)%11=542%11=3 => 34
        // (210 + 13 + 34) % 200 = 257 % 200 = 57
        57
    );

    // SysV ABI boundary: odd and even stack-argument counts (7, 9, and 12 args)
    // plus every argument computed by a nested call!
    assert_eq!(
        compile_source_and_run(
            "combo_sysv_stack_args_7_9_12",
            "\
fn id(x: int) { x }
fn add2(a: int, b: int) { a + b }

fn sum7(a: int, b: int, c: int, d: int, e: int, f: int, g: int) {
    a + b + c + d + e + f + g * 2
}

fn sum9(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int, i: int) {
    (i - a) + (h - b) + (g - c) + d + e + f
}

fn sum12(
    a1: int, a2: int, a3: int, a4: int, a5: int, a6: int,
    a7: int, a8: int, a9: int, a10: int, a11: int, a12: int
) {
    a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11 + a12
}

fn main() {
    let r7: int = sum7(id(1), id(2), id(3), id(4), id(5), id(6), id(7))
    let r9: int = sum9(id(1), id(2), id(3), id(4), id(5), id(6), id(10), id(20), id(30))
    let r12: int = sum12(
        add2(1, 0), add2(1, 1), add2(1, 2), add2(1, 3),
        add2(2, 3), add2(3, 3), add2(3, 4), add2(4, 4),
        add2(4, 5), add2(5, 5), add2(5, 6), add2(6, 6)
    )
    (r7 + r9 + r12) % 200
}
"
        ),
        // r7 = 1+2+3+4+5+6+14 = 35
        // r9 = (30-1)+(20-2)+(10-3)+4+5+6 = 29+18+7+15 = 69
        // r12 = 1+2+...+12 = 78
        // 35 + 69 + 78 = 182
        182
    );

    // Interleaved signed div/rem live values held across calls that also perform div/rem.
    assert_eq!(
        compile_source_and_run(
            "combo_interleaved_div_rem_calls",
            "\
fn divrem(a: int, b: int) {
    a / b + a % b
}

fn main() {
    let q1: int = -17 / 5
    let r1: int = -17 % 5
    let c1: int = divrem(29, -4)
    let q2: int = 29 / -4
    let r2: int = 29 % -4
    let c2: int = divrem(-29, -4)
    q1 + r1 + c1 + q2 + r2 + c2 + 50
}
"
        ),
        // q1=-3, r1=-2
        // c1 = -7 + 1 = -6
        // q2=-7, r2=1
        // c2 = 7 + (-1) = 6
        // -3 - 2 - 6 - 7 + 1 + 6 + 50 = 39
        39
    );
}

#[test]
fn return_inference_dag_and_graph_combinations() {
    // Diamond dependency in inferred return types defined in reverse order.
    assert_eq!(
        compile_source_and_run(
            "combo_inferred_diamond_dag",
            "\
fn main() {
    left(5) + right(5)
}

fn left(x: int) {
    leaf(x) + 10
}

fn right(x: int) {
    leaf(x) * 3
}

fn leaf(x: int) {
    x + 2
}
"
        ),
        38 // leaf(5)=7; left=17; right=21; 17+21=38
    );

    // 8-function scrambled chain with all inferred return types.
    assert_eq!(
        compile_source_and_run(
            "combo_scrambled_inferred_chain",
            "\
fn f4(x: int) { f5(x) + 4 }
fn main() { f1(1) }
fn f7(x: int) { x + 7 }
fn f2(x: int) { f3(x) + 2 }
fn f6(x: int) { f7(x) + 6 }
fn f1(x: int) { f2(x) + 1 }
fn f5(x: int) { f6(x) + 5 }
fn f3(x: int) { f4(x) + 3 }
"
        ),
        29 // 1 + 1+2+3+4+5+6+7 = 29
    );

    // Unannotated wrapper calling an annotated recursive function, plus 3-cycle mutual recursion
    // broken by ONE explicit return type (both first and middle positions).
    assert_eq!(
        compile_source_and_run(
            "combo_annotated_recursion_cycles",
            "\
fn rec(n: int): int {
    rec(n)
}

fn wrap(n: int) {
    rec(n) + 1
}

fn cyc_a(x: int) {
    cyc_b(x) + 1
}

fn cyc_b(x: int): int {
    cyc_c(x) + 1
}

fn cyc_c(x: int) {
    cyc_a(x) + 1
}

fn helper_calls_main() {
    main()
}

fn main(): int {
    17
}
"
        ),
        17
    );
}

#[test]
fn symbol_collision_and_identifier_combinations() {
    // Functions named after libc symbols, QBE keywords, x86-64 registers, and `int`.
    assert_eq!(
        compile_source_and_run(
            "combo_symbol_collisions",
            "\
fn exit(x: int) { x + 1 }
fn abs(x: int) { -x }
fn puts(x: int) { x * 2 }
fn malloc(x: int) { x + 3 }
fn printf(x: int) { x + 4 }
fn div(a: int, b: int) { a / b }
fn rem(a: int, b: int) { a % b }
fn jmp(x: int) { x }
fn call(x: int) { x }
fn start(x: int) { x }
fn alloc4(x: int) { x }
fn _start(x: int) { x + 5 }
fn rax(rsp: int) { rsp + 1 }
fn rdi(rsi: int) { rsi + 1 }
fn loadw(int: int): int { int + 1 }

fn main() {
    exit(1) + abs(-2) + puts(3) + malloc(1) + printf(1) +
        div(10, 2) + rem(7, 4) + jmp(1) + call(1) + start(1) +
        alloc4(1) + _start(1) + rax(1) + rdi(1) + loadw(1)
}
"
        ),
        43 // 2+2+6+4+5+5+3+1+1+1+1+6+2+2+2 = 43
    );

    // Keyword-adjacent and underscore identifiers.
    assert_eq!(
        compile_source_and_run(
            "combo_keyword_adjacent_idents",
            "\
fn fn_1(let_1: int, _: int) {
    let __: int = let_1 + _
    let fna: int = 1
    let letx: int = 2
    let CamelCase: int = 3
    __ + fna + letx + CamelCase
}

fn main() {
    fn_1(10, 20)
}
"
        ),
        36
    );
}

#[test]
fn integer_edge_cases_with_functions_and_assignments() {
    // Passing i32::MIN and i32::MAX through calls, wrapping across function boundaries,
    // and non-trapping i32::MIN self-operations.
    assert_eq!(
        compile_source_and_run(
            "combo_i32_min_max_across_calls",
            "\
fn id(x: int) { x }
fn inc(x: int) { x + 1 }
fn dec(x: int) { x - 1 }
fn self_sub(x: int) { x -= x\n x }
fn self_div(x: int) { x /= x\n x }
fn self_rem(x: int) { x %= x\n x }
fn self_add(x: int) { x += x\n x }
fn self_neg(x: int) { x = -x\n x }

fn main() {
    let min: int = -2147483648
    let max: int = 2147483647
    let a: int = inc(max) - min
    let b: int = dec(min) - max
    let c: int = self_sub(min)
    let d: int = self_div(min)
    let e: int = self_rem(min)
    let f: int = self_add(min)
    let g: int = self_neg(min) - min
    let h: int = id(--2147483648) - min
    let i: int = id(+-2147483648) - min
    a + b + c + d + e + f + g + h + i + 40
}
"
        ),
        41 // a=0, b=0, c=0, d=1, e=0, f=0, g=0, h=0, i=0 => 41
    );

    // Signed division and remainder through function params and compound assignments
    // across all four sign quadrants.
    assert_eq!(
        compile_source_and_run(
            "combo_signed_div_rem_quadrants",
            "\
fn div_assign(a: int, b: int) {
    a /= b
    a
}

fn rem_assign(a: int, b: int) {
    a %= b
    a
}

fn main() {
    let d1: int = div_assign(17, 5)
    let r1: int = rem_assign(17, 5)
    let d2: int = div_assign(17, -5)
    let r2: int = rem_assign(17, -5)
    let d3: int = div_assign(-17, 5)
    let r3: int = rem_assign(-17, 5)
    let d4: int = div_assign(-17, -5)
    let r4: int = rem_assign(-17, -5)
    (d1 * 1 + r1 * 2 + d2 * 3 + r2 * 4 + d3 * 5 + r3 * 6 + d4 * 7 + r4 * 8) + 100
}
"
        ),
        // d1=3, r1=2, d2=-3, r2=2, d3=-3, r3=-2, d4=3, r4=-2
        // 3 + 4 - 9 + 8 - 15 - 12 + 21 - 16 = -16; -16 + 100 = 84
        84
    );
}

#[cfg(unix)]
#[test]
fn runtime_traps_through_function_calls() {
    const SIGFPE: i32 = 8;

    assert_eq!(
        compile_source_expect_signal(
            "combo_trap_min_div_neg1_in_callee",
            "\
fn divide(a: int, b: int) {
    a /= b
    a
}

fn main() {
    divide(-2147483648, -1)
}
"
        ),
        SIGFPE
    );

    assert_eq!(
        compile_source_expect_signal(
            "combo_trap_min_rem_neg1_in_callee",
            "\
fn modulo(a: int, b: int) {
    a %= b
    a
}

fn main() {
    modulo(-2147483648, -1)
}
"
        ),
        SIGFPE
    );

    assert_eq!(
        compile_source_expect_signal(
            "combo_trap_div_zero_from_param",
            "\
fn divide(a: int, b: int) {
    a / b
}

fn main() {
    divide(42, 5 - 5)
}
"
        ),
        SIGFPE
    );
}

#[test]
fn deep_nesting_stress() {
    // 40 nested parens, 25 nested blocks, and 41/40 chained unary minuses.
    let parens = format!("fn main() {{ {}42{} }}\n", "(".repeat(40), ")".repeat(40));
    assert_eq!(compile_source_and_run("combo_deep_parens_40", &parens), 42);

    let blocks = format!("fn main() {{ {}42{} }}\n", "{".repeat(25), "}".repeat(25));
    assert_eq!(compile_source_and_run("combo_deep_blocks_25", &blocks), 42);

    let odd_neg = format!("fn main() {{ {}42 + 100 }}\n", "-".repeat(41));
    assert_eq!(
        compile_source_and_run("combo_deep_unary_odd_41", &odd_neg),
        58
    );

    let even_neg = format!("fn main() {{ {}42 }}\n", "-".repeat(40));
    assert_eq!(
        compile_source_and_run("combo_deep_unary_even_40", &even_neg),
        42
    );
}

#[test]
fn math_and_boolean_operator_combinations() {
    // Classic C short-circuit guards: div-by-zero and i32::MIN / -1 overflow guards
    // combined with arithmetic, modulo, and relational checks.
    assert_eq!(
        compile_source_and_run(
            "combo_math_bool_short_circuit_guards",
            "\
fn is_multiple(x: int, k: int): bln {
    k != 0 && x % k == 0
}

fn safe_div_gt(a: int, b: int, limit: int): bln {
    b != 0 && !(a == -2147483648 && b == -1) && a / b > limit
}

fn main(): int {
    let mask: int = 0
    is_multiple(12, 4) && { mask += 1\n true }
    is_multiple(12, 0) && { mask += 2\n true }
    is_multiple(-15, 5) && { mask += 4\n true }
    safe_div_gt(20, 4, 3) && { mask += 8\n true }
    safe_div_gt(20, 0, 3) && { mask += 16\n true }
    safe_div_gt(-2147483648, -1, 0) && { mask += 32\n true }
    safe_div_gt(-20, -4, 4) && { mask += 64\n true }
    safe_div_gt(-20, 4, -5) && { mask += 128\n true }
    mask
}
"
        ),
        1 + 4 + 8 + 64
    );

    // 32-bit two's complement overflow/wrapping combined with signed comparisons.
    assert_eq!(
        compile_source_and_run(
            "combo_math_overflow_with_comparisons",
            "\
fn main(): int {
    let min: int = -2147483648
    let max: int = 2147483647
    let mask: int = 0
    (max + 1 == min) && { mask += 1\n true }
    (max + 1 < 0 && max + 1 < max) && { mask += 2\n true }
    (min - 1 == max && min - 1 > 0) && { mask += 4\n true }
    (-min == min && -min < 0) && { mask += 8\n true }
    (min + min == 0 && max + max == -2) && { mask += 16\n true }
    (min / 2 == -1073741824 && min % 2 == 0) && { mask += 32\n true }
    mask
}
"
        ),
        1 + 2 + 4 + 8 + 16 + 32
    );

    // Side-effecting arithmetic blocks, compound assignments, and nested calls inside boolean expressions.
    assert_eq!(
        compile_source_and_run(
            "combo_math_bool_mutations_and_nested_calls",
            "\
fn add(x: int, y: int) { x + y }
fn multiply(x: int, y: int): int { x * y }
fn in_range(x: int, min: int, max: int): bln { x >= min && x <= max }
fn is_invalid(x: int): bln { x < 0 || x > 100 }
fn compare(x: int, y: int): bln { x == y }

fn main(): int {
    let x: int = 2
    let eq_mut: bln = {
        x += 3
        x * 2
    } == {
        x += 1
        x * 2 - 2
    }

    let prod: int = multiply(add(2, 3), add(4, 5))
    let nested_ok: bln = in_range(prod, 40, 50)
        && !is_invalid(prod)
        && compare(prod, 9 * 5)

    let sc: bln = x > 0 && {
        x *= 2
        x % 4 == 0
    } || {
        x += 100
        true
    }

    let bonus: int = 0
    eq_mut && nested_ok && sc && {
        bonus += 10
        true
    }
    x + bonus
}
"
        ),
        // eq_mut: x 2->5 (10) == x 5->6 (10) => true
        // prod=45, nested_ok=true
        // sc: x=6>0, x->12, 12%4==0 => true (short-circuits ||, does not add 100)
        // bonus=10 => 12 + 10 = 22
        22
    );

    // De Morgan's laws and relational negation identities across all truth/sign combinations.
    assert_eq!(
        compile_source_and_run(
            "combo_de_morgan_and_relational_identities",
            "\
fn check_de_morgan(a: bln, b: bln): bln {
    !(a && b) == (!a || !b) && !(a || b) == (!a && !b)
}

fn check_rel_neg(x: int, y: int): bln {
    !(x < y) == (x >= y)
        && !(x <= y) == (x > y)
        && !(x == y) == (x != y)
}

fn main(): int {
    let ok_dm: bln = check_de_morgan(false, false)
        && check_de_morgan(false, true)
        && check_de_morgan(true, false)
        && check_de_morgan(true, true)

    let ok_rel: bln = check_rel_neg(-2147483648, 2147483647)
        && check_rel_neg(2147483647, -2147483648)
        && check_rel_neg(-5, -5)
        && check_rel_neg(0, 1)
        && check_rel_neg(7, -3)

    let res: int = 0
    ok_dm && { res += 20\n true }
    ok_rel && { res += 22\n true }
    res
}
"
        ),
        42
    );

    // High register pressure mixing live ints and live bools across calls with math + short-circuiting.
    assert_eq!(
        compile_source_and_run(
            "combo_register_pressure_mixed_int_bool_ops",
            "\
fn check_window(a: int, b: int, c: int, d: int, flag: bln): bln {
    (a + b) * 2 <= c + d && (!flag || d % 2 == 0)
}

fn main(): int {
    let n1: int = 2
    let n2: int = 3
    let n3: int = 4
    let n4: int = 6
    let n5: int = 5
    let n6: int = 7
    let n7: int = 10
    let n8: int = 14
    let b1: bln = n1 + n2 == n5
    let b2: bln = n3 * n4 == 24
    let b3: bln = n7 < n8 && n6 > n5
    let b4: bln = check_window(n1, n2, n3, n4, b1)
    let b5: bln = check_window(n5, n6, n7, n8, b2)
    let b6: bln = !check_window(n7, n8, n1, n2, b3)

    let acc: int = n1 + n2 + n3 + n4 + n5 + n6 + n7 + n8
    b1 && b2 && b3 && b4 && b5 && b6 && {
        acc += 10
        true
    }
    acc
}
"
        ),
        // n1..n8 sum = 2+3+4+6+5+7+10+14 = 51
        // b1: 5==5 T; b2: 24==24 T; b3: 10<14 && 7>5 T
        // b4: (2+3)*2=10 <= 4+6=10 && (!T || 6%2==0) => T
        // b5: (5+7)*2=24 <= 10+14=24 && (!T || 14%2==0) => T
        // b6: !((10+14)*2=48 <= 5) => T
        // 51 + 10 = 61
        61
    );
}

#[test]
fn symbol_isolation_divergence_str_aliasing_and_piped_driver() {
    // User functions named like internal QBE data/runtime symbols must not collide.
    assert_eq!(
        compile_source_and_run(
            "symbol_collision_str0_and_rt",
            "\
fn str0(): int { 10 }
fn __brief_str_0(): int { 20 }
fn __brief_rt_str_eq(): int { 12 }

fn main(): int {
    let a: str = \"hello\"
    let b: str = \"hello\"
    if a == b && a != \"world\" {
        str0() + __brief_str_0() + __brief_rt_str_eq()
    } else {
        0
    }
}
"
        ),
        42
    );

    // Diverging expressions, dead `break` after `ret`, and `str` mutation aliasing.
    assert_eq!(
        compile_source_and_run(
            "divergence_and_str_aliasing",
            "\
fn dead_break(): int {
    for {
        ret 17
        break
    }
}

fn sink(x: int): [] {}

fn call_div(): int {
    sink({ ret 19 })
}

fn if_cond_div(): int {
    if { ret 6 } {
        []
    }
}

fn take_two(a: str, b: str): bln {
    a == \"first\" && b == \"second\"
}

fn main(): int {
    let s: str = \"first\"
    let aliased_call: bln = take_two(s, {
        s = \"second\"
        s
    })
    let t: str = \"alpha\"
    let aliased_eq: bln = t == {
        t = \"beta\"
        \"alpha\"
    }
    if aliased_call && aliased_eq && t == \"beta\" {
        dead_break() + call_div() + if_cond_div()
    } else {
        0
    }
}
"
        ),
        42
    );

    // Large program (>128 KB QBE IL) exercises piped `qbe` -> `cc` streaming without pipe deadlock.
    let mut big = String::from("fn main(): int {\n    let acc: int = 0\n");
    for i in 0..300 {
        big.push_str(&format!(
            "    if \"str_literal_payload_{i:04}\" == \"str_literal_payload_{i:04}\" {{ acc += 1 }}\n"
        ));
    }
    big.push_str("    acc % 100\n}\n");
    assert_eq!(compile_source_and_run("large_piped_qbe_il", &big), 0);

    // CLI `--help` exits 0 on stdout, and `--` accepts input filenames starting with `-`.
    let help = std::process::Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--help")
        .output()
        .expect("run brief --help");
    assert!(help.status.success(), "help should exit 0");
    assert!(
        String::from_utf8_lossy(&help.stdout).contains("usage: brief"),
        "help should print usage to stdout"
    );
    assert!(help.stderr.is_empty(), "help should not write to stderr");
}
