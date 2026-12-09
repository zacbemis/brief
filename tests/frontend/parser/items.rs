use brief::syntax::ast::{AssignBase, AssignOp, BinaryOp, ExprKind, Stmt, UnaryOp};

use super::parse_source;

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
fn parses_function_params_calls_and_omitted_return() {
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
fn parses_struct_decls_constructors_field_access_and_field_assign() {
    let program = parse_source(
        "\
type Point [
    x: int
    y: int
]

type Inline[a: int, b: int,]
type Empty[]

fn new(x: int, y: int): Point {
    Point[
        x
        -y
    ]
}

fn sum(self: Point): int {
    let p: Point = Point[1, 2]
    p.x = 10
    p.y += 5
    -self.x + p.y
}
",
    )
    .unwrap();
    assert_eq!(program.types.len(), 3);
    assert_eq!(program.types[0].name, "Point");
    assert_eq!(program.types[0].fields.len(), 2);
    assert_eq!(program.types[1].name, "Inline");
    assert_eq!(program.types[1].fields.len(), 2);
    assert_eq!(program.types[2].name, "Empty");
    assert!(program.types[2].fields.is_empty());

    // Newline-separated constructor with leading `-` parses as 2 args (`x` and `-y`), not `x - y`.
    let new_tail = program.functions[0].body.tail.as_deref().unwrap();
    assert!(matches!(
        &new_tail.kind,
        ExprKind::StructLit { name, args, .. }
            if name == "Point"
                && args.len() == 2
                && matches!(args[1].kind, ExprKind::Unary { op: UnaryOp::Neg, .. })
    ));

    // Field assignments and unary-vs-field precedence (`-self.x` == `-(self.x)`).
    let sum_body = &program.functions[1].body;
    assert!(matches!(
        &sum_body.stmts[1],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(&target.base, AssignBase::Ident(name, _) if name == "p")
                && target.fields.len() == 1
                && target.fields[0].0 == "x"
    ));
    assert!(matches!(
        &sum_body.stmts[2],
        Stmt::Assign { target, op: AssignOp::Add, .. }
            if matches!(&target.base, AssignBase::Ident(name, _) if name == "p")
                && target.fields.len() == 1
                && target.fields[0].0 == "y"
    ));
    assert!(matches!(
        &sum_body.tail.as_deref().unwrap().kind,
        ExprKind::Binary {
            op: BinaryOp::Add,
            lhs,
            ..
        } if matches!(
            &lhs.kind,
            ExprKind::Unary { op: UnaryOp::Neg, operand }
                if matches!(&operand.kind, ExprKind::FieldAccess { field, .. } if field == "x")
        )
    ));

    // `x\n[]` stays separate expressions rather than parsing as `x[]`.
    let unit_after_ident =
        parse_source("fn f(): [] {\n    let x: int = 1\n    x\n    []\n}\n").unwrap();
    assert_eq!(unit_after_ident.functions[0].body.stmts.len(), 2);
    assert_eq!(
        unit_after_ident.functions[0]
            .body
            .tail
            .as_deref()
            .unwrap()
            .kind,
        ExprKind::UnitLit
    );
}

#[test]
fn rejects_malformed_struct_and_dot_syntax() {
    for (name, src, expected) in [
        (
            "trailing_dot_float",
            "fn main(): int { 1. }",
            "expected field name",
        ),
        (
            "leading_dot_float",
            "fn main(): int { .5 }",
            "expected expression, found `.`",
        ),
        (
            "dot_after_exponent",
            "fn main(): int { 1e2.3 }",
            "expected field name",
        ),
        (
            "missing_type_field_sep",
            "type Point[x: int y: int]",
            "expected `,`, newline, or `]`",
        ),
        (
            "braces_for_type",
            "type Point { x: int }",
            "expected `[`, found `{`",
        ),
        (
            "missing_ctor_arg_sep",
            "fn main(): int { Point[1 2].x }",
            "expected `,`, newline, or `]`",
        ),
        (
            "assign_to_temp_field",
            "fn main(): int { Point[1, 2].x = 3\n 0 }",
            "invalid assignment target",
        ),
        (
            "assign_to_grouped_field",
            "fn main(): int { (p).x = 3\n 0 }",
            "invalid assignment target",
        ),
        (
            "type_as_var_name",
            "fn main(): int { let type: int = 1\n 0 }",
            "expected variable name, found `type`",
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
fn parses_ref_bindings_params_fields_returns_null_and_call_assign() {
    let program = parse_source(
        "\
// Pointer syntax test
type Container [
    ref value: int
]

fn pick(ref a: int, ref b: int): ref int {
    if a > b {
        ret a
    }
    b
}

fn main(): int {
    let x: int = 1
    ref r: int = null
    r.adr = x.adr
    pick(x, r) += 1
    r
}
",
    )
    .unwrap();

    assert!(program.types[0].fields[0].is_ref);
    assert_eq!(program.types[0].fields[0].name, "value");

    let pick = &program.functions[0];
    assert!(pick.params[0].is_ref);
    assert!(pick.params[1].is_ref);
    let ret = pick.return_type.as_ref().unwrap();
    assert!(ret.is_ref);
    assert_eq!(ret.ty.name, "int");

    let main_stmts = &program.functions[1].body.stmts;
    assert!(matches!(
        &main_stmts[1],
        Stmt::Let { is_ref: true, name, value, .. }
            if name == "r" && value.kind == ExprKind::NullLit
    ));
    assert!(matches!(
        &main_stmts[2],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(&target.base, AssignBase::Ident(n, _) if n == "r")
                && target.fields.len() == 1
                && target.fields[0].0 == "adr"
    ));
    assert!(matches!(
        &main_stmts[3],
        Stmt::Assign { target, op: AssignOp::Add, .. }
            if matches!(&target.base, AssignBase::Call { callee, .. } if callee == "pick")
                && target.fields.is_empty()
    ));

    for (name, src, expected) in [
        (
            "ref_in_let_type",
            "fn main(): int { let x: ref int = 1\n 0 }",
            "expected type, found `ref`",
        ),
        (
            "ref_as_var_name",
            "fn main(): int { let ref: int = 1\n 0 }",
            "expected variable name, found `ref`",
        ),
        (
            "null_as_var_name",
            "fn main(): int { let null: int = 1\n 0 }",
            "expected variable name, found `null`",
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
fn parses_extern_functions_and_rejects_invalid_extern_syntax() {
    let program = parse_source(
        "\
extern fn malloc(size: ulng): ref byt
extern fn free(ref memory: byt)
extern fn noop(): []

fn main(): int {
    0
}
",
    )
    .unwrap();

    assert_eq!(program.extern_functions.len(), 3);
    assert_eq!(program.functions.len(), 1);

    let malloc = &program.extern_functions[0];
    assert_eq!(malloc.name, "malloc");
    assert_eq!(malloc.params.len(), 1);
    assert!(!malloc.params[0].is_ref);
    assert_eq!(malloc.params[0].name, "size");
    assert_eq!(malloc.params[0].ty.name, "ulng");
    let malloc_ret = malloc.return_type.as_ref().unwrap();
    assert!(malloc_ret.is_ref);
    assert_eq!(malloc_ret.ty.name, "byt");

    let free = &program.extern_functions[1];
    assert_eq!(free.name, "free");
    assert!(free.params[0].is_ref);
    assert_eq!(free.params[0].name, "memory");
    assert!(free.return_type.is_none());

    let noop = &program.extern_functions[2];
    assert_eq!(noop.return_type.as_ref().unwrap().ty.name, "[]");

    for (name, src, expected) in [
        (
            "extern_with_body",
            "extern fn foo(): int { 1 }\nfn main(): int { 0 }",
            "extern function cannot have a body",
        ),
        (
            "extern_missing_fn",
            "extern type Foo []\nfn main(): int { 0 }",
            "expected `fn`, found `type`",
        ),
        (
            "extern_unnamed_param",
            "extern fn foo(int): int\nfn main(): int { 0 }",
            "expected `:`, found `)`",
        ),
        (
            "extern_inside_block",
            "fn main(): int { extern fn f()\n 0 }",
            "expected expression, found `extern`",
        ),
        (
            "extern_as_var_name",
            "fn main(): int { let extern: int = 1\n 0 }",
            "expected variable name, found `extern`",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
