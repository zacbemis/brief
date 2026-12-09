use brief::frontend::ast::{AssignOp, BinaryOp, ExprKind, ForKind, Stmt, UnaryOp};
use brief::frontend::lexer::lex;
use brief::frontend::parser::parse;

fn parse_source(source: &str) -> Result<brief::frontend::ast::Program, String> {
    let tokens = lex(source).map_err(|err| err.format_with_source("test.brf", source))?;
    parse(tokens).map_err(|err| err.format_with_source("test.brf", source))
}

#[test]
fn parses_precedence_and_left_associativity() {
    let program = parse_source("fn main(): int { 1 + 2 * 3 - 4 }").unwrap();
    let tail = program.functions[0].body.tail.as_deref().unwrap();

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
    let tail = program.functions[0].body.tail.as_deref().unwrap();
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
    let tail = program.functions[0].body.tail.as_deref().unwrap();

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
        unclosed_params.contains("expected parameter name, found `:`"),
        "got: {unclosed_params}"
    );

    let unclosed_params_after_arg = parse_source("fn add(x: int { x }").unwrap_err();
    assert!(
        unclosed_params_after_arg.contains("expected `)`, found `{`"),
        "got: {unclosed_params_after_arg}"
    );

    let missing_ret_type = parse_source("fn main(): { 1 }").unwrap_err();
    assert!(
        missing_ret_type.contains("expected return type, found `{`"),
        "got: {missing_ret_type}"
    );

    let ret_without_colon = parse_source("fn main() int { 1 }").unwrap_err();
    assert!(
        ret_without_colon.contains("expected `{`, found identifier `int`"),
        "got: {ret_without_colon}"
    );
}

#[test]
fn rejects_malformed_expressions() {
    let empty_body = parse_source("fn main(): int { }").unwrap();
    assert!(empty_body.functions[0].body.stmts.is_empty());
    assert!(empty_body.functions[0].body.tail.is_none());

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
            "param_missing_lparen",
            "fn main): int { 1 }",
            "expected `(`, found `)`",
        ),
        (
            "param_missing_rparen",
            "fn main(: int { 1 }",
            "expected parameter name, found `:`",
        ),
        (
            "param_with_arg_missing_rparen",
            "fn add(x: int { x }",
            "expected `)`, found `{`",
        ),
        (
            "param_nested_parens",
            "fn main(()): int { 1 }",
            "expected parameter name, found `(`",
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
    assert_eq!(
        body.tail.as_deref().unwrap().kind,
        ExprKind::Ident("x".to_string())
    );

    // Newline before unary `-` starts a new expression rather than binary subtraction.
    let neg_tail = parse_source("fn main(): int {\n    let x: int = 10\n    -x\n}\n").unwrap();
    assert_eq!(neg_tail.functions[0].body.stmts.len(), 1);
    assert!(matches!(
        neg_tail.functions[0].body.tail.as_deref().unwrap().kind,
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

#[test]
fn parses_function_params_calls_and_inferred_return() {
    let program = parse_source(
        "\
fn add(x: int, y: int) {
    x + y
}

fn main() {
    let x: int = 10
    let y: int = 10
    add(x, y)
}
",
    )
    .unwrap();
    assert_eq!(program.functions.len(), 2);
    assert_eq!(program.functions[0].name, "add");
    assert_eq!(program.functions[0].params.len(), 2);
    assert!(program.functions[0].return_type.is_none());
    assert!(program.functions[1].return_type.is_none());
    assert!(matches!(
        &program.functions[1].body.tail.as_deref().unwrap().kind,
        ExprKind::Call { callee, args, .. } if callee == "add" && args.len() == 2
    ));

    // A `(` on a new line after an identifier must NOT be parsed as a function call.
    let newline_paren =
        parse_source("fn main() {\n    let x: int = 10\n    let y: int = x\n    (y + 1)\n}\n")
            .unwrap();
    assert!(matches!(
        newline_paren.functions[0]
            .body
            .tail
            .as_deref()
            .unwrap()
            .kind,
        ExprKind::Grouping(_)
    ));
}

#[test]
fn rejects_malformed_params_and_calls() {
    for (name, src, expected) in [
        (
            "trailing_param_comma",
            "fn f(x: int,) { x }",
            "expected parameter name, found `)`",
        ),
        (
            "leading_param_comma",
            "fn f(, x: int) { x }",
            "expected parameter name, found `,`",
        ),
        (
            "param_missing_type",
            "fn f(x) { x }",
            "expected `:`, found `)`",
        ),
        (
            "param_missing_comma",
            "fn f(x: int y: int) { x }",
            "expected `)`, found identifier `y`",
        ),
        (
            "param_keyword_name",
            "fn f(fn: int) { 1 }",
            "expected parameter name, found `fn`",
        ),
        (
            "trailing_call_comma",
            "fn main() { f(1,) }",
            "expected expression, found `)`",
        ),
        (
            "leading_call_comma",
            "fn main() { f(, 1) }",
            "expected expression, found `,`",
        ),
        (
            "double_call_comma",
            "fn main() { f(1, , 2) }",
            "expected expression, found `,`",
        ),
        (
            "missing_call_comma",
            "fn main() { f(1 2) }",
            "expected `)`, found integer `2`",
        ),
        (
            "unclosed_call_paren",
            "fn main() { f(1, 2 }",
            "expected `)`, found `}`",
        ),
        (
            "call_literal",
            "fn main() { 1(2) }",
            "expected `}`, found `(`",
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
fn parses_newline_block_and_paren_depth_interactions() {
    // Block inside call arg resets paren_depth for `-x`, then restores it for `+ 15`.
    let program = parse_source(
        "\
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
",
    )
    .unwrap();

    match &program.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Call { callee, args, .. } => {
            assert_eq!(callee, "add");
            assert_eq!(args.len(), 2);
            match &args[0].kind {
                ExprKind::Binary {
                    op: BinaryOp::Add,
                    lhs,
                    rhs,
                } => {
                    assert!(matches!(rhs.kind, ExprKind::IntLit(15)));
                    match &lhs.kind {
                        ExprKind::Block(block) => {
                            assert_eq!(block.stmts.len(), 1);
                            assert!(matches!(
                                block.tail.as_deref().unwrap().kind,
                                ExprKind::Unary {
                                    op: UnaryOp::Neg,
                                    ..
                                }
                            ));
                        }
                        other => panic!("expected block lhs, got {other:?}"),
                    }
                }
                other => panic!("expected binary add, got {other:?}"),
            }
        }
        other => panic!("expected call expr, got {other:?}"),
    }

    // Inside parens, `f\n(1)` parses as a call; outside parens in a block, `x\n(1)` is two exprs.
    let call_in_parens = parse_source("fn main() { (f\n (1)) }").unwrap();
    match &call_in_parens.functions[0]
        .body
        .tail
        .as_deref()
        .unwrap()
        .kind
    {
        ExprKind::Grouping(inner) => {
            assert!(matches!(inner.kind, ExprKind::Call { ref callee, .. } if callee == "f"));
        }
        other => panic!("expected grouping around call, got {other:?}"),
    }

    let not_call_in_block = parse_source("fn main() {\n    x\n    (1)\n}").unwrap();
    assert_eq!(not_call_in_block.functions[0].body.stmts.len(), 1);
    assert!(matches!(
        not_call_in_block.functions[0]
            .body
            .tail
            .as_deref()
            .unwrap()
            .kind,
        ExprKind::Grouping(_)
    ));
}

#[test]
fn parses_bool_literals_and_rejects_bool_keywords_as_idents() {
    let program = parse_source(
        "\
fn is_valid(): bln {
    true
}

fn main(): int {
    let valid: bln = is_valid()
    let nope: bln = false
    0
}
",
    )
    .unwrap();

    assert_eq!(program.functions.len(), 2);
    assert_eq!(
        program.functions[0].return_type.as_ref().unwrap().name,
        "bln"
    );
    assert_eq!(
        program.functions[0].body.tail.as_deref().unwrap().kind,
        ExprKind::BoolLit(true)
    );
    assert_eq!(program.functions[1].body.stmts.len(), 2);
    match &program.functions[1].body.stmts[1] {
        Stmt::Let {
            name, ty, value, ..
        } => {
            assert_eq!(name, "nope");
            assert_eq!(ty.name, "bln");
            assert_eq!(value.kind, ExprKind::BoolLit(false));
        }
        other => panic!("expected let stmt, got {other:?}"),
    }

    for (name, src, expected) in [
        (
            "fn_named_true",
            "fn true() { 1 }",
            "expected function name, found `true`",
        ),
        (
            "param_named_false",
            "fn f(false: bln) { 1 }",
            "expected parameter name, found `false`",
        ),
        (
            "let_named_true",
            "fn main() { let true: bln = false\n 0 }",
            "expected variable name, found `true`",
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
fn parses_c_precedence_for_comparisons_and_logical_ops() {
    // `a || b && c` => `a || (b && c)`
    let or_and = parse_source("fn f(a: bln, b: bln, c: bln): bln { a || b && c }").unwrap();
    match &or_and.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Binary {
            op: BinaryOp::Or,
            lhs,
            rhs,
        } => {
            assert!(matches!(lhs.kind, ExprKind::Ident(ref s) if s == "a"));
            assert!(matches!(
                rhs.kind,
                ExprKind::Binary {
                    op: BinaryOp::And,
                    ..
                }
            ));
        }
        other => panic!("expected Or(a, And(b, c)), got {other:?}"),
    }

    // `x >= min && x <= max` => `(x >= min) && (x <= max)`
    let range =
        parse_source("fn in_range(x: int, min: int, max: int): bln { x >= min && x <= max }")
            .unwrap();
    match &range.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Binary {
            op: BinaryOp::And,
            lhs,
            rhs,
        } => {
            assert!(matches!(
                lhs.kind,
                ExprKind::Binary {
                    op: BinaryOp::Ge,
                    ..
                }
            ));
            assert!(matches!(
                rhs.kind,
                ExprKind::Binary {
                    op: BinaryOp::Le,
                    ..
                }
            ));
        }
        other => panic!("expected And(Ge, Le), got {other:?}"),
    }

    // `!a && b` => `(!a) && b`
    let not_and = parse_source("fn f(a: bln, b: bln): bln { !a && b }").unwrap();
    match &not_and.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Binary {
            op: BinaryOp::And,
            lhs,
            rhs,
        } => {
            assert!(matches!(
                lhs.kind,
                ExprKind::Unary {
                    op: UnaryOp::Not,
                    ..
                }
            ));
            assert!(matches!(rhs.kind, ExprKind::Ident(ref s) if s == "b"));
        }
        other => panic!("expected And(Not(a), b), got {other:?}"),
    }

    // `a + 1 == b * 2` => `(a + 1) == (b * 2)`
    let arith_eq = parse_source("fn f(a: int, b: int): bln { a + 1 == b * 2 }").unwrap();
    match &arith_eq.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
        } => {
            assert!(matches!(
                lhs.kind,
                ExprKind::Binary {
                    op: BinaryOp::Add,
                    ..
                }
            ));
            assert!(matches!(
                rhs.kind,
                ExprKind::Binary {
                    op: BinaryOp::Mul,
                    ..
                }
            ));
        }
        other => panic!("expected Eq(Add, Mul), got {other:?}"),
    }

    // `a < b == true` => `(a < b) == true` (relational tighter than equality)
    let rel_eq = parse_source("fn f(a: int, b: int): bln { a < b == true }").unwrap();
    match &rel_eq.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Binary {
            op: BinaryOp::Eq,
            lhs,
            rhs,
        } => {
            assert!(matches!(
                lhs.kind,
                ExprKind::Binary {
                    op: BinaryOp::Lt,
                    ..
                }
            ));
            assert_eq!(rhs.kind, ExprKind::BoolLit(true));
        }
        other => panic!("expected Eq(Lt, true), got {other:?}"),
    }

    // Newline `!b` starts a new tail expression after `let`, while newline `&&` continues.
    let multiline = parse_source(
        "\
fn f(x: int): bln {
    let b: bln = x >= 0
        && x <= 10
    !b
}
",
    )
    .unwrap();
    assert_eq!(multiline.functions[0].body.stmts.len(), 1);
    assert!(matches!(
        multiline.functions[0].body.tail.as_deref().unwrap().kind,
        ExprKind::Unary {
            op: UnaryOp::Not,
            ..
        }
    ));
}

#[test]
fn parses_full_operator_precedence_ladder_and_overrides() {
    // Full 7-level ladder in one expression:
    // `a + b * c >= d - e / f && !g || h % i != -j`
    // => `((((a + (b * c)) >= (d - (e / f))) && (!g)) || ((h % i) != (-j)))`
    let full = parse_source(
        "fn f(a: int, b: int, c: int, d: int, e: int, f: int, g: bln, h: int, i: int, j: int): bln { a + b * c >= d - e / f && !g || h % i != -j }",
    )
    .unwrap();

    match &full.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::Binary {
            op: BinaryOp::Or,
            lhs,
            rhs,
        } => {
            // Left of `||`: `((a + (b * c)) >= (d - (e / f))) && (!g)`
            match &lhs.kind {
                ExprKind::Binary {
                    op: BinaryOp::And,
                    lhs: ge_expr,
                    rhs: not_g,
                } => {
                    assert!(matches!(
                        not_g.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Not,
                            ..
                        }
                    ));
                    match &ge_expr.kind {
                        ExprKind::Binary {
                            op: BinaryOp::Ge,
                            lhs: add_expr,
                            rhs: sub_expr,
                        } => {
                            assert!(matches!(
                                add_expr.kind,
                                ExprKind::Binary {
                                    op: BinaryOp::Add,
                                    rhs: ref mul,
                                    ..
                                } if matches!(mul.kind, ExprKind::Binary { op: BinaryOp::Mul, .. })
                            ));
                            assert!(matches!(
                                sub_expr.kind,
                                ExprKind::Binary {
                                    op: BinaryOp::Sub,
                                    rhs: ref div,
                                    ..
                                } if matches!(div.kind, ExprKind::Binary { op: BinaryOp::Div, .. })
                            ));
                        }
                        other => panic!("expected Ge, got {other:?}"),
                    }
                }
                other => panic!("expected And, got {other:?}"),
            }

            // Right of `||`: `(h % i) != (-j)`
            match &rhs.kind {
                ExprKind::Binary {
                    op: BinaryOp::Ne,
                    lhs: rem_expr,
                    rhs: neg_j,
                } => {
                    assert!(matches!(
                        rem_expr.kind,
                        ExprKind::Binary {
                            op: BinaryOp::Rem,
                            ..
                        }
                    ));
                    assert!(matches!(
                        neg_j.kind,
                        ExprKind::Unary {
                            op: UnaryOp::Neg,
                            ..
                        }
                    ));
                }
                other => panic!("expected Ne, got {other:?}"),
            }
        }
        other => panic!("expected top-level Or, got {other:?}"),
    }

    // `false && true == false` => `false && (true == false)` (`==` tighter than `&&`)
    let and_eq = parse_source("fn f(): bln { false && true == false }").unwrap();
    assert!(matches!(
        and_eq.functions[0].body.tail.as_deref().unwrap().kind,
        ExprKind::Binary {
            op: BinaryOp::And,
            rhs: ref eq,
            ..
        } if matches!(eq.kind, ExprKind::Binary { op: BinaryOp::Eq, .. })
    ));

    // Parentheses override `||` vs `&&`: `(a || b) && c`
    let grouped = parse_source("fn f(a: bln, b: bln, c: bln): bln { (a || b) && c }").unwrap();
    assert!(matches!(
        grouped.functions[0].body.tail.as_deref().unwrap().kind,
        ExprKind::Binary {
            op: BinaryOp::And,
            lhs: ref grp,
            ..
        } if matches!(grp.kind, ExprKind::Grouping(_))
    ));

    // Left-associativity of `&&`, `||`, `==`/`!=`.
    let left_or = parse_source("fn f(a: bln, b: bln, c: bln): bln { a || b || c }").unwrap();
    assert!(matches!(
        left_or.functions[0].body.tail.as_deref().unwrap().kind,
        ExprKind::Binary {
            op: BinaryOp::Or,
            lhs: ref inner,
            ..
        } if matches!(inner.kind, ExprKind::Binary { op: BinaryOp::Or, .. })
    ));

    let left_eq_ne = parse_source("fn f(a: int, b: int, c: bln): bln { a == b != c }").unwrap();
    assert!(matches!(
        left_eq_ne.functions[0].body.tail.as_deref().unwrap().kind,
        ExprKind::Binary {
            op: BinaryOp::Ne,
            lhs: ref inner,
            ..
        } if matches!(inner.kind, ExprKind::Binary { op: BinaryOp::Eq, .. })
    ));
}

#[test]
fn parses_if_else_chains_and_rejects_malformed_if() {
    let base = parse_source(
        "\
fn main(): int {
    if 10 > 5 {
        20
    } else {
        30
    }
}
",
    )
    .unwrap();
    match &base.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            assert!(matches!(
                condition.kind,
                ExprKind::Binary {
                    op: BinaryOp::Gt,
                    ..
                }
            ));
            assert_eq!(
                then_branch.tail.as_deref().unwrap().kind,
                ExprKind::IntLit(20)
            );
            assert!(matches!(
                else_branch.as_deref().unwrap().kind,
                ExprKind::Block(ref b) if b.tail.as_deref().unwrap().kind == ExprKind::IntLit(30)
            ));
        }
        other => panic!("expected If expr, got {other:?}"),
    }

    let chain = parse_source(
        "\
fn f(x: int): int {
    if x < 0 {
        -1
    } else if x == 0 {
        0
    } else {
        1
    }
}
",
    )
    .unwrap();
    match &chain.functions[0].body.tail.as_deref().unwrap().kind {
        ExprKind::If { else_branch, .. } => {
            assert!(matches!(
                else_branch.as_deref().unwrap().kind,
                ExprKind::If { .. }
            ));
        }
        other => panic!("expected If chain, got {other:?}"),
    }

    // Standalone `if` and `if / else if` without trailing `else` parse cleanly.
    let standalone = parse_source(
        "\
fn f(u: [], x: int): [] {
    let v: [] = []
    if x > 0 {
        x += 1
    }
    if x > 10 {
        x += 2
    } else if x > 5 {
        x += 3
    }
    if x == 0 {}
    v
}
",
    )
    .unwrap();
    assert_eq!(standalone.functions[0].params[0].ty.name, "[]");
    assert_eq!(
        standalone.functions[0].return_type.as_ref().unwrap().name,
        "[]"
    );
    assert_eq!(standalone.functions[0].body.stmts.len(), 4);
    assert!(matches!(
        &standalone.functions[0].body.stmts[0],
        Stmt::Let { ty, value, .. } if ty.name == "[]" && value.kind == ExprKind::UnitLit
    ));
    assert!(matches!(
        &standalone.functions[0].body.stmts[1],
        Stmt::Expr(expr)
            if matches!(
                &expr.kind,
                ExprKind::If {
                    then_branch,
                    else_branch: None,
                    ..
                } if then_branch.tail.is_none() && then_branch.stmts.len() == 1
            )
    ));
    assert!(matches!(
        &standalone.functions[0].body.stmts[2],
        Stmt::Expr(expr)
            if matches!(
                &expr.kind,
                ExprKind::If {
                    else_branch: Some(inner),
                    ..
                } if matches!(inner.kind, ExprKind::If { else_branch: None, .. })
            )
    ));
    assert!(matches!(
        &standalone.functions[0].body.stmts[3],
        Stmt::Expr(expr)
            if matches!(
                &expr.kind,
                ExprKind::If {
                    then_branch,
                    else_branch: None,
                    ..
                } if then_branch.stmts.is_empty() && then_branch.tail.is_none()
            )
    ));

    for (name, src, expected) in [
        (
            "if_missing_cond",
            "fn main(): int { if { 1 } else { 2 } }",
            "expected `{`, found `else`",
        ),
        (
            "if_missing_then_brace",
            "fn main(): int { if true 1 else { 2 } }",
            "expected `{`, found integer `1`",
        ),
        (
            "if_missing_else_brace",
            "fn main(): int { if true { 1 } else 2 }",
            "expected `{`, found integer `2`",
        ),
        (
            "if_double_else",
            "fn main(): int { if true { 1 } else { 2 } else { 3 } }",
            "expected `}`, found `else`",
        ),
        (
            "stray_else",
            "fn main(): int { else { 1 } }",
            "expected expression, found `else`",
        ),
        (
            "fn_named_if",
            "fn if() { 1 }",
            "expected function name, found `if`",
        ),
        (
            "let_named_else",
            "fn main() { let else: int = 1\n 0 }",
            "expected variable name, found `else`",
        ),
        (
            "type_named_true",
            "fn main() { let x: true = 1\n 0 }",
            "expected type, found `true`",
        ),
        (
            "ret_type_named_false",
            "fn main(): false { 1 }",
            "expected return type, found `false`",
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
fn parses_for_loops_break_cont_ret_and_rejects_malformed() {
    let program = parse_source(
        "\
fn loops(n: int): int {
    for {
        break
    }
    for n > 0 {
        n -= 1
        cont
    }
    for i: int in 0..10 {
        if i == 5 {
            ret i
        }
    }
    for j: int in 0..=n {
        ret
    }
    0
}
",
    )
    .unwrap();

    let stmts = &program.functions[0].body.stmts;
    assert_eq!(stmts.len(), 4);
    assert!(matches!(
        &stmts[0],
        Stmt::For {
            kind: ForKind::Infinite,
            body,
            ..
        } if matches!(&body.stmts[..], [Stmt::Break { .. }])
    ));
    assert!(matches!(
        &stmts[1],
        Stmt::For {
            kind: ForKind::Cond(_),
            body,
            ..
        } if matches!(&body.stmts[1], Stmt::Cont { .. })
    ));
    assert!(matches!(
        &stmts[2],
        Stmt::For {
            kind: ForKind::Range {
                var,
                ty,
                inclusive: false,
                ..
            },
            ..
        } if var == "i" && ty.name == "int"
    ));
    assert!(matches!(
        &stmts[3],
        Stmt::For {
            kind: ForKind::Range {
                var,
                ty,
                inclusive: true,
                ..
            },
            body,
            ..
        } if var == "j" && ty.name == "int" && matches!(&body.stmts[..], [Stmt::Ret { value: None, .. }])
    ));

    for (name, src, expected) in [
        (
            "range_missing_type",
            "fn main(): int { for i in 0..10 { }\n 0 }",
            "expected `:`, found `in`",
        ),
        (
            "range_missing_in",
            "fn main(): int { for i: int 0..10 { }\n 0 }",
            "expected `in`, found integer `0`",
        ),
        (
            "range_missing_dots",
            "fn main(): int { for i: int in 0 10 { }\n 0 }",
            "expected `..` or `..=`, found integer `10`",
        ),
        (
            "range_missing_end",
            "fn main(): int { for i: int in 0.. { }\n 0 }",
            "expected `{`, found integer `0`",
        ),
        (
            "for_missing_brace",
            "fn main(): int { for true 1\n 0 }",
            "expected `{`, found integer `1`",
        ),
        (
            "break_with_value",
            "fn main(): int { for { break 1 }\n 0 }",
            "expected newline or `}`, found integer `1`",
        ),
        (
            "cont_with_value",
            "fn main(): int { for { cont 1 }\n 0 }",
            "expected newline or `}`, found integer `1`",
        ),
        (
            "fn_named_for",
            "fn for() { 1 }",
            "expected function name, found `for`",
        ),
        (
            "let_named_in",
            "fn main(): int { let in: int = 1\n 0 }",
            "expected variable name, found `in`",
        ),
        (
            "let_named_break",
            "fn main(): int { let break: int = 1\n 0 }",
            "expected variable name, found `break`",
        ),
        (
            "let_named_cont",
            "fn main(): int { let cont: int = 1\n 0 }",
            "expected variable name, found `cont`",
        ),
        (
            "fn_named_ret",
            "fn ret() { 1 }",
            "expected function name, found `ret`",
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
fn parses_primitive_types_literals_and_conversions() {
    let program = parse_source(
        "\
fn take_all(
    a: byt, b: bln, c: sht, d: usht,
    e: int, f: uint, g: lng, h: ulng,
    i: flt, j: dbl, k: chr, l: str
): str {
    let x: flt = -1.5e2
    let c1: chr = 'é'
    let s1: str = \"hello\"
    let n: lng = lng(e)
    for k2: byt in 0..=10 { }
    s1
}
",
    )
    .unwrap();
    let func = &program.functions[0];
    let param_types: Vec<&str> = func.params.iter().map(|p| p.ty.name.as_str()).collect();
    assert_eq!(
        param_types,
        vec![
            "byt", "bln", "sht", "usht", "int", "uint", "lng", "ulng", "flt", "dbl", "chr", "str"
        ]
    );
    assert_eq!(func.return_type.as_ref().unwrap().name, "str");
    assert_eq!(func.body.stmts.len(), 5);
    assert!(matches!(
        func.body.tail.as_deref().unwrap().kind,
        ExprKind::Ident(ref name) if name == "s1"
    ));
}

#[test]
fn rejects_excessive_nesting_and_allows_flat_chains() {
    let deep_parens = format!(
        "fn main(): int {{ {}1{} }}",
        "(".repeat(300),
        ")".repeat(300)
    );
    let err = parse_source(&deep_parens).unwrap_err();
    assert!(err.contains("maximum depth"), "unexpected err: {err}");

    let deep_blocks = format!(
        "fn main(): int {{ {}1{} }}",
        "{ ".repeat(300),
        " }".repeat(300)
    );
    let err = parse_source(&deep_blocks).unwrap_err();
    assert!(err.contains("maximum depth"), "unexpected err: {err}");

    let deep_unary = format!("fn main(): int {{ {}1 }}", "-".repeat(300));
    let err = parse_source(&deep_unary).unwrap_err();
    assert!(err.contains("maximum depth"), "unexpected err: {err}");

    let mut deep_else_if = String::from("fn main(): int { if true { 1 }");
    for _ in 0..300 {
        deep_else_if.push_str(" else if false { 2 }");
    }
    deep_else_if.push_str(" else { 3 } }");
    let err = parse_source(&deep_else_if).unwrap_err();
    assert!(err.contains("maximum depth"), "unexpected err: {err}");

    // Flat left-associative chains should not trip the nesting limit.
    let mut flat_sum = String::from("fn main(): int { 1");
    for _ in 0..200 {
        flat_sum.push_str(" + 1");
    }
    flat_sum.push_str(" }");
    parse_source(&flat_sum).expect("flat 200-term sum should parse");
}
