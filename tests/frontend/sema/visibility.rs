use super::{check_err, compile};

const BANK: &str = "
mod Bank {
    pub type Bank [
        pub id: int
        balance: lng
    ]
    type Ledger [pub count: int]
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
    @convert(int, account.balance() + Bank.Child.peek(account)) + Bank.ledger() + account.id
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
            "cannot construct `Bank` here because field `balance` is private",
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
    pub type Box [value: T, T]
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
        ("Box(int).make(1).helper()", "`Box(int).helper` is private"),
    ] {
        let error = check_err(&format!(
            "
mod Box(T: Any) {{
    pub type Box [value: T, T]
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
fn private_module_type_cannot_be_named_through_its_module() {
    let error = check_err(
        "
mod Counter {
    type Counter [pub count: int]
    pub fn new(): Counter { Counter[0] }
}
fn main(): int {
    let counter: Counter = Counter.new()
    0
}
",
    );
    assert!(error.contains("`Counter` is private"), "{error}");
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
            "type Point [pub x: int]\nfn main(): int { 0 }",
            "`pub` has no effect at the top level",
        ),
        (
            "mod M { pub type M [pub value: int]\n fn @eq(self: M, other: M): bln { true } }\nfn main(): int { 0 }",
            "contract functions must be `pub`",
        ),
    ] {
        let error = check_err(source);
        assert!(error.contains(expected), "{source}: {error}");
    }
}
