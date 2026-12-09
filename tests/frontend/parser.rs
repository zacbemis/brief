use brief::frontend::ast::{AssignOp, BinaryOp, ExprKind, Stmt, UnaryOp};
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

#[test]
fn validates_paired_delimiters() {
    assert!(parse_source("fn main(): int { ((((1)))) }").is_ok());
    assert!(parse_source("fn main(): int { { { { 1 } } } }").is_ok());
    assert!(parse_source("fn main(): int { ({ ({ 1 + 2 }) * 3 }) }").is_ok());

    for (name, src, expected) in [
        (
            "unclosed_paren",
            "fn main(): int { (1 + 2 }",
            "expected `)`",
        ),
        (
            "nested_unclosed_paren",
            "fn main(): int { ((1 + 2) }",
            "expected `)`",
        ),
        (
            "extra_rparen",
            "fn main(): int { (1 + 2)) }",
            "expected `}`, found `)`",
        ),
        (
            "stray_rparen",
            "fn main(): int { 1 + 2) }",
            "expected `}`, found `)`",
        ),
        (
            "unclosed_brace",
            "fn main(): int { 1 + 2",
            "expected `}`, found end of file",
        ),
        (
            "unclosed_brace_newline",
            "fn main(): int { 1 + 2\n",
            "expected `}`, found end of file",
        ),
        (
            "nested_unclosed_brace",
            "fn main(): int { { 1 + 2 }",
            "expected `}`, found end of file",
        ),
        (
            "extra_rbrace",
            "fn main(): int { 1 + 2 } }",
            "expected `fn`, found `}`",
        ),
        ("missing_lbrace", "fn main(): int 1 }", "expected `{`"),
        (
            "crossed_paren_brace",
            "fn main(): int { ({ 1 + 2 )} }",
            "expected `}`, found `)`",
        ),
        (
            "crossed_brace_paren",
            "fn main(): int { {( 1 + 2 }) }",
            "expected `)`, found `}`",
        ),
        (
            "empty_parens",
            "fn main(): int { () }",
            "expected expression, found `)`",
        ),
        (
            "empty_nested_block",
            "fn main(): int { {} }",
            "expected expression, found `}`",
        ),
        (
            "param_missing_lparen",
            "fn main): int { 1 }",
            "expected `(`, found `)`",
        ),
        (
            "param_missing_rparen",
            "fn main(: int { 1 }",
            "expected `)`, found `:`",
        ),
        (
            "param_nested_parens",
            "fn main(()): int { 1 }",
            "expected `)`, found `(`",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn parses_let_and_assign_statements() {
    let program = parse_source(
        "fn main(): int {\n    let x: int = 10\n    let y: int = x + 5\n    x = y * 2\n    x\n}\n",
    )
    .unwrap();
    let body = &program.functions[0].body;
    assert_eq!(body.stmts.len(), 3);
    assert!(matches!(&body.stmts[0], Stmt::Let { name, .. } if name == "x"));
    assert!(matches!(&body.stmts[1], Stmt::Let { name, .. } if name == "y"));
    assert!(matches!(&body.stmts[2], Stmt::Assign { name, .. } if name == "x"));
    assert_eq!(body.tail.kind, ExprKind::Ident("x".to_string()));

    // Newline before unary `-` starts a new expression rather than binary subtraction.
    let neg_tail = parse_source("fn main(): int {\n    let x: int = 10\n    -x\n}\n").unwrap();
    assert_eq!(neg_tail.functions[0].body.stmts.len(), 1);
    assert!(matches!(
        neg_tail.functions[0].body.tail.kind,
        ExprKind::Unary {
            op: UnaryOp::Neg,
            ..
        }
    ));
}

#[test]
fn rejects_malformed_variable_statements() {
    for (name, src, expected) in [
        (
            "missing_type",
            "fn main(): int {\n    let x = 10\n    x\n}",
            "expected `:`",
        ),
        (
            "missing_eq",
            "fn main(): int {\n    let x: int 10\n    x\n}",
            "expected `=`",
        ),
        (
            "missing_init",
            "fn main(): int {\n    let x: int =\n}\n",
            "expected expression, found `}`",
        ),
        (
            "missing_tail_after_let",
            "fn main(): int {\n    let x: int = 10\n}\n",
            "expected expression, found `}`",
        ),
        (
            "missing_tail_after_assign",
            "fn main(): int {\n    let x: int = 10\n    x = 20\n}\n",
            "expected expression, found `}`",
        ),
        (
            "keyword_var_name",
            "fn main(): int {\n    let fn: int = 1\n    1\n}",
            "expected variable name, found `fn`",
        ),
        (
            "let_as_var_name",
            "fn main(): int {\n    let let: int = 1\n    1\n}",
            "expected variable name, found `let`",
        ),
        (
            "same_line_two_lets",
            "fn main(): int { let x: int = 1 let y: int = 2\n x }",
            "expected newline or `}`",
        ),
        (
            "same_line_let_tail",
            "fn main(): int { let x: int = 1 x }",
            "expected newline or `}`",
        ),
        (
            "assign_to_literal",
            "fn main(): int {\n    1 = 2\n    1\n}",
            "expected `}`, found `=`",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}

#[test]
fn parses_all_assignment_operators_and_rhs_precedence() {
    let program = parse_source(
        "\
fn main(): int {
    let x: int = 1
    x = 2
    x += 3
    x -= 4
    x *= 5 + 6
    x /= 7
    x %= 8
    x
}
",
    )
    .unwrap();
    let stmts = &program.functions[0].body.stmts;
    assert_eq!(stmts.len(), 7);
    assert!(matches!(
        &stmts[1],
        Stmt::Assign {
            op: AssignOp::Assign,
            ..
        }
    ));
    assert!(matches!(
        &stmts[2],
        Stmt::Assign {
            op: AssignOp::Add,
            ..
        }
    ));
    assert!(matches!(
        &stmts[3],
        Stmt::Assign {
            op: AssignOp::Sub,
            ..
        }
    ));
    assert!(matches!(
        &stmts[4],
        Stmt::Assign {
            op: AssignOp::Mul,
            value,
            ..
        } if matches!(value.kind, ExprKind::Binary { op: BinaryOp::Add, .. })
    ));
    assert!(matches!(
        &stmts[5],
        Stmt::Assign {
            op: AssignOp::Div,
            ..
        }
    ));
    assert!(matches!(
        &stmts[6],
        Stmt::Assign {
            op: AssignOp::Rem,
            ..
        }
    ));
}

#[test]
fn rejects_invalid_assignment_spacing_and_forms() {
    for (name, src, expected) in [
        (
            "split_plus_eq",
            "fn main(): int {\n    let x: int = 1\n    x + = 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "split_minus_eq",
            "fn main(): int {\n    let x: int = 1\n    x - = 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "split_star_eq",
            "fn main(): int {\n    let x: int = 1\n    x * = 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "split_slash_eq",
            "fn main(): int {\n    let x: int = 1\n    x / = 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "split_percent_eq",
            "fn main(): int {\n    let x: int = 1\n    x % = 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "plus_eq_eq",
            "fn main(): int {\n    let x: int = 1\n    x +== 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "newline_before_eq",
            "fn main(): int {\n    let x: int = 1\n    x\n    = 2\n    x\n}",
            "expected expression, found `=`",
        ),
        (
            "newline_before_plus_eq",
            "fn main(): int {\n    let x: int = 1\n    x\n    += 2\n    x\n}",
            "expected expression, found `+=`",
        ),
        (
            "let_with_plus_eq",
            "fn main(): int {\n    let x: int += 2\n    x\n}",
            "expected `=`, found `+=`",
        ),
        (
            "literal_plus_eq",
            "fn main(): int {\n    1 += 2\n    1\n}",
            "expected `}`, found `+=`",
        ),
        (
            "paren_target_eq",
            "fn main(): int {\n    let x: int = 1\n    (x) = 2\n    x\n}",
            "expected `}`, found `=`",
        ),
        (
            "paren_target_plus_eq",
            "fn main(): int {\n    let x: int = 1\n    (x) += 2\n    x\n}",
            "expected `}`, found `+=`",
        ),
        (
            "chained_assign",
            "fn main(): int {\n    let x: int = 1\n    let y: int = 2\n    x = y = 3\n    x\n}",
            "expected newline or `}`, found `=`",
        ),
        (
            "chained_compound_assign",
            "fn main(): int {\n    let x: int = 1\n    let y: int = 2\n    x += y += 3\n    x\n}",
            "expected newline or `}`, found `+=`",
        ),
        (
            "same_line_two_assigns",
            "fn main(): int {\n    let x: int = 1\n    x = 2 x += 3\n    x\n}",
            "expected newline or `}`, found identifier `x`",
        ),
        (
            "missing_tail_after_compound",
            "fn main(): int {\n    let x: int = 1\n    x += 2\n}",
            "expected expression, found `}`",
        ),
        (
            "leading_compound_op",
            "fn main(): int { += 5 }",
            "expected expression, found `+=`",
        ),
        (
            "compound_in_expr",
            "fn main(): int { 1 + += 2 }",
            "expected expression, found `+=`",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
