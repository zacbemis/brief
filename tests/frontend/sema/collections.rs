use super::{check_err, compile};

#[test]
fn uses_the_owning_modules_constructor_and_methods() {
    compile(
        r#"
mod Custom: @Sequence(int) {
    type t [ ref data: int, count: ulng ]
    fn @sequence(ref data: int, count: ulng): t { t[data, count] }
    fn make(): t { t[null, 0] }
    fn count(value: t): ulng { value.count }
    fn at(ref value: t, index: ulng): ref int { value.data.adr + index }
}

fn count(n: int): int { n }
fn bump(ref n: int) { n += 1 }
fn first(ref a: Custom.t): ref int { a.at(0) }

fn main(): int {
    let a: Custom.t = [1, 2, 3]
    let empty: Custom.t = []
    let unit: [] = []
    let n: ulng = a.count() + Custom.make().count()
    let m: ulng = @size(Custom.count(a)) + @align(a.count()) + @size(Custom.make().count())
    a.at(0) += 4
    a.at(1).adr.bump()
    ref r: int = first(a)
    r = a.at(1)
    @convert(int, n + m) + r
}
"#,
    )
    .unwrap();
}

#[test]
fn rejects_invalid_lists_and_receivers() {
    let collection = r#"
mod Bag: @Sequence(int) {
    type t [ ref data: int ]
    fn from(ref data: int, length: ulng): t { t[data] }
    fn @sequence(ref data: int, length: ulng): t { from(data, length) }
    fn at(ref bag: t, index: ulng): ref int { bag.data.adr + index }
    fn len(ref bag: t): ulng { 1 }
}
fn make(): Bag.t { [] }
"#;
    for (body, expected) in [
        ("[1]\n0", "cannot infer type for list literal"),
        (
            "let x: int = [1]\nx",
            "type `int` cannot be constructed from a list literal",
        ),
        ("let xs: Bag.t = [true]\n0", "expected `int`, found `bln`"),
        (
            "let xs: Bag.t = []\nxs.missing()",
            "no method `missing` for type `Bag.t`",
        ),
        (
            "let xs: Bag.t = []\nxs.at()",
            "function `at` expects 2 argument(s), got 1",
        ),
        (
            "let xs: Bag.t = []\nxs.at(true)",
            "expected `ulng`, found `bln`",
        ),
        (
            "let xs: Bag.t = []\nxs.at(0).adr = null\n0",
            "cannot rebind temporary reference",
        ),
        (
            "let xs: Bag.t = []\nxs.len() = 2\n0",
            "invalid assignment target",
        ),
        (
            "@convert(int, make().len())",
            "cannot create reference to temporary value",
        ),
        (
            "@convert(int, Bag.from(null, 0).len())",
            "cannot create reference to temporary value",
        ),
        (
            "@convert(int, @size(int(1)))",
            "cannot call type `int` as a function",
        ),
        ("UnknownFn(1).len()", "undefined function `UnknownFn`"),
    ] {
        let error = check_err(&format!("{collection}\nfn main(): int {{ {body} }}"));
        assert!(
            error.contains(expected),
            "expected {expected:?}, got {error}"
        );
    }

    for signature in [
        "fn @sequence(data: int, length: ulng): t { t[data] }",
        "fn @sequence(ref data: int, length: int): t { t[data] }",
        "fn @sequence(ref data: int, length: ulng): int { data }",
        "fn @sequence(ref data: int): t { t[data] }",
    ] {
        let error = check_err(&format!(
            "mod Bag: @Sequence(int) {{ type t [ x: int ]\n {signature} }}\nfn main(): int {{ 0 }}"
        ));
        assert!(
            error.contains("module `Bag` contract `@Sequence` requires `fn @sequence("),
            "{error}"
        );
    }
}
