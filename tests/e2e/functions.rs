use crate::harness::compile_source_and_run;

#[test]
fn base_brf_examples() {
    assert_eq!(
        compile_source_and_run(
            "base_var_arith",
            "\
fn main(): int {
    let x: int = 5
    x + 8
}
"
        ),
        13
    );

    assert_eq!(
        compile_source_and_run(
            "base_add_call",
            "\
fn add(x: int, y: int) {
    x + y
}

fn main() {
    let x: int = 10
    let y: int = 10
    add(x, y)
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "base_nested_multiply_add",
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
"
        ),
        45
    );
}

#[test]
fn arity_and_calling_convention() {
    assert_eq!(
        compile_source_and_run(
            "call_zero_args",
            "\
fn answer() {
    42
}

fn main() {
    answer()
}
"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "call_one_arg",
            "\
fn double(n: int) {
    n * 2
}

fn main() {
    double(21)
}
"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "call_two_args_order",
            "\
fn sub(a: int, b: int) {
    a - b
}

fn main() {
    sub(50, 8)
}
"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "call_four_args",
            "\
fn weighted(a: int, b: int, c: int, d: int): int {
    a * 1 + b * 2 + c * 3 + d * 4
}

fn main(): int {
    weighted(1, 2, 3, 4)
}
"
        ),
        30
    );

    assert_eq!(
        compile_source_and_run(
            "call_eight_args_sum",
            "\
fn sum8(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int) {
    a + b + c + d + e + f + g + h
}

fn main() {
    sum8(1, 2, 3, 4, 5, 6, 7, 8)
}
"
        ),
        36
    );

    assert_eq!(
        compile_source_and_run(
            "call_eight_args_order",
            "\
fn diff8(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int) {
    (h - a) + (g - b) + (f - c) + (e - d)
}

fn main() {
    diff8(1, 2, 3, 4, 10, 20, 30, 40)
}
"
        ),
        90
    );
}

#[test]
fn forward_calls_and_return_inference() {
    assert_eq!(
        compile_source_and_run(
            "call_forward_inferred",
            "\
fn main() {
    add(12, 30)
}

fn add(x: int, y: int) {
    x + y
}
"
        ),
        42
    );

    assert_eq!(
        compile_source_and_run(
            "call_forward_chain_inferred",
            "\
fn main() {
    a(5)
}

fn a(x: int) {
    b(x) + 3
}

fn b(x: int) {
    c(x) * 2
}

fn c(x: int) {
    x + 1
}
"
        ),
        15
    );

    assert_eq!(
        compile_source_and_run(
            "call_mixed_explicit_and_inferred",
            "\
fn explicit_mul(a: int, b: int): int {
    a * b
}

fn inferred_combo(x: int, y: int) {
    explicit_mul(x, y) + 7
}

fn main(): int {
    inferred_combo(4, 5)
}
"
        ),
        27
    );

    assert_eq!(
        compile_source_and_run(
            "call_explicit_recursive_helper_uninvoked",
            "\
fn loop_forever(n: int): int {
    loop_forever(n)
}

fn main() {
    7
}
"
        ),
        7
    );
}

#[test]
fn pass_by_value_and_param_mutation() {
    assert_eq!(
        compile_source_and_run(
            "param_mutation_does_not_affect_caller",
            "\
fn bump(x: int, y: int) {
    x += 10
    y *= 2
    x + y
}

fn main() {
    let a: int = 5
    let b: int = 7
    let r: int = bump(a, b)
    r + a + b
}
"
        ),
        41
    );

    assert_eq!(
        compile_source_and_run(
            "param_shadowed_in_inner_block",
            "\
fn calc(x: int) {
    let inner: int = {
        let x: int = x + 5
        x * 2
    }
    inner + x
}

fn main() {
    calc(7)
}
"
        ),
        31
    );

    assert_eq!(
        compile_source_and_run(
            "param_mutated_in_inner_block",
            "\
fn calc(x: int) {
    {
        x += 4
        x
    }
    x * 2
}

fn main() {
    calc(6)
}
"
        ),
        20
    );
}

#[test]
fn nested_calls_and_expressions() {
    assert_eq!(
        compile_source_and_run(
            "call_nested_and_arithmetic",
            "\
fn add(a: int, b: int) { a + b }
fn sub(a: int, b: int) { a - b }
fn mul(a: int, b: int) { a * b }

fn main() {
    add(mul(2, 3), sub(10, 4))
}
"
        ),
        12
    );

    assert_eq!(
        compile_source_and_run(
            "call_with_unary_and_precedence",
            "\
fn add(a: int, b: int) { a + b }

fn main() {
    -add(3, 4) + add(10, 2) * 3
}
"
        ),
        29
    );

    assert_eq!(
        compile_source_and_run(
            "call_in_let_assign_and_compound",
            "\
fn add(a: int, b: int) { a + b }

fn main() {
    let x: int = add(2, 3)
    x = add(x, 10)
    x += add(1, 4)
    x
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "call_discarded_statement",
            "\
fn add(a: int, b: int) { a + b }

fn main() {
    add(1, 2)
    add(10, 20)
}
"
        ),
        30
    );

    assert_eq!(
        compile_source_and_run(
            "call_with_block_arguments",
            "\
fn add(a: int, b: int) { a + b }

fn main() {
    add(
        {
            let t: int = 4
            t * 3
        },
        {
            let u: int = 5
            u + 1
        }
    )
}
"
        ),
        18
    );

    assert_eq!(
        compile_source_and_run(
            "call_left_to_right_arg_eval",
            "\
fn pack(a: int, b: int) {
    a * 10 + b
}

fn main() {
    let x: int = 2
    pack(x, {
        x += 5
        x
    })
}
"
        ),
        27
    );
}

#[test]
fn deep_and_complex_nested_calls() {
    // Binary tree of self-nested calls.
    assert_eq!(
        compile_source_and_run(
            "nested_call_binary_tree",
            "\
fn add(x: int, y: int) {
    x + y
}

fn main() {
    add(
        add(add(1, 2), add(3, 4)),
        add(add(5, 6), add(7, 8))
    )
}
"
        ),
        36
    );

    // 6-level linear chain of nested calls.
    assert_eq!(
        compile_source_and_run(
            "nested_call_deep_chain",
            "\
fn inc(x: int) { x + 1 }
fn double(x: int) { x * 2 }

fn main() {
    inc(double(inc(double(inc(double(1))))))
}
"
        ),
        15 // (((((1*2)+1)*2)+1)*2)+1 = 15
    );

    // Mixed arities (0, 1, 2, 3 args), forward calls, explicit + inferred return types.
    assert_eq!(
        compile_source_and_run(
            "nested_call_mixed_arities_and_forward",
            "\
fn main() {
    combine(zero_val(), negate(add(2, 3)), multiply(add(1, 2), add(3, 4)))
}

fn combine(a: int, b: int, c: int): int {
    a + b + c
}

fn zero_val() {
    10
}

fn negate(x: int) {
    -x
}

fn add(x: int, y: int) {
    x + y
}

fn multiply(x: int, y: int): int {
    x * y
}
"
        ),
        26 // 10 + (-5) + (3 * 7) = 26
    );

    // Inner callees mutating parameters do not affect sibling calls or caller variables.
    assert_eq!(
        compile_source_and_run(
            "nested_call_param_mutation_isolation",
            "\
fn bump(x: int) {
    x += 5
    x
}

fn multiply(x: int, y: int): int {
    x *= y
    x
}

fn main() {
    let x: int = 2
    let r: int = multiply(bump(x), bump(bump(x)))
    r + x
}
"
        ),
        86 // bump(2)=7, bump(bump(2))=12, 7*12=84, +2 = 86
    );

    // Compact zero-whitespace nested calls with arithmetic.
    assert_eq!(
        compile_source_and_run(
            "nested_call_compact",
            "fn add(x:int,y:int){x+y} fn multiply(x:int,y:int):int{x*y} fn main():int{multiply(add(2,3),add(4,5))}\n"
        ),
        45
    );

    // Left-to-right side-effect evaluation across multiple nesting levels.
    assert_eq!(
        compile_source_and_run(
            "nested_call_multilevel_ltr_side_effects",
            "\
fn add(x: int, y: int) { x + y }
fn pack(a: int, b: int) { a * 10 + b }

fn main() {
    let x: int = 1
    pack(
        add(
            {
                x += 1
                x
            },
            {
                x *= 2
                x
            }
        ),
        add(
            {
                x += 3
                x
            },
            x
        )
    )
}
"
        ),
        // arg0: add(2, 4) = 6 (x is now 4)
        // arg1: add(7, 7) = 14 (x is now 7)
        // pack(6, 14) = 60 + 14 = 74
        74
    );
}

#[test]
fn spacing_and_edge_cases() {
    assert_eq!(
        compile_source_and_run(
            "call_zero_whitespace",
            "fn add(x:int,y:int){x+y}\nfn main(){add(3,4)}\n"
        ),
        7
    );

    assert_eq!(
        compile_source_and_run(
            "call_extra_whitespace",
            "fn add ( x : int , y : int ) : int { x + y }\nfn main ( ) : int { add ( 10 , 20 ) }\n"
        ),
        30
    );

    assert_eq!(
        compile_source_and_run(
            "call_multiline_params_and_args",
            "\
fn add3(
    a: int,
    b: int,
    c: int
) {
    a + b + c
}

fn main() {
    add3(
        1
        + 2,
        3 * 4,
        5
    )
}
"
        ),
        20
    );

    assert_eq!(
        compile_source_and_run(
            "newline_paren_not_a_call",
            "\
fn main() {
    let x: int = 10
    let y: int = x
    (y + 5)
}
"
        ),
        15
    );

    assert_eq!(
        compile_source_and_run(
            "local_named_same_as_fn_after_call",
            "\
fn foo(x: int) {
    x + 1
}

fn main() {
    let foo: int = foo(41)
    foo
}
"
        ),
        42
    );
}
