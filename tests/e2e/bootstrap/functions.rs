use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn function_calls_and_recursion_match_stage_zero() {
    let dir =
        std::env::temp_dir().join(format!("brief_bootstrap_functions_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create function test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("functions.brf");

    // Cases adapted from the stage-0 function and grouped-call tests.
    for input in [
        r#"
fn main(): int {
    let x: int = 4
    let packed: int = pack(x, { x = 2
        noop()
    }, id(x))
    bump(x)
    if x != 2 { ret 1 }
    packed
}
fn pack(a: int, empty: [], b: int): int { a * 10 + b }
fn id(n: int): int { n }
fn noop(): [] { ret }
fn bump(n: int) { n += 100
    n
}
"#,
        r#"
fn check(a: byt, b: sht, c: usht, d: uint, e: lng, f: ulng, g: flt, h: dbl, i: chr, j: bln, k: [], l: int): int {
    if a == 255 && b == -32768 && c == 65535 && d == 4294967295 && e == -9223372036854775808
        && f == 18446744073709551615 && g == 0.5 && h == 1.5 && i == '🚀' && j { l } else { 1 }
}
fn signed(): sht { -32768 }
fn small(n: byt): byt { n }
fn single(): flt { 0.5 }
fn double(): dbl { 1.5 }
fn letter(): chr { '\u{1F680}' }
fn flag(): bln { true }
fn main(): int {
    check(small(255), signed(), 65535, 4294967295, -9223372036854775808, high(18446744073709551614),
        single(), double(), letter(), flag(), [], 42)
}
fn high(x: ulng): ulng { x + 1 }
"#,
        r#"
fn main(): int {
    if sum10(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0) != 55.0 { ret 1 }
    sum9(1, 2, 3, 4, 5, 6, 7, 8, 6)
}
fn sum10(a: dbl, b: dbl, c: dbl, d: dbl, e: dbl, f: dbl, g: dbl, h: dbl, i: dbl, j: dbl): dbl {
    a + b + c + d + e + f + g + h + i + j
}
fn sum9(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int, i: int): int {
    a + b + c + d + e + f + g + h + i
}
"#,
        r#"
fn main(): int {
    if fact(5) != 120 || !even(128) || even(127) || ack(2, 2) != 7 { ret 1 }
    42
}
fn even(n: int): bln { if n == 0 { true } else { odd(n - 1) } }
fn odd(n: int): bln { if n == 0 { false } else { even(n - 1) } }
fn fact(n: int): int { if n <= 1 { 1 } else { n * fact(n - 1) } }
fn ack(m: int, n: int): int {
    if m == 0 { n + 1 } else if n == 0 { ack(m - 1, 1) } else { ack(m - 1, ack(m, n - 1)) }
}
"#,
        r#"
fn main(): int {
    false && bad_flag(1 / 0)
    bomb({ ret 42 }, 1 / 0)
}
fn bad_flag(n: int): bln { n / 0 == 1 }
fn bomb(a: int, b: int): int { a / b }
"#,
        r#"
fn bounce(): int { main() }
fn main(): int { if true { 42 } else { bounce() } }
"#,
        r#"
fn exit(value: int): int { value + 1 }
fn printf(value: int): int { value * 2 }
fn main(): int { printf(exit(20)) }
"#,
        r#"
type Pair[n: int]
mod Packed {
    pub fn read(p: Pair)()(n: int, unit: [])(): int { p.n * 10 + n }
    pub fn pick()(ref p: Pair)(bias: int): ref int {
        p.n += bias
        p.n
    }
}
fn main(): int {
    let p: Pair = Pair[4]
    let value: int = Packed.read(p)()({ p.n = 2
        p.n
    }, [])()
    Packed.pick()(p)(1) += 2
    if p.n != 5 { ret 1 }
    value
}
"#,
        r#"
fn add(a: int)(b: int): int { a + b }
fn recurse()(n: int)(): int { if n == 0 { 40 } else { recurse()(n - 1)() } }
fn nothing() {}
fn main(): int {
    nothing()
    (add(recurse()(5)())
        (add(1)(1)))
}
"#,
        r#"
fn choose(f: int)(ref n: int)(tail: int): int { f + n + tail }
fn main(): int { choose(1)({ ret 42 })(@trap()) }
"#,
    ] {
        fs::write(&source, input).expect("write function case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{input}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{input}");
        }
    }

    for (input, diagnostic) in [
        ("fn f(): int { 0 }", "missing `main` function"),
        (
            "fn main(x: int): int { x }",
            "`main` parameter must have type `Arr(Str)`, got `int`",
        ),
        ("fn main() {}", "`main` must return `int`"),
        (
            "fn main()(): int { 0 }",
            "`main` must have a single runtime parameter group",
        ),
        (
            "fn f(x: int)(x: int): int { x }\nfn main(): int { f(1)(2) }",
            "duplicate parameter `x`",
        ),
        (
            "fn f(x: int)(): int { x }\nfn main(): int { f(1) }",
            "wrong number of argument groups for function `f`",
        ),
        (
            "fn f(x: int)(y: int): int { x + y }\nfn main(): int { f(1, 2)() }",
            "wrong number of arguments in group for function `f`",
        ),
        (
            "fn f(x: int)(y: int): int { x + y }\nfn main(): int { f(1)(true) }",
            "expected `int`, found `bln`",
        ),
        (
            "extern fn abs(x: int): int\nfn main(): int { abs()(1) }",
            "wrong number of argument groups for function `abs`",
        ),
        ("fn main(): int { f() }", "undefined function `f`"),
        (
            "fn main(): int { int(1) }",
            "cannot call type `int` as a function",
        ),
        (
            "fn int(): int { 0 }\nfn main(): int { 0 }",
            "primitive type name `int`",
        ),
        (
            "fn f(): int { 0 }\nfn f(): int { 1 }\nfn main(): int { f() }",
            "duplicate function `f`",
        ),
        (
            "fn f(x: int, x: int): int { x }\nfn main(): int { f(1, 2) }",
            "duplicate parameter `x`",
        ),
        (
            "fn f(x: int): int { let x: int = 1\nx }\nfn main(): int { f(1) }",
            "duplicate variable `x`",
        ),
        (
            "fn f(x: int): int { x }\nfn main(): int { f() }",
            "wrong number of arguments to function `f`",
        ),
        (
            "fn f(x: int): int { x }\nfn main(): int { f(1, 2) }",
            "wrong number of arguments to function `f`",
        ),
        (
            "fn f(x: int): int { x }\nfn main(): int { f(true) }",
            "expected `int`, found `bln`",
        ),
        (
            "fn f(b: byt): byt { b }\nfn main(): int { f(256)\n0 }",
            "integer literal does not fit in `byt`",
        ),
        (
            "fn f(): int { 0 }\nfn main(): int { let f: int = 1\nf() }",
            "cannot call local variable `f` as a function",
        ),
        (
            "fn f(x: int): int { x }\nfn main(): int { x }",
            "undefined variable `x`",
        ),
        (
            "fn f(): bln { ret 1 }\nfn main(): int { 0 }",
            "expected `bln`, found `int`",
        ),
        (
            "fn f() { ret 1 }\nfn main(): int { 0 }",
            "expected `[]`, found `int`",
        ),
    ] {
        fs::write(&source, input).expect("write invalid function case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {input}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    fs::remove_dir_all(&dir).expect("remove function test directory");
}
