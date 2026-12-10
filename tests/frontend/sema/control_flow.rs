use brief::check_source as compile;
use brief::types::TypeId;

use super::check_err;

#[test]
fn checks_if_else_types_scoping_and_errors() {
    let typed = compile(
        "\
fn pick(flag: bln): int {
    if flag { 1 } else { 2 }
}

fn negate_if(flag: bln): bln {
    if flag { false } else { true }
}

fn mutate_unit(x: int): [] {
    if x > 0 {
        x += 1
    } else if x < 0 {
        x -= 1
    }
}

fn empty_unit() {}

fn explicit_unit_lit(u: []): [] {
    u
}

fn main(): int {
    let x: int = pick(negate_if(false))
    let u: [] = []
    if x > 0 {
        x += 10
    }
    if x > 5 {
        x += 1
    } else {
        []
    }
    mutate_unit(x)
    empty_unit()
    explicit_unit_lit(u)
    x
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::INT);
    assert_eq!(typed.functions[1].return_type, TypeId::BLN);
    assert_eq!(typed.functions[2].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[3].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[4].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[5].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "non_bool_condition",
            "fn main(): int { if 1 { 2 } else { 3 } }",
            "expected `bln`, found `int`",
        ),
        (
            "unit_condition",
            "fn main(): int { if {} { 2 } else { 3 } }",
            "expected `bln`, found `[]`",
        ),
        (
            "unit_lit_condition",
            "fn main(): int { if [] { 2 } else { 3 } }",
            "expected `bln`, found `[]`",
        ),
        (
            "if_without_else_used_as_int",
            "fn main(): int { let x: int = if true { 1 }\n x }",
            "expected `int`, found `[]`",
        ),
        (
            "else_if_without_final_else_used_as_int",
            "fn main(): int { let x: int = if true { 1 } else if false { 2 }\n x }",
            "expected `int`, found `[]`",
        ),
        (
            "branch_mismatch_int_bool",
            "fn main(): int { if true { 1 } else { false } }",
            "expected `int`, found `bln`",
        ),
        (
            "branch_mismatch_unit_int",
            "fn main(): int { let x: int = 1\n let y: int = if true { x += 1 } else { 2 }\n y }",
            "expected `[]`, found `int`",
        ),
        (
            "branch_mismatch_int_unit",
            "fn main(): int { let x: int = 1\n let y: int = if true { 2 } else { x += 1 }\n y }",
            "expected `int`, found `[]`",
        ),
        (
            "branch_mismatch_bool_int",
            "fn f(): bln { if true { false } else { 1 } }\nfn main(): int { 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "else_if_branch_mismatch",
            "fn main(): int { if true { 1 } else if false { 2 } else { true } }",
            "expected `int`, found `bln`",
        ),
        (
            "unit_eq_unit_rejected",
            "fn main(): int { [] == []\n 0 }",
            "cannot compare values of type `[]`",
        ),
        (
            "unit_ne_unit_rejected",
            "fn f(): [] {}\nfn main(): int { f() != f()\n 0 }",
            "cannot compare values of type `[]`",
        ),
        (
            "then_local_leaks_to_else",
            "fn main(): int { if true { let a: int = 1\n a } else { a } }",
            "undefined variable `a`",
        ),
        (
            "then_local_leaks_after_if",
            "fn main(): int { if true { let a: int = 1\n a } else { 2 }\n a }",
            "undefined variable `a`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }

    // Discarded contexts (unit functions, statements, `if` without final `else`) drop tail values.
    compile(
        r#"
fn side_effect(n: int): int { n + 1 }
fn discard_tail(x: int) { side_effect(x) }
fn discard_if(a: bln, b: bln) {
    if a { side_effect(1) }
    if a { side_effect(1) } else if b { side_effect(2) }
    if a { side_effect(1) } else { discard_tail(2) }
}
fn main(): int {
    discard_tail(1)
    discard_if(true, false)
    if true { side_effect(3) }
    if false { side_effect(3) } else if true { side_effect(4) }
    if true { side_effect(5) } else { discard_tail(6) }
    0
}
"#,
    )
    .unwrap();
}

#[test]
fn checks_loops_break_cont_ret_and_errors() {
    let typed = compile(
        "\
fn early(x: int): int {
    if x > 0 {
        ret 1
    } else {
        ret 2
    }
}

fn inf_ret(): int {
    for {
        ret 42
    }
}

fn early_with_tail(x: int): int {
    if x > 0 {
        ret 10
    }
    20
}

fn unit_early(flag: bln): [] {
    if flag {
        ret
    }
}

fn main(): int {
    let sum: int = 0
    for i: int in 0..10 {
        if i == 2 {
            cont
        }
        if i == 8 {
            break
        }
        sum += i
    }
    for j: int in 0..=3 {
        sum += j
    }
    unit_early(true)
    sum + early(1) + inf_ret() + early_with_tail(0)
}
",
    )
    .unwrap();
    assert_eq!(typed.functions[0].return_type, TypeId::INT);
    assert_eq!(typed.functions[1].return_type, TypeId::INT);
    assert_eq!(typed.functions[2].return_type, TypeId::INT);
    assert_eq!(typed.functions[3].return_type, TypeId::UNIT);
    assert_eq!(typed.functions[4].return_type, TypeId::INT);

    for (name, src, expected) in [
        (
            "break_outside_loop",
            "fn main(): int { break\n 0 }",
            "`break` outside of a loop",
        ),
        (
            "cont_outside_loop",
            "fn main(): int { cont\n 0 }",
            "`cont` outside of a loop",
        ),
        (
            "for_non_bool_cond",
            "fn main(): int { for 1 { break }\n 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "for_range_bool_var",
            "fn main(): int { for b: bln in 0..10 { }\n 0 }",
            "range loop variable must be an integer type, found `bln`",
        ),
        (
            "for_range_bool_start",
            "fn main(): int { for i: int in true..10 { }\n 0 }",
            "expected `int`, found `bln`",
        ),
        (
            "for_range_bool_end",
            "fn main(): int { for i: int in 0..false { }\n 0 }",
            "expected `int`, found `bln`",
        ),
        (
            "for_var_leaks_after_loop",
            "fn main(): int { for i: int in 0..10 { }\n i }",
            "undefined variable `i`",
        ),
        (
            "for_var_duplicate_in_body",
            "fn main(): int { for i: int in 0..10 { let i: int = 1 }\n 0 }",
            "duplicate variable `i` in the same scope",
        ),
        (
            "for_anon_range_float_bounds",
            "fn main(): int { for 1.0..5.0 { }\n 0 }",
            "range bounds must be an integer type, found `dbl`",
        ),
        (
            "for_anon_range_bool_bounds",
            "fn main(): int { for true..false { }\n 0 }",
            "range bounds must be an integer type, found `bln`",
        ),
        (
            "for_anon_range_mismatched_int_bounds",
            "fn main(): int { let a: int = 0\n let b: lng = 10\n for a..b { }\n 0 }",
            "expected `int`, found `lng`",
        ),
        (
            "for_anon_range_untyped_neg_with_unsigned_end",
            "fn main(): int { let n: ulng = 5\n for -1..n { }\n 0 }",
            "cannot apply unary `-` to unsigned type `ulng`",
        ),
        (
            "ret_wrong_type",
            "fn main(): int { ret true }",
            "expected `int`, found `bln`",
        ),
        (
            "bare_ret_in_int_fn",
            "fn main(): int { ret }",
            "expected `int`, found `[]`",
        ),
        (
            "val_ret_in_unit_fn",
            "fn f(): [] { ret 1 }\nfn main(): int { 0 }",
            "expected `[]`, found `int`",
        ),
        (
            "val_ret_in_omitted_unit_fn",
            "fn f(x: int) { if x > 0 { ret true } }\nfn main(): int { 0 }",
            "expected `[]`, found `bln`",
        ),
        (
            "non_exhaustive_ret",
            "fn f(x: int): int { if x > 0 { ret 1 } }\nfn main(): int { f(1) }",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "inf_loop_with_break_falls_off_end",
            "fn f(): int { for { break } }\nfn main(): int { f() }",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "break_in_for_cond_outside_loop",
            "fn main(): int { for ({ break }) {}\n 0 }",
            "`break` outside of a loop",
        ),
        (
            "cont_in_for_cond_outside_loop",
            "fn main(): int { for ({ cont }) {}\n 0 }",
            "`cont` outside of a loop",
        ),
        (
            "break_in_range_bound_outside_loop",
            "fn main(): int { for i: int in 0..({ break }) {}\n 0 }",
            "`break` outside of a loop",
        ),
        (
            "break_in_callee_does_not_escape_to_caller_loop",
            "fn helper(): [] { break }\nfn main(): int { for i: int in 0..5 { helper() }\n 0 }",
            "`break` outside of a loop",
        ),
        (
            "non_exhaustive_range_loop_ret",
            "fn f(): int { for i: int in 0..10 { ret i } }\nfn main(): int { f() }",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "non_exhaustive_cond_loop_ret",
            "fn f(): int { for true { ret 1 } }\nfn main(): int { f() }",
            "function `f` expects return type `int`, got `[]`",
        ),
        (
            "dead_code_after_ret_still_typechecked",
            "fn main(): int { ret 1\n nope }",
            "undefined variable `nope`",
        ),
        (
            "dead_code_after_break_still_typechecked",
            "fn main(): int { for { break\n 1 + true }\n 0 }",
            "expected `int`, found `bln`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn never_propagation_and_dead_break() {
    // Ill-typed operations combined with diverging `never` operands must still be rejected.
    for (name, src, expected) in [
        (
            "never_plus_chr",
            "fn main(): int { let x: chr = { ret 0 } + 'a'\n 0 }",
            "expected numeric type, found `chr`",
        ),
        (
            "chr_plus_never",
            "fn main(): int { let x: chr = 'a' + { ret 0 }\n 0 }",
            "expected numeric type, found `chr`",
        ),
        (
            "bool_rem_never",
            "fn main(): int { let x: bln = true % { ret 0 }\n 0 }",
            "operator `%` requires integer type, found `bln`",
        ),
        (
            "never_rem_bool",
            "fn main(): int { let x: bln = { ret 0 } % true\n 0 }",
            "operator `%` requires integer type, found `bln`",
        ),
        (
            "never_lt_bool",
            "fn main(): int { let b: bln = { ret 0 } < true\n 0 }",
            "cannot order values of type `bln`",
        ),
        (
            "unit_plus_never",
            "fn main(): int { let u: [] = [] + { ret 0 }\n 0 }",
            "expected numeric type, found `[]`",
        ),
        (
            "short_circuit_and_does_not_diverge",
            "fn f(): int { false && { ret 1 } }\nfn main(): int { f() }",
            "expects return type `int`, got `bln`",
        ),
    ] {
        let err = check_err(src);
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }

    // Valid diverging expressions and unreachable `break` in infinite loops must be accepted.
    for (name, src) in [
        (
            "dead_break_after_ret_in_infinite_for",
            "fn f(): int { for { ret 1\n break } }\nfn main(): int { f() }",
        ),
        (
            "dead_break_in_diverging_if_cond",
            "fn f(): int { for { if { ret 1 } { break } } }\nfn main(): int { f() }",
        ),
        (
            "call_with_diverging_arg",
            "fn g(x: int): [] {}\nfn f(): int { g({ ret 1 }) }\nfn main(): int { f() }",
        ),
        (
            "not_of_diverging",
            "fn f(): int { !{ ret 1 } }\nfn main(): int { f() }",
        ),
        (
            "binary_with_diverging",
            "fn f(): int { { ret 1 } + 2 }\nfn main(): int { f() }",
        ),
        (
            "eq_with_diverging",
            "fn f(): int { { ret 1 } == 1 }\nfn main(): int { f() }",
        ),
        (
            "logical_lhs_diverging",
            "fn f(): int { { ret 1 } && true }\nfn main(): int { f() }",
        ),
        (
            "if_without_else_diverging_cond",
            "fn f(): int { if { ret 1 } { [] } }\nfn main(): int { f() }",
        ),
    ] {
        compile(src).unwrap_or_else(|e| panic!("case `{name}` failed: {}", e.message));
    }
}
