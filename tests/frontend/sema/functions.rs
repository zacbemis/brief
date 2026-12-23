use super::{check_err, compile};

#[test]
fn generic_functions_share_specializations_and_erase_type_arguments() {
    let typed = compile(
        "
mod Item { pub type Item [pub value: int] }
mod Alias = Item
fn identity(T: type)(value: T): T { value }
fn unused(T: type)(value: T): T { value }
fn main(): int {
    identity(Item)(Item[1])
    identity(Alias)(Alias[2])
    identity([])([])
    identity(int)(42)
}
",
    )
    .unwrap();
    let instances = typed
        .functions
        .iter()
        .filter(|func| func.name != "main")
        .map(|func| (func.name.as_str(), func.params.len()))
        .collect::<Vec<_>>();
    assert_eq!(
        instances,
        [
            ("identity(Item)", 1),
            ("identity([])", 1),
            ("identity(int)", 1)
        ]
    );
}

#[test]
fn grouped_call_diagnostics() {
    for (call, expected) in [
        ("choose(int)", "expects 3 argument group(s), got 1"),
        (
            "choose(int, bln)(1)(2)",
            "expects 1 type argument(s), got 2",
        ),
        ("choose(1)(1)(2)", "expected type"),
        ("choose(value)(1)(2)", "unknown type `value`"),
        ("choose(int)(1, 2)()", "expects 1 argument(s), got 2"),
        ("choose(int)(1)(false)", "expected `int`, found `bln`"),
    ] {
        let error = check_err(&format!(
            "
fn choose(T: type)(a: T)(b: T): T {{ b }}
fn main(): int {{
    let value: int = 0
    {call}
}}
"
        ));
        assert!(error.contains(expected), "{call}: {error}");
    }
}

#[test]
fn rejects_invalid_parameter_groups_before_instantiation() {
    for (source, expected) in [
        (
            "fn duplicate(T: type)(T: type) {} fn main(): int { 0 }",
            "duplicate parameter `T`",
        ),
        (
            "fn duplicate(T: type)(T: T) {} fn main(): int { 0 }",
            "duplicate parameter `T`",
        ),
        (
            "fn duplicate(x: int)(x: int) {} fn main(): int { 0 }",
            "duplicate parameter `x`",
        ),
        (
            "fn reserved(int: type) {} fn main(): int { 0 }",
            "built-in name `int`",
        ),
        (
            "fn main(T: type)(): int { 0 }",
            "`main` must have a single runtime parameter group",
        ),
        (
            "mod M { pub fn @eq(T: type)(x: T): bln { true } } fn main(): int { 0 }",
            "a contract function must have a single runtime parameter group",
        ),
    ] {
        let error = check_err(source);
        assert!(error.contains(expected), "{source}: {error}");
    }
}

#[test]
fn rejects_unbounded_type_expansion_in_generic_recursion() {
    let error = check_err(
        "
mod Wrapper(T: Any) { pub type Wrapper [pub value: T] }
fn grow(T: type)(): int { grow(Wrapper(T))() }
fn main(): int { grow(int)() }
",
    );
    assert!(error.contains("instantiation depth limit"), "{error}");
}
