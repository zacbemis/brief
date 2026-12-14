use brief::ops::BitwiseOp;
use brief::syntax::ast::{AssignOp, BinaryOp, BuiltinArg, ExprKind, FieldKey, Stmt, UnaryOp};

use super::parse_source;

#[test]
fn parses_list_literals_and_dot_call_places() {
    let program = parse_source(
        "fn main() {
    let v: Vec(Arr(int)) = [
        [1, 2,],
        [3
         + 4, 5],
        [],
    ]
    v.at(0) = [6, 7]
    v.at(1).at(0) += 9
    v.at(0).adr = null
    []
}",
    )
    .unwrap();
    let body = &program.functions[0].body;
    let Stmt::Let { value, .. } = &body.stmts[0] else {
        panic!("expected declaration");
    };
    let ExprKind::ListLit(elements) = &value.kind else {
        panic!("expected list literal");
    };
    assert_eq!(elements.len(), 3);
    assert!(matches!(&elements[0].kind, ExprKind::ListLit(elems) if elems.len() == 2));
    assert!(matches!(&elements[1].kind, ExprKind::ListLit(elems)
        if elems.len() == 2 && matches!(elems[0].kind, ExprKind::Binary { op: BinaryOp::Add, .. })));
    assert_eq!(elements[2].kind, ExprKind::UnitLit);
    assert!(matches!(&body.stmts[1], Stmt::Assign { target, value, .. }
        if matches!(&target.kind, ExprKind::MethodCall { receiver, method, groups, .. }
            if method == "at" && receiver.kind == ExprKind::Ident("v".into())
                && groups.len() == 1 && groups[0].args[0].kind == ExprKind::IntLit(0))
            && matches!(&value.kind, ExprKind::ListLit(elems) if elems.len() == 2)));
    assert!(
        matches!(&body.stmts[2], Stmt::Assign { target, op: AssignOp::Add, .. }
        if matches!(&target.kind, ExprKind::MethodCall { receiver, .. }
            if matches!(receiver.kind, ExprKind::MethodCall { .. })))
    );
    assert!(matches!(&body.stmts[3], Stmt::Assign { target, .. }
        if matches!(&target.kind, ExprKind::FieldAccess { field, target, .. }
            if field == &FieldKey::Named("adr".into()) && matches!(target.kind, ExprKind::MethodCall { .. }))));
    assert_eq!(body.tail.as_ref().unwrap().kind, ExprKind::UnitLit);
    assert!(
        parse_source("fn main() { [1 2] }")
            .unwrap_err()
            .contains("expected `]`")
    );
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
fn parses_c_bitwise_precedence_and_assignment_operators() {
    use BinaryOp::*;

    let program = parse_source(
        "fn main(): int {
        x &= 1
        x |= 1
        x ^= 1
        x <<= 1
        x >>= 1
        a || b && c | d ^ e & f == g <= h << i + j * ~k
    }",
    )
    .unwrap();
    let body = &program.functions[0].body;
    let assignments = [
        BitwiseOp::And,
        BitwiseOp::Or,
        BitwiseOp::Xor,
        BitwiseOp::Shl,
        BitwiseOp::Shr,
    ];
    assert_eq!(body.stmts.len(), assignments.len());
    for (stmt, expected) in body.stmts.iter().zip(assignments) {
        assert!(matches!(stmt, Stmt::Assign { op: AssignOp::Bitwise(op), .. } if *op == expected));
    }
    let mut expr = body.tail.as_deref().unwrap();
    for op in [
        Or,
        And,
        Bitwise(BitwiseOp::Or),
        Bitwise(BitwiseOp::Xor),
        Bitwise(BitwiseOp::And),
        Eq,
        Le,
        Bitwise(BitwiseOp::Shl),
        Add,
        Mul,
    ] {
        let ExprKind::Binary {
            op: actual, rhs, ..
        } = &expr.kind
        else {
            panic!("expected {op:?}, got {:?}", expr.kind);
        };
        assert_eq!(*actual, op);
        expr = rhs;
    }
    assert!(matches!(
        expr.kind,
        ExprKind::Unary {
            op: UnaryOp::BitNot,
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
            "expected `fn`, `extern`, `type`, `mod`, or `use`, found `}`",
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
        program.functions[0]
            .return_type
            .as_ref()
            .unwrap()
            .ty
            .display_name(),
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
            assert_eq!(ty.display_name(), "bln");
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
fn parses_primitive_types_and_string_literals() {
    let program = parse_source(
        "\
fn take_all(
    a: byt, b: bln, c: sht, d: usht,
    e: int, f: uint, g: lng, h: ulng,
    i: flt, j: dbl, k: chr, l: std.Str
): std.Str {
    let x: flt = -1.5e2
    let c1: chr = 'é'
    let s1: std.Str = \"hello\"
    let n: lng = lng(e)
    for k2: byt in 0..=10 { }
    s1
}
",
    )
    .unwrap();
    let func = &program.functions[0];
    let param_types: Vec<String> = func.value_params().map(|p| p.ty.display_name()).collect();
    assert_eq!(
        param_types,
        vec![
            "byt", "bln", "sht", "usht", "int", "uint", "lng", "ulng", "flt", "dbl", "chr",
            "std.Str"
        ]
    );
    assert_eq!(
        func.return_type.as_ref().unwrap().ty.display_name(),
        "std.Str"
    );
    assert_eq!(func.body.stmts.len(), 5);
    assert!(matches!(&func.body.stmts[2], Stmt::Let { value, .. }
        if matches!(&value.kind, ExprKind::StrLit(text) if text == "hello")));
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

#[test]
fn parses_compiler_builtins_and_rejects_malformed_syntax() {
    let program = parse_source(
        "\
fn main(): int {
    let a: ulng = @size(int)
    let b: ulng = @size(ref Point.t)
    let c: ulng = @align(p.0)
    let d: int = @convert(int, a)
    ref p: Point.t = @cast(Point.t, mem.adr) + 1
    @trap()
    d
}
",
    )
    .unwrap();

    let stmts = &program.functions[0].body.stmts;
    assert!(matches!(
        &stmts[0],
        Stmt::Let { value, .. }
            if matches!(
                &value.kind,
                ExprKind::Builtin { name, args, .. }
                    if name == "size" && args.len() == 1
                        && matches!(&args[0], BuiltinArg::Expr(e) if matches!(&e.kind, ExprKind::Ident(n) if n == "int"))
            )
    ));
    assert!(matches!(
        &stmts[1],
        Stmt::Let { value, .. }
            if matches!(
                &value.kind,
                ExprKind::Builtin { name, args, .. }
                    if name == "size" && args.len() == 1
                        && matches!(&args[0], BuiltinArg::RefType { ty, .. } if ty.display_name() == "Point.t")
            )
    ));
    assert!(matches!(
        &stmts[2],
        Stmt::Let { value, .. }
            if matches!(
                &value.kind,
                ExprKind::Builtin { name, args, .. } if name == "align" && args.len() == 1
            )
    ));
    assert!(matches!(
        &stmts[3],
        Stmt::Let { value, .. }
            if matches!(
                &value.kind,
                ExprKind::Builtin { name, args, .. } if name == "convert" && args.len() == 2
            )
    ));
    assert!(matches!(
        &stmts[4],
        Stmt::Let { is_ref: true, value, .. }
            if matches!(
                &value.kind,
                ExprKind::Binary { op: BinaryOp::Add, lhs, .. }
                    if matches!(&lhs.kind, ExprKind::Builtin { name, args, .. } if name == "cast" && args.len() == 2)
            )
    ));
    assert!(matches!(
        &stmts[5],
        Stmt::Expr(expr)
            if matches!(&expr.kind, ExprKind::Builtin { name, args, .. } if name == "trap" && args.is_empty())
    ));

    for (name, src, expected) in [
        (
            "bare_at",
            "fn main(): int { @ }",
            "expected builtin name, found `}`",
        ),
        (
            "at_integer",
            "fn main(): int { @123() }",
            "expected builtin name, found integer `123`",
        ),
        (
            "at_keyword",
            "fn main(): int { @if() }",
            "expected builtin name, found `if`",
        ),
        (
            "at_missing_lparen",
            "fn main(): int { @size }",
            "expected `(`, found `}`",
        ),
        (
            "at_ref_missing_type",
            "fn main(): int { @size(ref ) }",
            "expected type, found `)`",
        ),
        (
            "at_unclosed",
            "fn main(): int { @size(int }",
            "expected `)`, found `}`",
        ),
        (
            "scientific_float_after_dot",
            "fn main(): int { p.0.1e2 }",
            "expected field name or index, found float `0.1e2`",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }

    // Deeply nested builtin and call argument lists must respect MAX_NESTING_DEPTH.
    let deep_builtin = format!(
        "fn main(): int {{ {}1{} }}",
        "@size(".repeat(200),
        ")".repeat(200)
    );
    let err = parse_source(&deep_builtin).unwrap_err();
    assert!(err.contains("maximum depth"), "unexpected err: {err}");

    let deep_call = format!(
        "fn main(): int {{ {}1{} }}",
        "f(".repeat(200),
        ")".repeat(200)
    );
    let err = parse_source(&deep_call).unwrap_err();
    assert!(err.contains("maximum depth"), "unexpected err: {err}");

    // Tuple field access immediately before `..` / `..=` must not lex `0..` as a float.
    parse_source(
        "\
type Bounds [ int, int ]
fn main(): int {
    let b: Bounds = Bounds[0, 3]
    for i: int in b.0..b.1 { }
    for b.0..=b.1 { }
    0
}
",
    )
    .expect("tuple index before range operator should parse");
}
