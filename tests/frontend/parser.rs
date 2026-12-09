use brief::frontend::ast::{BinaryOp, ExprKind, UnaryOp};
use brief::frontend::lexer::lex;
use brief::frontend::parser::parse;

fn parse_source(source: &str) -> Result<brief::frontend::ast::Program, String> {
    let tokens = lex(source).map_err(|err| err.format_with_source("test.brf", source))?;
    parse(tokens).map_err(|err| err.format_with_source("test.brf", source))
}

#[test]
fn parses_precedence_and_left_associativity() {
    let program = parse_source("fn main(): int { 1 + 2 * 3 - 4 }").unwrap();
    let tail = &program.functions[0].body.tail;

    // Expect: ((1 + (2 * 3)) - 4)
    let ExprKind::Binary {
        op: BinaryOp::Sub,
        lhs,
        rhs,
    } = &tail.kind
    else {
        panic!("expected top-level subtraction, got: {:?}", tail.kind);
    };
    assert_eq!(rhs.kind, ExprKind::IntLit(4));

    let ExprKind::Binary {
        op: BinaryOp::Add,
        lhs: add_lhs,
        rhs: add_rhs,
    } = &lhs.kind
    else {
        panic!("expected nested addition, got: {:?}", lhs.kind);
    };
    assert_eq!(add_lhs.kind, ExprKind::IntLit(1));
    assert!(matches!(
        add_rhs.kind,
        ExprKind::Binary {
            op: BinaryOp::Mul,
            ..
        }
    ));
}

#[test]
fn parses_unary_and_block_expressions() {
    let program = parse_source("fn main(): int { -{ 1 + 2 } }").unwrap();
    let tail = &program.functions[0].body.tail;
    let ExprKind::Unary {
        op: UnaryOp::Neg,
        operand,
    } = &tail.kind
    else {
        panic!("expected unary negation, got: {:?}", tail.kind);
    };
    assert!(matches!(operand.kind, ExprKind::Block(_)));
}

#[test]
fn parses_unary_tighter_than_multiplication() {
    let program = parse_source("fn main(): int { -2 * 3 }").unwrap();
    let tail = &program.functions[0].body.tail;

    // Expect: (-2) * 3
    let ExprKind::Binary {
        op: BinaryOp::Mul,
        lhs,
        rhs,
    } = &tail.kind
    else {
        panic!("expected top-level multiplication, got: {:?}", tail.kind);
    };
    assert_eq!(rhs.kind, ExprKind::IntLit(3));
    assert!(matches!(
        lhs.kind,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            ..
        }
    ));
}

#[test]
fn rejects_malformed_function_syntax() {
    let missing_fn = parse_source("main(): int { 1 }").unwrap_err();
    assert!(missing_fn.contains("expected `fn`"), "got: {missing_fn}");

    let keyword_name = parse_source("fn fn(): int { 1 }").unwrap_err();
    assert!(
        keyword_name.contains("expected function name, found `fn`"),
        "got: {keyword_name}"
    );

    let missing_parens = parse_source("fn main: int { 1 }").unwrap_err();
    assert!(
        missing_parens.contains("expected `(`"),
        "got: {missing_parens}"
    );

    let unclosed_params = parse_source("fn main(: int { 1 }").unwrap_err();
    assert!(
        unclosed_params.contains("expected `)`"),
        "got: {unclosed_params}"
    );

    let missing_colon = parse_source("fn main() { 1 }").unwrap_err();
    assert!(
        missing_colon.contains("expected `:`"),
        "got: {missing_colon}"
    );
}

#[test]
fn rejects_malformed_expressions() {
    let empty_body = parse_source("fn main(): int { }").unwrap_err();
    assert!(
        empty_body.contains("expected expression, found `}`"),
        "got: {empty_body}"
    );

    let missing_rhs = parse_source("fn main(): int { 1 + }").unwrap_err();
    assert!(
        missing_rhs.contains("expected expression, found `}`"),
        "got: {missing_rhs}"
    );

    let leading_mul = parse_source("fn main(): int { * 2 }").unwrap_err();
    assert!(
        leading_mul.contains("expected expression, found `*`"),
        "got: {leading_mul}"
    );

    let missing_op = parse_source("fn main(): int { 1 2 }").unwrap_err();
    assert!(
        missing_op.contains("expected `}`, found integer `2`"),
        "got: {missing_op}"
    );

    let unclosed_paren = parse_source("fn main(): int { (1 + 2 }").unwrap_err();
    assert!(
        unclosed_paren.contains("expected `)`, found `}`"),
        "got: {unclosed_paren}"
    );

    let unclosed_brace = parse_source("fn main(): int { 1 + 2").unwrap_err();
    assert!(
        unclosed_brace.contains("expected `}`, found end of file"),
        "got: {unclosed_brace}"
    );
}
