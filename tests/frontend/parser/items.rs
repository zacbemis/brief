use brief::syntax::ast::{
    AssignOp, BinaryOp, Expr, ExprKind, FieldKey, ParamGroup, Stmt, UnaryOp, Visibility,
};

use super::parse_source;

#[test]
fn parses_homogeneous_parameter_and_argument_groups_in_order() {
    let program = parse_source(
        "
fn choose(A: type, B: type)(ref first: A)(second: B): A { first }
fn main(): int {
    let value: int = 42
    choose(int, bln)(value)(false)
}
",
    )
    .unwrap();
    let [
        ParamGroup::Types(types),
        ParamGroup::Values(first),
        ParamGroup::Values(second),
    ] = program.functions[0].param_groups.as_slice()
    else {
        panic!("expected three distinct parameter groups");
    };
    assert_eq!(
        types
            .iter()
            .map(|param| param.name.as_str())
            .collect::<Vec<_>>(),
        ["A", "B"]
    );
    assert!(first[0].is_ref);
    assert_eq!(first[0].ty.display_name(), "A");
    assert_eq!(second[0].ty.display_name(), "B");

    let call = program.functions[1].body.tail.as_deref().unwrap();
    let ExprKind::Call { callee, groups } = &call.kind else {
        panic!("expected a grouped call");
    };
    assert_eq!(callee.display_name(), "choose");
    assert_eq!(
        groups
            .iter()
            .map(|group| group.args.len())
            .collect::<Vec<_>>(),
        [2, 1, 1]
    );
}

#[test]
fn rejects_mixed_parameter_groups_and_type_parameter_modifiers() {
    for source in [
        "fn wrong(T: type, value: T) {}",
        "fn wrong(value: T, T: type) {}",
        "fn wrong()(A: type)(b: A, B: type) {}",
    ] {
        let err = parse_source(source).unwrap_err();
        assert!(
            err.contains("cannot mix compile-time and runtime parameters"),
            "{err}"
        );
    }
    let err = parse_source("fn wrong(ref T: type) {}").unwrap_err();
    assert!(err.contains("type parameters cannot be `ref`"), "{err}");
    let err = parse_source("extern fn wrong(T: type)(value: T)").unwrap_err();
    assert!(
        err.contains("`extern fn` cannot have type parameters"),
        "{err}"
    );
    let err = parse_source("extern fn wrong(a: int)(b: int)").unwrap_err();
    assert!(
        err.contains("`extern fn` must have a single runtime parameter group"),
        "{err}"
    );
}

#[test]
fn parses_module_contract_lists() {
    let source = "mod Text: @Eq {\n pub fn @eq(a: t, b: t): bln { true }\n pub fn eq(a: t, b: t): bln { true }\n}\nmod Arr(T: Any): @Sequence(T) & @Index(ulng, T) { }";
    let program = parse_source(source).unwrap();
    let eq = &program.modules[0].contracts[0];
    assert_eq!(eq.name, "Eq");
    assert!(eq.type_args.is_empty());
    assert_eq!(&source[eq.span.start as usize..eq.span.end as usize], "@Eq");
    let contract_fn = &program.modules[0].functions[0];
    assert!(contract_fn.is_contract);
    assert_eq!(contract_fn.name, "eq");
    assert_eq!(
        &source[contract_fn.name_span.start as usize..contract_fn.name_span.end as usize],
        "@eq"
    );
    let plain_fn = &program.modules[0].functions[1];
    assert!(!plain_fn.is_contract);
    assert_eq!(plain_fn.name, "eq");

    let arr = &program.modules[1];
    assert_eq!(arr.params[0].name, "T");
    let [sequence, index] = arr.contracts.as_slice() else {
        panic!("expected two contracts");
    };
    assert_eq!(sequence.name, "Sequence");
    assert_eq!(index.name, "Index");
    for (contract, args) in [(sequence, &["T"][..]), (index, &["ulng", "T"][..])] {
        assert_eq!(contract.type_args.len(), args.len());
        for (arg, spelling) in contract.type_args.iter().zip(args) {
            assert_eq!(
                &source[arg.span.start as usize..arg.span.end as usize],
                *spelling
            );
        }
    }
}

#[test]
fn rejects_malformed_module_contract_lists() {
    for (src, expected) in [
        ("mod A: Eq {}", "expected `@`"),
        ("mod A: @ {}", "expected contract name"),
        ("mod A: @Eq & {}", "expected `@`"),
        ("mod A: @Eq && @Ord {}", "found `&&`"),
        ("mod A: @Eq @Ord {}", "found `@`"),
        ("mod A: @Eq() {}", "expected type"),
        ("mod A: @Index(int,) {}", "expected type"),
        (
            "mod A: @Eq { pub fn @() {} }",
            "expected contract function name",
        ),
        ("extern fn @eq()", "expected function name"),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(err.contains(expected), "{src}: {err}");
    }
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
    assert_eq!(program.functions[0].value_params().count(), 2);
    assert!(program.functions[0].return_type.is_none());
    assert!(program.functions[1].return_type.is_none());
    assert!(matches!(
        &program.functions[1].body.tail.as_deref().unwrap().kind,
        ExprKind::Call { callee, groups }
            if callee.display_name() == "add" && groups.len() == 1 && groups[0].args.len() == 2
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
        ExprKind::StructLit { path, args }
            if path.display_name() == "Point"
                && args.len() == 2
                && matches!(args[1].kind, ExprKind::Unary { op: UnaryOp::Neg, .. })
    ));

    // Field assignments and unary-vs-field precedence (`-self.x` == `-(self.x)`).
    let sum_body = &program.functions[1].body;
    assert!(matches!(
        &sum_body.stmts[1],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(
                &target.kind,
                ExprKind::FieldAccess { target: base, field, .. }
                    if matches!(&base.kind, ExprKind::Ident(name) if name == "p")
                        && *field == FieldKey::Named("x".to_string())
            )
    ));
    assert!(matches!(
        &sum_body.stmts[2],
        Stmt::Assign { target, op: AssignOp::Add, .. }
            if matches!(
                &target.kind,
                ExprKind::FieldAccess { target: base, field, .. }
                    if matches!(&base.kind, ExprKind::Ident(name) if name == "p")
                        && *field == FieldKey::Named("y".to_string())
            )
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
                if matches!(&operand.kind, ExprKind::FieldAccess { field: FieldKey::Named(name), .. } if name == "x")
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
            "expected field name or index",
        ),
        (
            "leading_dot_float",
            "fn main(): int { .5 }",
            "expected expression, found `.`",
        ),
        (
            "exponent_as_field_index",
            "fn main(): int { p.0e1 }",
            "expected field name or index, found float `0e1`",
        ),
        (
            "chained_exponent_as_field_index",
            "fn main(): int { p.0.1e2 }",
            "expected field name or index, found float `0.1e2`",
        ),
        (
            "overflowing_chained_field_index",
            "fn main(): int { p.99999999999999999999999.0 }",
            "field index `99999999999999999999999` out of range",
        ),
        (
            "missing_type_field_sep",
            "type Point[x: int y: int]",
            "expected `,`, newline, or `]`",
        ),
        (
            "missing_unnamed_field_sep",
            "type Pair[int int]",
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
    assert_eq!(
        program.types[0].fields[0]
            .name
            .as_ref()
            .map(|(n, _)| n.as_str()),
        Some("value")
    );

    let pick = &program.functions[0];
    assert_eq!(
        pick.value_params()
            .map(|param| param.is_ref)
            .collect::<Vec<_>>(),
        [true, true]
    );
    let ret = pick.return_type.as_ref().unwrap();
    assert!(ret.is_ref);
    assert_eq!(ret.ty.display_name(), "int");

    let main_stmts = &program.functions[1].body.stmts;
    assert!(matches!(
        &main_stmts[1],
        Stmt::Let { is_ref: true, name, value, .. }
            if name == "r" && value.kind == ExprKind::NullLit
    ));
    assert!(matches!(
        &main_stmts[2],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(
                &target.kind,
                ExprKind::FieldAccess { target: base, field, .. }
                    if matches!(&base.kind, ExprKind::Ident(n) if n == "r")
                        && *field == FieldKey::Named("adr".to_string())
            )
    ));
    assert!(matches!(
        &main_stmts[3],
        Stmt::Assign { target, op: AssignOp::Add, .. }
            if matches!(&target.kind, ExprKind::Call { callee, .. } if callee.display_name() == "pick")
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
    assert_eq!(malloc.params[0].ty.display_name(), "ulng");
    let malloc_ret = malloc.return_type.as_ref().unwrap();
    assert!(malloc_ret.is_ref);
    assert_eq!(malloc_ret.ty.display_name(), "byt");

    let free = &program.extern_functions[1];
    assert_eq!(free.name, "free");
    assert!(free.params[0].is_ref);
    assert_eq!(free.params[0].name, "memory");
    assert!(free.return_type.is_none());

    let noop = &program.extern_functions[2];
    assert_eq!(noop.return_type.as_ref().unwrap().ty.display_name(), "[]");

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

#[test]
fn parses_modules_nested_and_qualified_paths() {
    let program = parse_source(
        "\
mod Empty {}

mod Outer {
    pub mod Inner {
        pub type t [
            pub val: int
        ]

        pub extern fn abs(n: int): int

        pub fn make(v: int): t {
            t[abs(v)]
        }
    }

    pub fn pick(ref a: Inner.t, ref b: Inner.t): ref Inner.t {
        a
    }
}

fn main(): int {
    let a: Outer.Inner.t = Outer.Inner.make(-5)
    let b: Outer.Inner.t = Outer.Inner.t[10]
    Outer.pick(a, b) = Outer.Inner.t[20]
    Outer.pick(a, b).val += 1
    let x: int = Outer.Inner.make(1).val + Outer.Inner.t[2].val
    a.val
    (1 + 2)
    a.val
    []
    x
}
",
    )
    .unwrap();

    assert_eq!(program.modules.len(), 2);
    assert_eq!(program.modules[0].name, "Empty");
    assert!(program.modules[0].modules.is_empty());
    assert!(program.modules[0].types.is_empty());
    assert!(program.modules[0].functions.is_empty());

    let outer = &program.modules[1];
    assert_eq!(outer.name, "Outer");
    assert_eq!(outer.modules.len(), 1);
    assert_eq!(outer.functions.len(), 1);
    assert_eq!(
        outer.functions[0]
            .value_params()
            .next()
            .unwrap()
            .ty
            .display_name(),
        "Inner.t"
    );
    assert_eq!(
        outer.functions[0]
            .return_type
            .as_ref()
            .unwrap()
            .ty
            .display_name(),
        "Inner.t"
    );

    let inner = &outer.modules[0];
    assert_eq!(inner.name, "Inner");
    assert_eq!(inner.types.len(), 1);
    assert_eq!(inner.extern_functions.len(), 1);
    assert_eq!(inner.functions.len(), 1);

    let main_stmts = &program.functions[0].body.stmts;
    assert!(matches!(
        &main_stmts[0],
        Stmt::Let { ty, value, .. }
            if ty.display_name() == "Outer.Inner.t"
                && matches!(&value.kind, ExprKind::MethodCall { receiver, method, groups, .. }
                    if method == "make" && groups.len() == 1 && groups[0].args.len() == 1
                        && matches!(&receiver.kind, ExprKind::FieldAccess { target, field: FieldKey::Named(name), .. }
                            if name == "Inner" && matches!(&target.kind, ExprKind::Ident(name) if name == "Outer")))
    ));
    assert!(matches!(
        &main_stmts[1],
        Stmt::Let { ty, value, .. }
            if ty.display_name() == "Outer.Inner.t"
                && matches!(&value.kind, ExprKind::StructLit { path, args } if path.display_name() == "Outer.Inner.t" && args.len() == 1)
    ));
    assert!(matches!(
        &main_stmts[2],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(&target.kind, ExprKind::MethodCall { receiver, method, .. }
                if method == "pick" && matches!(&receiver.kind, ExprKind::Ident(name) if name == "Outer"))
    ));
    assert!(matches!(
        &main_stmts[3],
        Stmt::Assign { target, op: AssignOp::Add, .. }
            if matches!(
                &target.kind,
                ExprKind::FieldAccess { target: base, field, .. }
                    if matches!(&base.kind, ExprKind::MethodCall { receiver, method, .. }
                        if method == "pick" && matches!(&receiver.kind, ExprKind::Ident(name) if name == "Outer"))
                        && *field == FieldKey::Named("val".to_string())
            )
    ));
    // Newline-separated `a.val\n(1 + 2)` and `a.val\n[]` stay separate statements.
    assert!(matches!(
        &main_stmts[5],
        Stmt::Expr(Expr {
            kind: ExprKind::FieldAccess {
                field: FieldKey::Named(name),
                ..
            },
            ..
        }) if name == "val"
    ));
    assert!(matches!(
        &main_stmts[6],
        Stmt::Expr(Expr {
            kind: ExprKind::Grouping(_),
            ..
        })
    ));
    assert!(matches!(
        &main_stmts[8],
        Stmt::Expr(Expr {
            kind: ExprKind::UnitLit,
            ..
        })
    ));

    for (name, src, expected) in [
        (
            "mod_missing_name",
            "mod { }\nfn main(): int { 0 }",
            "expected module name, found `{`",
        ),
        (
            "mod_missing_lbrace",
            "mod Foo",
            "expected `{`, found end of file",
        ),
        (
            "mod_unclosed",
            "mod Foo { pub fn f() {}",
            "expected `fn`, `extern`, `type`, `mod`, `use`, or `}`, found end of file",
        ),
        (
            "mod_inside_block",
            "fn main(): int { mod Foo {}\n 0 }",
            "expected expression, found `mod`",
        ),
        (
            "mod_as_var_name",
            "fn main(): int { let mod: int = 1\n 0 }",
            "expected variable name, found `mod`",
        ),
        (
            "qualified_type_trailing_dot",
            "fn f(x: Point.): int { 0 }\nfn main(): int { 0 }",
            "expected type or module name, found `)`",
        ),
        (
            "qualified_expr_trailing_dot",
            "fn main(): int { Point. }",
            "expected field name or index, found `}`",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }

    let deep_mods = format!(
        "{}{}fn main(): int {{ 0 }}",
        "mod M { ".repeat(140),
        "} ".repeat(140)
    );
    let deep_err = parse_source(&deep_mods).unwrap_err();
    assert!(
        deep_err.contains("nesting exceeds maximum depth"),
        "got: {deep_err}"
    );
}

#[test]
fn parses_unnamed_record_fields_and_positional_access() {
    let program = parse_source(
        "\
type Pair [
    int
    int
]

type Inline[ref int, [], Point.t, ref Outer.Inner.t]

type Mixed [
    x: int
    int
    ref y: int
    ref int
]

fn main(): int {
    let p: Pair = Pair[10, 20]
    p.0 = 1
    p.0.1 += 2
    p.0.1.2 = 3
    p.0.adr = x.adr
    Pair.pick(a, b).0 = 4
    let sum: int = -p.0 + p.1 + n.0.1.2.3 + m.x.0.y.1 + Pair[1, 2].0
    sum
}
",
    )
    .unwrap();

    assert_eq!(program.types.len(), 3);
    assert_eq!(program.types[0].fields.len(), 2);
    assert!(
        program.types[0]
            .fields
            .iter()
            .all(|f| f.name.is_none() && !f.is_ref)
    );
    assert_eq!(program.types[0].fields[0].ty.display_name(), "int");

    let inline = &program.types[1].fields;
    assert_eq!(inline.len(), 4);
    assert!(inline[0].is_ref && inline[0].name.is_none() && inline[0].ty.display_name() == "int");
    assert!(!inline[1].is_ref && inline[1].name.is_none() && inline[1].ty.display_name() == "[]");
    assert!(
        !inline[2].is_ref && inline[2].name.is_none() && inline[2].ty.display_name() == "Point.t"
    );
    assert!(
        inline[3].is_ref
            && inline[3].name.is_none()
            && inline[3].ty.display_name() == "Outer.Inner.t"
    );

    let mixed = &program.types[2].fields;
    assert_eq!(mixed[0].name.as_ref().map(|(n, _)| n.as_str()), Some("x"));
    assert!(mixed[1].name.is_none());
    assert!(mixed[2].is_ref && mixed[2].name.as_ref().map(|(n, _)| n.as_str()) == Some("y"));
    assert!(mixed[3].is_ref && mixed[3].name.is_none());

    fn field_chain(mut expr: &Expr) -> Vec<FieldKey> {
        let mut fields = Vec::new();
        while let ExprKind::FieldAccess { target, field, .. } = &expr.kind {
            fields.push(field.clone());
            expr = target;
        }
        fields.reverse();
        fields
    }

    let stmts = &program.functions[0].body.stmts;
    assert!(matches!(
        &stmts[1],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if field_chain(target) == vec![FieldKey::Index(0)]
    ));
    assert!(matches!(
        &stmts[2],
        Stmt::Assign { target, op: AssignOp::Add, .. }
            if field_chain(target) == vec![FieldKey::Index(0), FieldKey::Index(1)]
    ));
    assert!(matches!(
        &stmts[3],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if field_chain(target) == vec![FieldKey::Index(0), FieldKey::Index(1), FieldKey::Index(2)]
    ));
    assert!(matches!(
        &stmts[4],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(
                &target.kind,
                ExprKind::FieldAccess { target: inner, field, .. }
                    if *field == FieldKey::Named("adr".to_string())
                        && matches!(
                            &inner.kind,
                            ExprKind::FieldAccess { field: inner_field, .. }
                                if *inner_field == FieldKey::Index(0)
                        )
            )
    ));
    assert!(matches!(
        &stmts[5],
        Stmt::Assign { target, op: AssignOp::Assign, .. }
            if matches!(
                &target.kind,
                ExprKind::FieldAccess { target: base, field, .. }
                    if matches!(&base.kind, ExprKind::MethodCall { receiver, method, .. }
                        if method == "pick" && matches!(&receiver.kind, ExprKind::Ident(name) if name == "Pair"))
                        && *field == FieldKey::Index(0)
            )
    ));
}

#[test]
fn parses_use_declarations_and_rejects_malformed_forms() {
    let program = parse_source(
        "\
use a.b
use a.b as c
use a.b.NestedModule as D

mod App {
    use std.memory as mem
    pub fn f(): int { 0 }
}

fn main(): int { 0 }
",
    )
    .unwrap();

    assert_eq!(program.uses.len(), 3);
    assert_eq!(program.uses[0].path.display_name(), "a.b");
    assert!(program.uses[0].alias.is_none());
    assert_eq!(program.uses[1].path.display_name(), "a.b");
    assert_eq!(
        program.uses[1].alias.as_ref().map(|(n, _)| n.as_str()),
        Some("c")
    );
    assert_eq!(program.uses[2].path.display_name(), "a.b.NestedModule");
    assert_eq!(
        program.uses[2].alias.as_ref().map(|(n, _)| n.as_str()),
        Some("D")
    );

    assert_eq!(program.modules[0].uses.len(), 1);
    assert_eq!(program.modules[0].uses[0].path.display_name(), "std.memory");
    assert_eq!(
        program.modules[0].uses[0]
            .alias
            .as_ref()
            .map(|(n, _)| n.as_str()),
        Some("mem")
    );

    for (name, src, expected) in [
        (
            "bare_use",
            "use\nfn main(): int { 0 }",
            "expected module path, found `fn`",
        ),
        (
            "trailing_dot",
            "use a.\nfn main(): int { 0 }",
            "expected module name, found `fn`",
        ),
        (
            "missing_alias_after_as",
            "use a.b as\nfn main(): int { 0 }",
            "expected alias name, found `fn`",
        ),
        (
            "grouped_use_rejected",
            "use a.b.{c, d}\nfn main(): int { 0 }",
            "expected module name, found `{`",
        ),
        (
            "glob_use_rejected",
            "use a.b.*\nfn main(): int { 0 }",
            "expected module name, found `*`",
        ),
        (
            "qualified_alias_rejected",
            "use a.b as c.d\nfn main(): int { 0 }",
            "expected `fn`, `extern`, `type`, `mod`, or `use`, found `.`",
        ),
        (
            "use_inside_function_body",
            "fn main(): int { use a.b\n 0 }",
            "expected expression, found `use`",
        ),
        (
            "use_as_var_name",
            "fn main(): int { let use: int = 1\n 0 }",
            "expected variable name, found `use`",
        ),
        (
            "as_as_var_name",
            "fn main(): int { let as: int = 1\n 0 }",
            "expected variable name, found `as`",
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
fn parses_parameterized_modules_aliases_and_instantiations() {
    let program = parse_source(
        "\
use std.Vec
use std.Vec(int) as IntVec

mod Vec(T: Any) {
    pub type t [
        pub ref data: T
        pub len: ulng
        pub capacity: ulng
    ]

    pub fn empty(): t {
        t[null, 0, 0]
    }
}

mod Pair(A: Any, B: @Hash & @Ord) {
    pub mod Inner(C: Any) {
        pub type t [
            pub a: A
            pub b: B
            pub c: C
        ]
    }
}

mod LocalIntVec = Vec(int)
mod V = std.Vec

fn main(): int {
    let v: Vec(int).t = Vec(int).t[null, 0, 0]
    let w: LocalIntVec.t = Vec(int).empty()
    let p: Pair(int, Vec(byt).t).Inner([]).t = Pair(int, Vec(byt).t).Inner([]).t[1, Vec(byt).empty(), []]
    let s: ulng = @size(Vec(int).t) + @align(Pair(int, byt).Inner(dbl).t)
    @convert(int, v.len + w.len + s) + p.a
}
",
    )
    .unwrap();

    let pair_params = &program.modules[1].params;
    assert!(pair_params[0].bounds.is_empty());
    let bounds: Vec<&str> = pair_params[1]
        .bounds
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(bounds, ["Hash", "Ord"]);

    assert_eq!(program.uses.len(), 2);
    assert_eq!(program.uses[0].path.display_name(), "std.Vec");
    assert_eq!(program.uses[1].path.display_name(), "std.Vec(int)");
    assert_eq!(
        program.uses[1].alias.as_ref().map(|(n, _)| n.as_str()),
        Some("IntVec")
    );

    assert_eq!(program.modules.len(), 2);
    assert_eq!(program.modules[0].name, "Vec");
    assert_eq!(program.modules[0].params.len(), 1);
    assert_eq!(program.modules[0].params[0].name, "T");

    assert_eq!(program.modules[1].name, "Pair");
    assert_eq!(program.modules[1].params.len(), 2);
    assert_eq!(program.modules[1].params[0].name, "A");
    assert_eq!(program.modules[1].params[1].name, "B");
    assert_eq!(program.modules[1].modules[0].name, "Inner");
    assert_eq!(program.modules[1].modules[0].params.len(), 1);
    assert_eq!(program.modules[1].modules[0].params[0].name, "C");

    assert_eq!(program.module_aliases.len(), 2);
    assert_eq!(program.module_aliases[0].name, "LocalIntVec");
    assert_eq!(program.module_aliases[0].path.display_name(), "Vec(int)");
    assert_eq!(program.module_aliases[1].name, "V");
    assert_eq!(program.module_aliases[1].path.display_name(), "std.Vec");
}

#[test]
fn rejects_malformed_parameterized_module_syntax() {
    for (name, src, expected) in [
        (
            "empty_type_params",
            "mod Vec() {}\nfn main(): int { 0 }",
            "expected type parameter name, found `)`",
        ),
        (
            "missing_colon_in_type_param",
            "mod Vec(T Any) {}\nfn main(): int { 0 }",
            "expected `:`, found identifier `Any`",
        ),
        (
            "lowercase_type_keyword_param",
            "mod Vec(T: type) {}\nfn main(): int { 0 }",
            "expected `Any` or a contract bound such as `@Hash`, found `type`",
        ),
        (
            "non_any_kind_param",
            "mod Vec(T: int) {}\nfn main(): int { 0 }",
            "expected `Any` or a contract bound such as `@Hash`, found identifier `int`",
        ),
        (
            "trailing_comma_in_type_params",
            "mod Vec(T: Any,) {}\nfn main(): int { 0 }",
            "expected type parameter name, found `)`",
        ),
        (
            "empty_type_args_in_type_name",
            "fn main(): int { let x: Vec().t = 0\n 0 }",
            "expected type, found `)`",
        ),
        (
            "empty_type_args_in_use",
            "use Vec() as V\nfn main(): int { 0 }",
            "expected type, found `)`",
        ),
        (
            "missing_alias_target",
            "mod IntVec =\nfn main(): int { 0 }",
            "expected module path, found `fn`",
        ),
        (
            "bare_mod_still_expects_brace",
            "mod Foo\nfn main(): int { 0 }",
            "expected `{`, found `fn`",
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
fn parses_const_type_fields_and_rejects_const_elsewhere() {
    let program = parse_source(
        "\
type Point [
    const x: int
    y: int
]

type Mixed [
    const int
    const ref Node
    const ref next: Node
    ref link: Node
]

type Node [
    const value: int
]

fn main(): int { 0 }
",
    )
    .unwrap();

    assert_eq!(program.types.len(), 3);
    assert!(program.types[0].fields[0].is_const);
    assert!(!program.types[0].fields[0].is_ref);
    assert!(!program.types[0].fields[1].is_const);

    let mixed = &program.types[1].fields;
    assert!(mixed[0].is_const && !mixed[0].is_ref && mixed[0].name.is_none());
    assert!(mixed[1].is_const && mixed[1].is_ref && mixed[1].name.is_none());
    assert!(mixed[2].is_const && mixed[2].is_ref && mixed[2].name.as_ref().unwrap().0 == "next");
    assert!(!mixed[3].is_const && mixed[3].is_ref && mixed[3].name.as_ref().unwrap().0 == "link");

    for (name, src, expected) in [
        (
            "local_const_rejected",
            "fn main(): int { const x: int = 1\n x }",
            "`const` is only allowed on type fields; use `let` for local variables",
        ),
        (
            "top_level_const_rejected",
            "const x: int = 1\nfn main(): int { 0 }",
            "`const` is only allowed on type fields",
        ),
        (
            "module_const_rejected",
            "mod M { const x: int = 1 }\nfn main(): int { 0 }",
            "`const` is only allowed on type fields",
        ),
        (
            "module_let_rejected",
            "mod M { let x: int = 1 }\nfn main(): int { 0 }",
            "expected `fn`, `extern`, `type`, `mod`, `use`, or `}`, found `let`",
        ),
        (
            "module_ref_rejected",
            "mod M { ref x: int = null }\nfn main(): int { 0 }",
            "expected `fn`, `extern`, `type`, `mod`, `use`, or `}`, found `ref`",
        ),
        (
            "top_level_let_rejected",
            "let x: int = 1\nfn main(): int { 0 }",
            "expected `fn`, `extern`, `type`, `mod`, or `use`, found `let`",
        ),
        (
            "param_const_rejected",
            "fn f(const x: int): int { x }\nfn main(): int { 0 }",
            "`const` is only allowed on type fields",
        ),
        (
            "extern_param_const_rejected",
            "extern fn f(const x: int): int\nfn main(): int { 0 }",
            "`const` is only allowed on type fields",
        ),
        (
            "return_const_rejected",
            "fn f(): const int { 0 }\nfn main(): int { 0 }",
            "`const` is only allowed on type fields",
        ),
        (
            "ref_const_order_rejected",
            "type Bad [ ref const x: int ]\nfn main(): int { 0 }",
            "write `const ref` instead of `ref const`",
        ),
        (
            "duplicate_const_modifier_rejected",
            "type Bad [ const const x: int ]\nfn main(): int { 0 }",
            "duplicate `const` modifier on field",
        ),
        (
            "const_in_field_type_rejected",
            "type Bad [ x: const int ]\nfn main(): int { 0 }",
            "expected field type, found `const`",
        ),
        (
            "const_as_var_name_rejected",
            "fn main(): int { let const: int = 1\n 0 }",
            "expected variable name, found `const`",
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
fn priv_is_reserved_not_a_modifier() {
    for source in [
        "fn priv() {}",
        "mod priv {}",
        "mod M { priv fn f() {} }",
        "mod M { type T[priv int] }",
        "type T[priv: int]",
        "fn f(priv: int) {}",
        "fn f() { let priv: int = 1 }",
        "fn f() { priv let x: int = 1 }",
    ] {
        let err = parse_source(source).unwrap_err();
        assert!(
            err.contains("found `priv`"),
            "source `{source}`: expected `found `priv``, got: {err}"
        );
    }
}

#[test]
fn parses_pub_items_and_fields_and_rejects_misplaced_pub() {
    let program = parse_source(
        "\
mod Bank {
    pub mod Audit {}
    mod Public {}
    pub mod Alias = Public
    pub type Ledger [count: int]
    type t [
        id: int
        pub balance: lng
        pub const ref owner: Ledger
        pub int
    ]
    pub extern fn abs(x: int): int
    pub fn fee(): lng { 1 }
    fn open(): int { 0 }
}
fn main(): int { 0 }
",
    )
    .unwrap();

    let bank = &program.modules[0];
    assert!(bank.modules[0].visibility.is_public());
    assert_eq!(bank.modules[1].visibility, Visibility::Private);
    assert!(bank.module_aliases[0].visibility.is_public());
    assert!(bank.types[0].visibility.is_public());
    assert_eq!(bank.types[1].visibility, Visibility::Private);
    assert!(bank.extern_functions[0].visibility.is_public());
    assert!(bank.functions[0].visibility.is_public());
    assert_eq!(bank.functions[1].visibility, Visibility::Private);

    let fields = &bank.types[1].fields;
    assert_eq!(fields[0].visibility, Visibility::Private);
    assert!(fields[1].visibility.is_public() && !fields[1].is_const);
    assert!(fields[2].visibility.is_public() && fields[2].is_const && fields[2].is_ref);
    assert!(fields[3].visibility.is_public() && fields[3].name.is_none());

    for (name, src, expected) in [
        (
            "pub_use",
            "mod M { pub use std.Str }\nfn main(): int { 0 }",
            "`use` bindings are already local to their file; remove `pub`",
        ),
        (
            "duplicate_pub",
            "mod M { pub pub fn f() {} }\nfn main(): int { 0 }",
            "duplicate `pub` modifier",
        ),
        (
            "pub_without_item",
            "mod M { pub let x: int = 1 }\nfn main(): int { 0 }",
            "expected `fn`, `extern`, `type`, or `mod` after `pub`, found `let`",
        ),
        (
            "duplicate_field_pub",
            "mod M { type t [pub pub x: int] }\nfn main(): int { 0 }",
            "duplicate `pub` modifier on field",
        ),
        (
            "const_before_pub",
            "mod M { type t [const pub x: int] }\nfn main(): int { 0 }",
            "write `pub const` instead of `const pub`",
        ),
        (
            "ref_before_pub",
            "mod M { type t [ref pub x: int] }\nfn main(): int { 0 }",
            "write `pub ref` instead of `ref pub`",
        ),
        (
            "local_pub",
            "fn main(): int { pub let x: int = 1\n x }",
            "`pub` is only allowed on module items and type fields",
        ),
        (
            "param_pub",
            "fn f(pub x: int): int { x }\nfn main(): int { 0 }",
            "`pub` is only allowed on module items and type fields",
        ),
    ] {
        let err = parse_source(src).unwrap_err();
        assert!(
            err.contains(expected),
            "case `{name}`: expected `{expected}`, got: {err}"
        );
    }
}
