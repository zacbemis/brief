use super::{check_err, compile};

const BANK: &str = "
mod Bank {
    type Bank [
        id: int
        priv balance: lng
    ]
    priv type Ledger [count: int]
    priv mod Audit {
        fn check(account: Bank): bln { account.balance >= 0 }
        priv fn secret(): int { 7 }
        fn reveal(): int { secret() }
    }
    mod Shown { fn f(): int { 1 } }
    priv mod Hidden = Shown
    priv extern fn abs(x: int): int

    fn open(id: int): Bank { Bank[id, 0] }
    fn deposit(ref self: Bank, amount: lng) {
        self.balance += amount
        if !Audit.check(self) { @trap() }
    }
    fn balance(self: Bank): lng { self.balance }
    priv fn fee(self: Bank): lng { 1 }
    fn ledger(): int {
        let ledger: Ledger = Ledger[Audit.reveal() + Hidden.f() + abs(-1)]
        ledger.count
    }

    mod Child {
        fn peek(account: Bank): lng { account.balance + account.fee() + fee(account) }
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
mod A { priv fn secret(): int { 1 } }
mod B { fn peek(): int { A.secret() } }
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
    type Box [priv value: T, priv T]
    fn make(value: T): Box { Box[value, value] }
    fn get(self: Box): T { self.1 }
    priv fn helper(self: Box): T { self.value }
    fn cross(): int { Box(int).make(5).helper() }
    fn other(boxed: Box(lng)): lng { boxed.value }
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
    type Box [priv value: T, priv T]
    fn make(value: T): Box {{ Box[value, value] }}
    priv fn helper(self: Box): T {{ self.value }}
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
    priv type Counter [count: int]
    fn new(): Counter { Counter[0] }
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
fn rejects_misplaced_or_inconsistent_priv() {
    for (source, expected) in [
        (
            "priv fn helper(): int { 1 }\nfn main(): int { 0 }",
            "`priv` has no effect at the top level; declare the item inside a module",
        ),
        (
            "priv mod M {}\nfn main(): int { 0 }",
            "`priv` has no effect at the top level",
        ),
        (
            "type Point [priv x: int]\nfn main(): int { 0 }",
            "`priv` has no effect at the top level",
        ),
        (
            "mod M { type M [value: int]\n priv fn @eq(self: M, other: M): bln { true } }\nfn main(): int { 0 }",
            "contract functions cannot be `priv`",
        ),
    ] {
        let error = check_err(source);
        assert!(error.contains(expected), "{source}: {error}");
    }
}
