use super::{check_err, compile};

const STR: &str = include_str!("../../../std/str.brf");
const ARR: &str = include_str!("../../../std/arr.brf");

#[test]
fn uses_the_expected_types_owning_module_constructor() {
    compile(
        r#"
mod Text: @StrLiteral {
    type t [ length: ulng ]
    fn @str_literal(ref data: byt, length: ulng): t { t[length] }
}

mod str: @StrLiteral {
    type t [ ref bytes: byt ]
    fn @str_literal(ref data: byt, length: ulng): t { t[data] }
}

fn make(flag: bln): Text.t { if flag { "é" } else { "" } }
fn read(value: Text.t): int { @convert(int, value.length) }
fn main(): int {
    let value: Text.t = "x"
    let bytes: str.t = ""
    value = make(false)
    read("y") + read(value)
}
"#,
    )
    .unwrap();
}

#[test]
fn allows_str_as_a_user_defined_name_and_str_references_in_externs() {
    compile(&format!(
        "{STR}\n\
         extern fn inspect(ref s: std.Str.t): int\n\
         extern fn read_text(): ref std.Str.t\n\
         fn str(): int {{ inspect(read_text()) }}\n\
         fn main(): int {{ str() }}"
    ))
    .unwrap();
    compile("type str[n: int]\nfn main(): int { str[42].n }").unwrap();
}

#[test]
fn rejects_missing_context_or_constructor() {
    for body in [
        "\"hello\"\n0",
        "@convert(int, \"1\")",
        "@convert(int, @size(\"hello\"))",
        "@convert(int, @align(\"hello\"))",
    ] {
        let error = check_err(&format!("fn main(): int {{ {body} }}"));
        assert!(
            error.contains("cannot infer type for string literal"),
            "{error}"
        );
    }

    for ty in ["int", "Record", "std.Arr(byt).t"] {
        let error = check_err(&format!(
            "{ARR}\ntype Record[n: int]\nfn main(): int {{ let value: {ty} = \"\"\n0 }}"
        ));
        assert!(
            error.contains(&format!(
                "type `{ty}` cannot be constructed from a string literal"
            )),
            "{error}"
        );
    }
}

#[test]
fn rejects_incompatible_str_literal_signatures() {
    for signature in [
        "fn @str_literal(data: byt, length: ulng): t { t[length] }",
        "fn @str_literal(ref data: int, length: ulng): t { t[length] }",
        "fn @str_literal(ref data: byt, length: int): t { t[0] }",
        "fn @str_literal(ref data: byt, length: ulng): ulng { length }",
        "fn @str_literal(ref data: byt): t { t[0] }",
    ] {
        let error = check_err(&format!(
            "mod Text: @StrLiteral {{ type t[length: ulng]\n{signature} }}\n\
             fn main(): int {{ 0 }}"
        ));
        assert!(
            error.contains("module `Text` contract `@StrLiteral` requires `fn @str_literal("),
            "{error}"
        );
    }
}

#[test]
fn does_not_give_std_str_special_extern_abi_or_list_literals() {
    for (source, expected) in [
        (
            "fn main(): int { let s: std.Str.t = [65]\n 0 }",
            "type `std.Str.t` cannot be constructed from a list literal",
        ),
        (
            "fn main(): int { let s: std.Str.t = []\n 0 }",
            "expected `std.Str.t`, found `[]`",
        ),
        (
            "extern fn inspect(s: std.Str.t): int\nfn main(): int { 0 }",
            "record type `std.Str.t` cannot be passed by value",
        ),
        (
            "extern fn read_text(): std.Str.t\nfn main(): int { 0 }",
            "record type `std.Str.t` cannot be returned by value",
        ),
    ] {
        let error = check_err(&format!("{source}\n{STR}"));
        assert!(error.contains(expected), "{error}");
    }
}
