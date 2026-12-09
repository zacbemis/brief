use crate::harness::compile_source_and_run;

#[test]
fn base_literal() {
    assert_eq!(
        compile_source_and_run("base_literal", "fn main(): int {\n    1\n}\n"),
        1
    );
}

#[test]
fn base_add() {
    assert_eq!(
        compile_source_and_run("base_add", "fn main(): int {\n    1 + 1\n}\n"),
        2
    );
}

#[test]
fn base_sub() {
    assert_eq!(
        compile_source_and_run("base_sub", "fn main(): int {\n    1 - 1\n}\n"),
        0
    );
}

#[test]
fn base_mul() {
    assert_eq!(
        compile_source_and_run("base_mul", "fn main(): int {\n    1 * 1\n}\n"),
        1
    );
}

#[test]
fn base_div() {
    assert_eq!(
        compile_source_and_run("base_div", "fn main(): int {\n    1 / 1\n}\n"),
        1
    );
}

#[test]
fn base_combined_arithmetic() {
    assert_eq!(
        compile_source_and_run(
            "base_combined",
            "fn main(): int {\n    (10 + 2) * 3 - 4 / 2\n}\n"
        ),
        34
    );
}

#[test]
fn precedence_and_grouping() {
    assert_eq!(
        compile_source_and_run("prec", "fn main(): int { 1 + 2 * 3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("group", "fn main(): int { (1 + 2) * 3 }"),
        9
    );
}

#[test]
fn associativity() {
    assert_eq!(
        compile_source_and_run("sub_assoc", "fn main(): int { 20 - 7 - 3 }"),
        10
    );
    assert_eq!(
        compile_source_and_run("div_assoc", "fn main(): int { 24 / 6 / 2 }"),
        2
    );
}

#[test]
fn remainder_unary_and_block() {
    assert_eq!(
        compile_source_and_run("rem", "fn main(): int { 17 % 5 }"),
        2
    );
    assert_eq!(
        compile_source_and_run("unary", "fn main(): int { 10 + -3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("neg_group", "fn main(): int { -(3 - 8) }"),
        5
    );
    assert_eq!(
        compile_source_and_run("block_expr", "fn main(): int { { 2 + 3 } * 4 }"),
        20
    );
}
