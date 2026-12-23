use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{
    assert_failure, assert_ok, build_eval_wrapper, build_stage1, run_both, run_both_files,
};

#[test]
fn generic_functions_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_generics_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create generic test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("main.brf");
    let definitions = dir.join("generics.brf");

    // Adapted from the Rust compiler's generic identity, swap, and grouped
    // calls tests, using stage 1's scalar, record, and unit types.
    fs::write(
        &definitions,
        r#"
mod Generic {
    pub fn identity(T: type)(x: T): T { x }
    pub fn swap(T: type)(ref a: T, ref b: T) {
        let temp: T = a
        a = b
        b = temp
    }
    pub fn pass(T: type)(ref value: T)(n: int): ref T {
        if n == 0 { ret value }
        relay(T)(value)(n - 1)
    }
    fn relay(T: type)(ref value: T)(n: int): ref T { pass(T)(value)(n) }
    pub fn replace(A: type)(ref a: A)(B: type)(b: B)(flag: bln): ref A {
        if flag { a = @convert(A, b) }
        a
    }
    pub fn choose(A: type, B: type)(a: A, b: B): B { b }
    pub fn layout(T: type): ulng { @size(T) }
    pub fn unused(T: type)(value: T): int { missing }
}
"#,
    )
    .unwrap();
    fs::write(
        &source,
        r#"
mod Record { pub type Record[pub x: int, pub y: int] }
use Generic as G
fn main(): int {
    let x: int = G.identity(int)(20)
    let y: int = G.identity(int)(21)
    G.swap(int)(if true { x } else { y }, y)
    if x != 21 || y != 20 { ret 1 }
    let a: Record = G.identity(Record)(Record[20, 0])
    let b: Record = G.identity(Record.Record)(Record[21, 1])
    G.swap(Record)(a, b)
    if a.x != 21 || b.x != 20 || a.y != 1 { ret 2 }
    G.pass(Record)(a)(5).y += 21
    G.identity([])([])
    if G.layout(Record) != 8 || G.layout([]) != 0 { ret 3 }
    if G.choose(int, lng)(0, 4294967296) != 4294967296 || G.choose(lng, int)(0, 7) != 7 { ret 4 }
    let saved: int = G.replace(int)(x)(lng)(40)(true)
    if saved != 40 || x != 40 || a.y != 22 { ret 5 }
    b.x + a.y
}
"#,
    )
    .unwrap();
    for output in run_both_files(&dir, &stage1, &[&source, &definitions], &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }

    // Matching type IDs, including aliases, must share a concrete body. A
    // different type must not reuse it, and type arguments must not reach QBE.
    let cache = r#"
mod Box { pub type Box[pub value: int] }
mod Alias = Box
fn identity(T: type)(value: T): T { value }
fn unused(T: type)(value: T): T { missing }
fn main(): int {
    let Alias: int = 1
    let a: Box = identity(Box)(Box[20])
    let b: Alias = identity(Alias)(Box[22])
    identity(int)(Alias)
    if identity(int)(2) != 2 { ret 1 }
    a.value + b.value
}
"#;
    fs::write(&source, cache).unwrap();
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }
    let output = assert_ok(Command::new(&stage1).arg("--emit-qbe").arg(&source));
    let il = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        il.lines().filter(|l| l.starts_with("function ")).count(),
        2,
        "expected one specialization for Box and one for int:\n{il}"
    );
    assert!(
        il.lines()
            .filter(|line| line.contains(" call "))
            .all(|line| !line.contains(',')),
        "type arguments leaked into runtime calls:\n{il}"
    );

    for (input, diagnostic) in [
        (
            "fn wrong(T: type, x: int) {}\nfn main(): int { 0 }",
            "cannot mix compile-time and runtime parameters",
        ),
        (
            "fn wrong(ref T: type) {}\nfn main(): int { 0 }",
            "type parameters cannot be `ref`",
        ),
        (
            "fn wrong(T: type)(T: int) {}\nfn main(): int { 0 }",
            "duplicate parameter `T`",
        ),
        (
            "fn wrong(int: type) {}\nfn main(): int { 0 }",
            "cannot use built-in name `int` as a type parameter",
        ),
        (
            "fn main(T: type): int { 0 }",
            "`main` must have a single runtime parameter group",
        ),
        (
            "fn id(T: type)(x: T): T { x }\nfn main(): int { id(int) }",
            "wrong number of argument groups for function `id`",
        ),
        (
            "fn id(T: type)(x: T): T { x }\nfn main(): int { id(int, lng)(1) }",
            "wrong number of type arguments in group for function `id`",
        ),
        (
            "fn id(T: type)(x: T): T { x }\nfn main(): int { id(1)(1) }",
            "expected type",
        ),
        (
            "fn id(T: type)(x: T): T { x }\nfn main(): int { id(Unknown)(1) }",
            "unknown type `Unknown`",
        ),
        (
            "fn id(T: type)(x: T): T { x }\nfn main(): int { id(int)(true) }",
            "expected `int`, found `bln`",
        ),
        (
            "fn bad(T: type)(ref n: T) {}\nfn main(): int { bad([])(null)\n0 }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "fn bad(T: type)(n: T): T { missing }\nfn main(): int { bad(int)(1) }",
            "undefined variable `missing`",
        ),
        (
            "type R[int]\nfn id(T: type)(x: T): T { x }\nfn main(): int { let R: int = 0\nid(R)(R[1])\n0 }",
            "cannot construct local variable `R`",
        ),
    ] {
        fs::write(&source, input).unwrap();
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {input}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }
    use std::fmt::Write as _;
    let mut chain = String::from("fn main(): int { step0(int)() }\n");
    for i in 0..65 {
        writeln!(chain, "fn step{i}(T: type)(): int {{ step{}(T)() }}", i + 1).unwrap();
    }
    chain.push_str("fn step65(T: type)(): int { 42 }\n");
    fs::write(&source, chain).unwrap();
    for compiler in [Path::new(env!("CARGO_BIN_EXE_brief")), &stage1] {
        let mut command = Command::new(compiler);
        if compiler != stage1 {
            command.arg("--emit-qbe");
        }
        assert_failure(
            command.arg(&source),
            None,
            "function instantiation depth limit",
        );
    }
    fs::remove_dir_all(&dir).expect("remove generic test directory");
}
