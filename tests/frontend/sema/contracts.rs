use brief::check_sources;
use brief::diag::SourceMap;

use super::{check_err, compile};

const STR: &str = include_str!("../../../std/str.brf");

#[test]
fn validates_contract_names_arity_and_required_type() {
    for (decl, expected) in [
        ("mod M: @Foo {}", "unknown contract `@Foo`"),
        (
            "mod M: @Eq(int) {}",
            "contract `@Eq` expects 0 type argument(s), got 1",
        ),
        (
            "mod M: @Index(int) {}",
            "contract `@Index` expects 2 type argument(s), got 1",
        ),
        (
            "mod M: @Sequence {}",
            "contract `@Sequence` expects 1 type argument(s), got 0",
        ),
        (
            "mod M: @Eq & @Eq {}",
            "duplicate contract `@Eq` on module `M`",
        ),
        (
            "mod M: @Eq { pub type t [pub x: int] }",
            "module `M` declaring contract `@Eq` must define `type M`",
        ),
        (
            "mod M: @Eq {}",
            "module `M` declaring contract `@Eq` must define `type M`",
        ),
        ("mod M(T: Any): @Foo {}", "unknown contract `@Foo`"),
        (
            "mod M(T: Any): @Index(T) {}",
            "contract `@Index` expects 2 type argument(s), got 1",
        ),
        (
            "mod M(T: Any): @Eq & @Eq {}",
            "duplicate contract `@Eq` on module `M`",
        ),
        (
            "mod M(T: Any): @Ord {}",
            "module `M` declaring contract `@Ord` must define `type M`",
        ),
        (
            "mod M: @Sequence([]) { pub type M[pub x: int] }",
            "cannot use zero-sized element type `[]`",
        ),
        (
            "fn @eq() {}",
            "contract function `@eq` must be defined inside a module",
        ),
        (
            "mod M: @Eq { pub type M[pub x: int]\n pub fn @bogus() {} }",
            "unknown contract function `@bogus`",
        ),
        (
            "mod M(T: Any): @Eq { pub type M[pub x: T]\n pub fn @bogus() {} }",
            "unknown contract function `@bogus`",
        ),
        (
            "mod M: @Eq { pub type M[pub x: int]\n pub fn @eq(a: M, b: M): bln { true }\n pub fn @eq(a: M, b: M): bln { false } }",
            "duplicate contract function `@eq` in module `M`",
        ),
        (
            "mod M(T: Any): @Eq { pub type M[pub x: T]\n pub fn @eq(a: M, b: M): bln { true }\n pub fn @eq(a: M, b: M): bln { false } }",
            "duplicate contract function `@eq` in module `M`",
        ),
        (
            "mod M { pub type M[pub x: int]\n pub fn @eq(a: M, b: M): bln { true } }",
            "contract function `@eq` requires module `M` to declare `@Eq`",
        ),
        (
            "mod M(T: Any) { pub type M[pub x: T]\n pub fn @ord(a: M, b: M): int { 0 } }",
            "contract function `@ord` requires module `M` to declare `@Ord`",
        ),
    ] {
        let err = check_err(&format!("{decl}\nfn main(): int {{ 0 }}"));
        assert!(err.contains(expected), "{decl}: {err}");
    }
}

#[test]
fn validates_required_signatures_even_without_operator_use() {
    for (contract, function, wrong) in [
        (
            "Sequence(int)",
            "@sequence",
            "fn @sequence(ref data: byt, len: ulng): M { M[0] }",
        ),
        (
            "StrLiteral",
            "@str_literal",
            "fn @str_literal(ref data: byt, len: int): M { M[len] }",
        ),
        (
            "Index(int, int)",
            "@index",
            "fn @index(self: M, key: ulng): int { self.val }",
        ),
        (
            "Index(int, int)",
            "@index",
            "fn @index(self: int, key: int): int { self }",
        ),
        (
            "Index(int, int)",
            "@index",
            "fn @index(ref self: M, key: int): chr { 'a' }",
        ),
        ("Eq", "@eq", "fn @eq(ref self: M, other: M): bln { true }"),
        ("Ord", "@ord", "fn @ord(self: M, other: M): ulng { 0 }"),
        ("Hash", "@hash", "fn @hash(self: M): int { 0 }"),
        (
            "Hash",
            "@hash",
            "fn @hash(self: M, seed: ulng): ulng { seed }",
        ),
    ] {
        let name = contract.split('(').next().unwrap();
        // `@Hash` also requires `@Eq`; supply it so only the hash signature is under test.
        let (contract, eq_impl) = if name == "Hash" {
            ("Eq & @Hash", "pub fn @eq(self: M, other: M): bln { true }")
        } else {
            (contract, "")
        };
        for impl_ in [String::new(), format!("pub {wrong}")] {
            let err = check_err(&format!(
                "mod M: @{contract} {{ type M[val: int]\n {eq_impl}\n {impl_} }}\nfn main(): int {{ 0 }}"
            ));
            let expected = format!("module `M` contract `@{name}` requires `pub fn {function}(");
            assert!(err.contains(&expected), "{err}");
        }
    }

    let template = "mod M(T: Any): @Index(ulng, T) { pub type M[pub x: int] }";
    compile(&format!("{template}\nfn main(): int {{ 0 }}")).unwrap();
    for main in [
        "fn main(): int { let m: M(int) = M(int)[0]\n 0 }",
        "fn invalid(m: M(int)) {}\nfn main(): int { 0 }",
        "type Container[x: M(int)]\nfn main(): int { 0 }",
    ] {
        let err = check_err(&format!("{template}\n{main}"));
        assert!(
            err.contains("module `M(int)` contract `@Index` requires `pub fn @index("),
            "{err}"
        );
    }
}

#[test]
fn resolves_merged_contracts_in_the_declaration_files_scope() {
    let mut files = SourceMap::new();
    files.add_file(
        "a.brf",
        "use Keys.K\nmod M: @Index(K, int) {}\nmod Keys { pub mod K { pub type K[pub n: int] } }",
    );
    files.add_file(
        "b.brf",
        "mod M {\n pub type M[pub x: int]\n pub fn @index(self: M, key: Keys.K): int { key.n + self.x }\n}\n\
         fn main(): int { let m: M = M[1]\n m.(Keys.K[41]) }",
    );
    check_sources(&files).unwrap();

    files.add_file("c.brf", "mod M: @Index(Keys.K, int) {}");
    let err = files.format_error(&check_sources(&files).unwrap_err());
    assert!(
        err.contains("duplicate contract `@Index` on module `M`"),
        "{err}"
    );
}

#[test]
fn contract_functions_do_not_collide_with_ordinary_names_or_type_params() {
    compile(
        r#"
mod M(T: Any): @Sequence(T) & @Index(ulng, T) & @Eq & @Ord {
    pub type M[pub x: T]
    pub fn sequence(): int { 1 }
    pub fn index(): int { 2 }
    pub fn eq(): int { 3 }
    pub fn ord(): int { 4 }
    pub fn @sequence(ref data: T, length: ulng): M { M[data] }
    pub fn @index(self: M, key: ulng): T { self.x }
    pub fn @eq(self: M, other: M): bln { true }
    pub fn @ord(self: M, other: M): int { 0 }
}

mod ParamName(index: Any): @Index(ulng, index) {
    pub type ParamName[pub x: index]
    pub fn @index(self: ParamName, key: ulng): index { self.x }
}

fn main(): int {
    let m: M(int) = [10]
    let p: ParamName(int) = ParamName(int)[5]
    if m == [20] && !(m < [20]) {
        m.(0) + p.(0) + M(int).sequence() + M(int).index() + M(int).eq() + M(int).ord()
    } else {
        0
    }
}
"#,
    )
    .unwrap();
}

#[test]
fn function_names_alone_do_not_enable_contract_syntax() {
    let module = r#"
mod M {
    pub type M[pub x: int]
    pub fn sequence(ref data: int, len: ulng): M { M[42] }
    pub fn str_literal(ref data: byt, len: ulng): M { M[42] }
    pub fn eq(self: M, other: M): bln { true }
    pub fn ord(self: M, other: M): int { 0 }
    pub fn index(self: M, key: ulng): int { self.x }
}
"#;
    for (expr, expected) in [
        (
            "let x: M = [1]",
            "cannot be constructed from a list literal",
        ),
        ("let x: M = []", "expected `M`, found `[]`"),
        (
            "let x: M = \"x\"",
            "cannot be constructed from a string literal",
        ),
        ("m == m", "cannot compare values of type `M`"),
        ("m < m", "cannot order values of type `M`"),
        ("m.(0)", "type `M` does not implement `@Index`"),
        ("m.0", "field `0` on type `M` is named `x`"),
    ] {
        let err = check_err(&format!(
            "{module}\nfn main(): int {{ let m: M = M[0]\n{expr}\n0 }}"
        ));
        assert!(err.contains(expected), "{expr}: {err}");
    }
}

#[test]
fn index_checks_access_mode_receiver_and_key() {
    let library = format!(
        "{STR}\n\
         mod Arr: @Index(ulng, int) {{ pub type Arr[pub ref data: int]\n pub fn @index(ref self: Arr, key: ulng): ref int {{ self.data.adr + key }} }}\n\
         mod Map: @Index(std.Str, int) {{ pub type Map[pub x: int]\n pub fn @index(self: Map, key: std.Str): int {{ self.x }} }}\n\
         fn make(): Arr {{ Arr[null] }}"
    );
    let vars = r#"
    let a: Arr = make()
    let s: std.Str = "hi"
    let m: Map = Map[1]
"#;
    for (body, expected) in [
        ("s.(0) = 'a'", "invalid assignment target"),
        ("s.0 = 'a'", "invalid assignment target"),
        ("s.(0).adr", "cannot take address of temporary value"),
        (
            "ref r: chr = s.0",
            "cannot create reference to temporary value",
        ),
        ("a.(0).adr = null", "cannot rebind temporary reference"),
        ("a.0.adr = null", "cannot rebind temporary reference"),
        ("make().(0)", "cannot create reference to temporary value"),
        ("make().0", "cannot create reference to temporary value"),
        ("a.(true)", "expected `ulng`, found `bln`"),
        ("m.0", "expected `std.Str`, found `int`"),
    ] {
        let err = check_err(&format!(
            "{library}\nfn main(): int {{ {vars}\n{body}\n0 }}"
        ));
        assert!(err.contains(expected), "{body}: {err}");
    }
}

#[test]
fn comparisons_infer_literals_on_either_side() {
    let extra = r#"
mod Bag: @Sequence(int) & @Eq & @Ord {
    pub type Bag[pub len: ulng]
    pub fn @sequence(ref data: int, length: ulng): Bag { Bag[length] }
    pub fn @eq(self: Bag, other: Bag): bln { self.len == other.len }
    pub fn @ord(self: Bag, other: Bag): int { @convert(int, self.len) - @convert(int, other.len) }
}
fn left_diverges_first(s: std.Str): int {
    for {
        { ret 42
          "left" } == { if s == "stop" { break }
                        s }
    }
}
fn main(): int {
    let s: std.Str = "hi"
    let v: Bag = [1, 2]
    let ok: bln = s == "hi" && ("hi") == s && s != "z" && s < "z" && { "a" } <= s
        && v == [1, 2] && [1, 2] == v && [] < v && v > ([])
    if ok { 0 } else { 1 }
}
"#;
    compile(&format!("{STR}\n{extra}")).unwrap();
    for (literal, kind) in [("\"a\"", "string"), ("[1]", "list")] {
        let err = check_err(&format!("fn main(): int {{ {literal} == {literal}\n0 }}"));
        assert!(
            err.contains(&format!("cannot infer type for {kind} literal")),
            "{err}"
        );
    }
}

#[test]
fn hash_contract_requires_eq_and_feeds_the_hash_builtin() {
    let err = check_err(
        "mod M: @Hash { pub type M [pub v: int]\n pub fn @hash(self: M): ulng { 0 } }\nfn main(): int { 0 }",
    );
    assert!(
        err.contains("module `M` contract `@Hash` requires `@Eq` as well"),
        "{err}"
    );

    compile(
        "
mod Point: @Eq & @Hash {
    pub type Point [pub x: int, pub y: int]
    pub fn @eq(self: Point, other: Point): bln { self.x == other.x && self.y == other.y }
    pub fn @hash(self: Point): ulng { @hash(self.x) * 31 + @hash(self.y) }
}
fn main(): int {
    if @hash(Point[1, 2]) == @hash(Point[1, 2]) { 0 } else { 1 }
}
",
    )
    .unwrap();
}

#[test]
fn type_parameter_bounds_are_checked_at_instantiation() {
    let source = "
mod Keyed(K: @Hash, V: Any) { pub fn id(key: K): K { key } }
mod Sorted(T: @Ord & @Eq) { pub fn lt(a: T, b: T): bln { a < b } }
mod Tagged: @Eq & @Hash {
    pub type Tagged [pub tag: int]
    pub fn @eq(self: Tagged, other: Tagged): bln { self.tag == other.tag }
    pub fn @hash(self: Tagged): ulng { @hash(self.tag) }
}
type Plain [v: int]
";
    compile(&format!(
        "{source}fn main(): int {{
    let a: int = Keyed(int, Plain).id(1)
    let b: Tagged = Keyed(Tagged, dbl).id(Tagged[2])
    if Sorted(chr).lt('a', 'b') && Sorted(ulng).lt(1, 2) {{ a + b.tag }} else {{ 0 }}
}}
"
    ))
    .unwrap();

    for (main, expected) in [
        (
            "Keyed(dbl, int).id(1.0)\n 0",
            "`dbl` does not satisfy `@Hash` required by type parameter `K` of `Keyed`",
        ),
        (
            "let p: Plain = Keyed(Plain, int).id(Plain[1])\n 0",
            "`Plain` does not satisfy `@Hash` required by type parameter `K` of `Keyed`",
        ),
        (
            "if Sorted(Tagged).lt(Tagged[1], Tagged[2]) { 1 } else { 0 }",
            "`Tagged` does not satisfy `@Ord` required by type parameter `T` of `Sorted`",
        ),
        (
            "if Sorted(bln).lt(true, false) { 1 } else { 0 }",
            "`bln` does not satisfy `@Ord` required by type parameter `T` of `Sorted`",
        ),
    ] {
        let err = check_err(&format!("{source}fn main(): int {{\n {main}\n}}\n"));
        assert!(err.contains(expected), "{main}: {err}");
    }

    for (decl, expected) in [
        (
            "mod M(T: @Index(ulng, int)) {}",
            "`@Index` cannot bound a type parameter; use `@Eq`, `@Ord`, or `@Hash`",
        ),
        (
            "mod M(T: @Hash & @Hash) {}",
            "duplicate bound `@Hash` on `T`",
        ),
        ("mod M(T: @Nope) {}", "unknown contract `@Nope`"),
    ] {
        let err = check_err(&format!("{decl}\nfn main(): int {{ 0 }}"));
        assert!(err.contains(expected), "{decl}: {err}");
    }
}
