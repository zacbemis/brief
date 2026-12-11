use brief::syntax::ast::{AssignOp, BinaryOp, ExprKind, ForKind, Stmt, UnaryOp};

use super::parse_source;

#[test]
fn parses_computed_index_expressions_and_assignments() {
    let program = parse_source(
        r#"
fn f() {
    a.(i) = 50
    a.(i) += 5
    a.(i
        + 1)
    m.("key")
    a.(0).(1)
    a.(0).x
}
"#,
    )
    .unwrap();
    let body = &program.functions[0].body;
    for (stmt, op) in body.stmts.iter().zip([AssignOp::Assign, AssignOp::Add]) {
        assert!(matches!(stmt, Stmt::Assign { op: actual, target, .. }
            if *actual == op && matches!(&target.kind, ExprKind::Index { index, .. }
                if matches!(&index.kind, ExprKind::Ident(name) if name == "i"))));
    }
    assert!(matches!(&body.stmts[2], Stmt::Expr(expr)
        if matches!(&expr.kind, ExprKind::Index { index, .. }
            if matches!(index.kind, ExprKind::Binary { op: BinaryOp::Add, .. }))));
    assert!(matches!(&body.stmts[3], Stmt::Expr(expr)
        if matches!(&expr.kind, ExprKind::Index { index, .. }
            if index.kind == ExprKind::StrLit("key".into()))));
    assert!(matches!(&body.stmts[4], Stmt::Expr(expr)
        if matches!(&expr.kind, ExprKind::Index { target, index }
            if index.kind == ExprKind::IntLit(1) && matches!(target.kind, ExprKind::Index { .. }))));
    assert!(matches!(&body.tail.as_ref().unwrap().kind,
        ExprKind::FieldAccess { target, .. } if matches!(target.kind, ExprKind::Index { .. })));
    for src in ["fn f() { a.() }", "fn f() { a.(1, 2) }", "fn f() { a.(1 }"] {
        assert!(parse_source(src).is_err(), "{src}");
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
    assert!(matches!(
        &body.stmts[2],
        Stmt::Assign { target, .. }
            if matches!(&target.kind, ExprKind::Ident(name) if name == "x")
    ));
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
        ExprKind::Call { callee, groups } => {
            assert_eq!(callee.display_name(), "add");
            assert_eq!(groups.len(), 1);
            let args = &groups[0].args;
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
            assert!(
                matches!(inner.kind, ExprKind::Call { ref callee, .. } if callee.display_name() == "f")
            );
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
    assert_eq!(
        standalone.functions[0]
            .value_params()
            .next()
            .unwrap()
            .ty
            .display_name(),
        "[]"
    );
    assert_eq!(
        standalone.functions[0]
            .return_type
            .as_ref()
            .unwrap()
            .ty
            .display_name(),
        "[]"
    );
    assert_eq!(standalone.functions[0].body.stmts.len(), 4);
    assert!(matches!(
        &standalone.functions[0].body.stmts[0],
        Stmt::Let { ty, value, .. } if ty.display_name() == "[]" && value.kind == ExprKind::UnitLit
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
    for 0..10 {
        break
    }
    for n..=10 {
        cont
    }
    0
}
",
    )
    .unwrap();

    let stmts = &program.functions[0].body.stmts;
    assert_eq!(stmts.len(), 6);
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
                binding: Some(binding),
                inclusive: false,
                ..
            },
            ..
        } if binding.var == "i" && binding.ty.display_name() == "int"
    ));
    assert!(matches!(
        &stmts[3],
        Stmt::For {
            kind: ForKind::Range {
                binding: Some(binding),
                inclusive: true,
                ..
            },
            body,
            ..
        } if binding.var == "j"
            && binding.ty.display_name() == "int"
            && matches!(&body.stmts[..], [Stmt::Ret { value: None, .. }])
    ));
    assert!(matches!(
        &stmts[4],
        Stmt::For {
            kind: ForKind::Range {
                binding: None,
                inclusive: false,
                ..
            },
            ..
        }
    ));
    assert!(matches!(
        &stmts[5],
        Stmt::For {
            kind: ForKind::Range {
                binding: None,
                inclusive: true,
                ..
            },
            ..
        }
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
