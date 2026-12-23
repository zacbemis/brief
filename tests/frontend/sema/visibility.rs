use super::{check_err, compile};

const BANK: &str = "
mod Bank {
    type Bank [
        id: int
        balance: lng
    ]
    type Ledger [count: int]
    pub fn make(): Ledger { Ledger[1] }
    mod Audit {
        pub fn check(account: Bank): bln { account.balance >= 0 }
        fn secret(): int { 7 }
        pub fn reveal(): int { secret() }
    }
    pub mod Shown { pub fn f(): int { 1 } }
    mod Hidden = Shown
    extern fn abs(x: int): int

    pub fn open(id: int): Bank { Bank[id, 0] }
    pub fn deposit(ref self: Bank, amount: lng) {
        self.balance += amount
        if !Audit.check(self) { @trap() }
    }
    pub fn balance(self: Bank): lng { self.balance }
    fn fee(self: Bank): lng { 1 }
    pub fn ledger(): int {
        let ledger: Ledger = Ledger[Audit.reveal() + Hidden.f() + abs(-1)]
        ledger.count
    }

    pub mod Child {
        pub fn peek(account: Bank): lng { account.balance + account.fee() + fee(account) }
    }
}
";

fn with_bank(main: &str) -> String {
    format!("{BANK}\nfn main(): int {{\n{main}\n}}\n")
}

#[test]
fn private_items_are_visible_inside_their_module_and_nested_modules() {
    compile(&with_bank(
        "
    let account: Bank = Bank.open(1)
    account.deposit(41)
    @convert(int, account.balance() + Bank.Child.peek(account)) + Bank.ledger()
",
    ))
    .unwrap();
}

#[test]
fn rejects_access_to_private_items_from_outside_their_module() {
    for (main, expected) in [
        (
            "@convert(int, Bank.open(1).balance)",
            "field `balance` of `Bank` is private",
        ),
        (
            "let account: Bank = Bank.open(1)\n account.balance = 5\n 0",
            "field `balance` of `Bank` is private",
        ),
        (
            "let account: Bank = Bank[1, 2]\n 0",
            "cannot construct `Bank` here because its fields are private",
        ),
        (
            "Bank.make().count",
            "field `count` of `Bank.Ledger` is private",
        ),
        (
            "@convert(int, Bank.fee(Bank.open(1)))",
            "`Bank.fee` is private",
        ),
        ("@convert(int, Bank.open(1).fee())", "`Bank.fee` is private"),
        ("Bank.Audit.reveal()", "`Bank.Audit` is private"),
        ("Bank.Hidden.f()", "`Bank.Hidden` is private"),
        ("Bank.abs(-1)", "`Bank.abs` is private"),
        (
            "let ledger: Bank.Ledger = Bank.Ledger[1]\n 0",
            "`Bank.Ledger` is private",
        ),
        (
            "@convert(int, @size(Bank.Ledger))",
            "`Bank.Ledger` is private",
        ),
    ] {
        let error = check_err(&with_bank(main));
        assert!(error.contains(expected), "{main}: {error}");
    }

    let error = check_err(&format!("{BANK}\nuse Bank.Audit\nfn main(): int {{ 0 }}\n"));
    assert!(error.contains("`Bank.Audit` is private"), "{error}");
}

#[test]
fn nested_modules_cannot_reach_private_items_of_siblings() {
    let error = check_err(
        "
mod A { fn secret(): int { 1 } }
mod B { pub fn peek(): int { A.secret() } }
fn main(): int { B.peek() }
",
    );
    assert!(error.contains("`A.secret` is private"), "{error}");
}

#[test]
fn parameterized_module_instances_share_private_access() {
    compile(
        "
mod Box(T: Any) {
    type Box [value: T, T]
    pub fn make(value: T): Box { Box[value, value] }
    pub fn get(self: Box): T { self.1 }
    fn helper(self: Box): T { self.value }
    pub fn cross(): int { Box(int).make(5).helper() }
    pub fn other(boxed: Box(lng)): lng { boxed.value }
}
fn main(): int {
    let boxed: Box(int) = Box(int).make(3)
    boxed.get() + Box(bln).cross() + @convert(int, Box(int).other(Box(lng).make(2)))
}
",
    )
    .unwrap();

    for (main, expected) in [
        (
            "Box(int).make(1).value",
            "field `value` of `Box(int)` is private",
        ),
        ("Box(int).make(1).1", "field `1` of `Box(int)` is private"),
        (
            "Box(int)[1, 2]\n0",
            "cannot construct `Box(int)` here because its fields are private",
        ),
        ("Box(int).make(1).helper()", "`Box(int).helper` is private"),
    ] {
        let error = check_err(&format!(
            "
mod Box(T: Any) {{
    type Box [value: T, T]
    pub fn make(value: T): Box {{ Box[value, value] }}
    fn helper(self: Box): T {{ self.value }}
}}
fn main(): int {{ {main} }}
"
        ));
        assert!(error.contains(expected), "{main}: {error}");
    }
}

#[test]
fn associated_names_follow_module_visibility_but_fields_follow_type_visibility() {
    compile(
        "
mod Outer {
    mod Inner {
        type Inner [count: int]
        pub fn new(): Inner { Inner[1] }
        pub fn get(self: Inner): int { self.count }
    }
    pub fn make(): Inner { Inner.new() }
    pub mod Alias = Inner
}
mod Point { pub type Point [x: int, y: int] }
fn pass(c: Outer.Alias): Outer.Alias { c }
fn main(): int {
    let counter: Outer.Alias = pass(Outer.make())
    let p: Point = Point[0, counter.get()]
    p.x = p.y
    p.x + @convert(int, @size(Outer.Alias) + @align(Outer.Alias))
}
",
    )
    .unwrap();
    for (src, expected) in [
        (
            "mod Token { type Token [] }\nfn main(): int { Token[]\n0 }",
            "cannot construct `Token` here because its fields are private",
        ),
        (
            "mod Outer { mod Inner { type Inner [x: int] } }\nfn main(): int { @convert(int, @size(Outer.Inner)) }",
            "`Outer.Inner` is private",
        ),
        (
            "mod Outer { mod Inner { type Inner [x: int] }\nfn read(i: Inner): int { i.x } }\nfn main(): int { 0 }",
            "field `x` of `Outer.Inner` is private",
        ),
        (
            "mod Counter { type Counter [count: int]\npub fn new(): Counter { Counter[0] } }\nfn main(): int { let c: Counter = Counter.new()\nc.count += 1\n0 }",
            "field `count` of `Counter` is private",
        ),
        (
            "mod Outer { mod Box(T: Any) { type Box [value: T]\npub fn make(v: T): Box { Box[v] } }\npub mod Export = Box\nfn read(b: Box(int)): int { b.value } }\nfn main(): int { 0 }",
            "field `value` of `Outer.Box(int)` is private",
        ),
        (
            "mod Outer { mod Box(T: Any) { type Box [value: T]\npub fn make(v: T): Box { Box[v] } }\npub mod Export = Box }\nfn main(): int { let b: Outer.Export(int) = Outer.Export(int)[1]\n0 }",
            "cannot construct `Outer.Box(int)` here because its fields are private",
        ),
        (
            "mod Outer { mod Box(T: Any) { type Box [value: T]\npub fn make(v: T): Box { Box[v] } }\npub mod Export = Box }\nfn main(): int { Outer.Export(int).make(1).value }",
            "field `value` of `Outer.Box(int)` is private",
        ),
    ] {
        let error = check_err(src);
        assert!(error.contains(expected), "{src}: {error}");
    }

    compile(
        "
mod Outer {
    mod Inner { pub type Inner [x: int] }
    pub mod Export = Inner
    pub fn inside(): int { Inner[20].x }
}
fn main(): int {
    let e: Outer.Export = Outer.Export[22]
    Outer.inside() + e.x
}
",
    )
    .unwrap();
}

#[test]
fn private_nested_template_and_public_reexport_alias() {
    let error = check_err(
        "
mod M {
    mod N(T: Any) { pub fn f(): int { 0 } }
}
fn main(): int { M.N(int).f() }
",
    );
    assert!(error.contains("`M.N` is private"), "{error}");

    compile(
        "
mod M {
    mod N { pub fn f(): int { 42 } }
    pub mod P = N
}
fn main(): int { M.P.f() }
",
    )
    .unwrap();
}

#[test]
fn rejects_misplaced_or_inconsistent_pub() {
    for (source, expected) in [
        (
            "pub fn helper(): int { 1 }\nfn main(): int { 0 }",
            "`pub` has no effect at the top level; declare the item inside a module",
        ),
        (
            "pub mod M {}\nfn main(): int { 0 }",
            "`pub` has no effect at the top level",
        ),
        (
            "pub type Point [x: int]\nfn main(): int { 0 }",
            "`pub` has no effect at the top level",
        ),
        (
            "mod M { pub type M [value: int]\n fn @eq(self: M, other: M): bln { true } }\nfn main(): int { 0 }",
            "contract functions must be `pub`",
        ),
    ] {
        let error = check_err(source);
        assert!(error.contains(expected), "{source}: {error}");
    }
}
