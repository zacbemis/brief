use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{
    assert_failure, assert_ok, build_eval_wrapper, build_stage1, run_both, run_both_files,
};

#[test]
fn parameterized_modules_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!(
        "brief_bootstrap_param_modules_{}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create parameterized-module test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("main.brf");
    let library = dir.join("library.brf");

    // Mirrors stage 0's nested, recursive, and cross-file instantiation tests.
    fs::write(
        &library,
        r#"
mod LibSecret { pub fn offset(): int { 2 } }
use LibSecret as S
mod Containers {
    pub mod Box(T: Any) {
        pub type Box[value: T]
        pub fn wrap(v: T): Box { Box[v] }
        pub fn unwrap_plus(b: Box): int { @convert(int, b.value) + S.offset() }
        pub fn same(U: type)(b: Box)(u: U): U { u }
    }
    pub mod IntBox = Box(int)
    pub mod Outer(T: Any) {
        pub mod Inner(U: Any) {
            pub type Inner[left: T, right: U]
            pub fn build(a: T, b: U): Inner { Inner[a, b] }
        }
    }
    pub mod Node(T: Any) {
        pub type Node[value: T, ref next: Node(T)]
        pub fn sum(ref node: Node): int {
            ref p: Node = node
            let n: int = 0
            for p.adr != null {
                n += @convert(int, p.value)
                p.adr = p.next.adr
            }
            n
        }
    }
}
"#,
    )
    .unwrap();
    fs::write(
        &source,
        r#"
mod MainSecret { pub fn offset(): int { 99 } }
use MainSecret as S
use Containers.IntBox
use Containers.Box as GenericBox
use Containers.Box(int) as SameBox
use Containers.Node(sht) as Link
fn id(T: type)(v: T): T { v }
fn main(): int {
    let box: IntBox = GenericBox(int).wrap(40)
    let copied: SameBox = id(Containers.Box(int))(box)
    if SameBox.unwrap_plus(copied) != 42 || S.offset() != 99 { ret 1 }
    let nested: Containers.Outer(int).Inner(lng) = Containers.Outer(int).Inner(lng).build(20, 22)
    let other: Containers.Outer(lng).Inner(int) = Containers.Outer(lng).Inner(int).build(12, 30)
    if nested.left + @convert(int, nested.right) != 42 || other.left + @convert(lng, other.right) != 42 { ret 2 }
    let last: Link = Containers.Node(sht)[22, null]
    let head: Containers.Node(sht) = Link[20, last]
    if @size(Containers.Node(sht)) != 16 || @size(ref Containers.Outer(int).Inner(lng)) != 8 { ret 3 }
    ref buffer: Containers.Box(int) = @stack(Containers.Box(int), 1)
    buffer = copied
    if @cast(Containers.Box(int), buffer.adr) != buffer.adr { ret 4 }
    if SameBox.same(lng)(buffer)(4294967296) != 4294967296 { ret 5 }
    Link.sum(head)
}
"#,
    )
    .unwrap();
    for inputs in [[&library, &source], [&source, &library]] {
        let sources = inputs.map(|p| p.as_path());
        for output in run_both_files(&dir, &stage1, &sources, &wrapper) {
            assert!(output.status.success(), "{}", output.status);
            assert_eq!(output.stdout, b"42\n");
        }
    }

    fs::write(
        &source,
        r#"
mod Heap(T: Any) {
    pub extern fn malloc(n: ulng): ref byt
    pub extern fn free(ref p: byt)
    pub fn alloc(init: T): ref T {
        ref raw: byt = malloc(@size(T))
        if raw.adr == null { ret null }
        ref slot: T = @cast(T, raw.adr)
        slot = init
        slot
    }
    pub fn release(ref slot: T) { free(@cast(byt, slot.adr)) }
}
mod A(T: Any) {
    pub type A[data: T]
    pub mod Other = B(T)
    use Other as Hidden
    pub fn read(ref v: Hidden): T { v.data }
}
mod B(T: Any) {
    pub type B[data: T]
    pub mod Other = A(T)
}
use A(int).Other.Other as SameA
fn main(): int {
    ref a: int = Heap(int).alloc(40)
    ref b: lng = Heap(lng).alloc(2)
    if a.adr == null || b.adr == null { ret 1 }
    let copy: B(int) = B(int)[a + @convert(int, b)]
    Heap(int).release(a)
    Heap(lng).release(b)
    SameA.read(copy)
}
"#,
    )
    .unwrap();
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }

    let cache = r#"
mod Box(T: Any) {
    type Box[value: T, T]
    pub fn make(v: T): Box { Box[v, v] }
    fn get(b: Box): T { b.1 }
    pub fn sum(a: Box, b: Box(lng)): int {
        @convert(int, a.value) + @convert(int, Box(lng).get(Box(lng)[b.value, b.1]))
    }
}
mod Same = Box(int)
fn main(): int {
    let a: Same = Box(int).make(18)
    let b: Box(lng) = Box(lng).make(24)
    Same.sum(a, b)
}
"#;
    fs::write(&source, cache).unwrap();
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }
    let emitted = assert_ok(Command::new(&stage1).arg("--emit-qbe").arg(&source));
    let il = String::from_utf8(emitted.stdout).unwrap();
    assert_eq!(
        il.lines().filter(|l| l.starts_with("type ")).count(),
        2,
        "{il}"
    );

    for (input, expected) in [
        (
            "mod Box(T: Any) { pub type Box[value: T] }\nfn main(): int { @convert(int, @size(Box(int, lng))) }",
            "wrong number of type arguments for module `Box`",
        ),
        (
            "mod Box(T: Any) { pub type Box[value: T] }\nfn main(): int { @convert(int, @size(Box)) }",
            "module requires type arguments",
        ),
        (
            "mod Box(T: Any, T: Any) {}\nfn main(): int { 0 }",
            "duplicate type parameter `T`",
        ),
        (
            "mod Box(T: Any) { pub type T[int] }\nfn main(): int { 0 }",
            "declaration conflicts with type parameter `T`",
        ),
        (
            "mod Box(T: Any) { type Box[value: T, T] }\nfn main(): int { Box(int)[0, 0].value }",
            "cannot construct type with private fields",
        ),
        (
            "mod Box(T: Any) { type Box[value: T, T]\npub fn make(v: T): Box { Box[v, v] } }\nfn main(): int { Box(int).make(1).value }",
            "private field `value`",
        ),
        (
            "mod Cycle(T: Any) { pub type Cycle[Cycle(T)] }\nfn main(): int { @convert(int, @size(Cycle(int))) }",
            "has infinite size",
        ),
        (
            "mod Node(T: Any) { pub type Node[ref leaf: T] }\nfn main(): int { @convert(int, @size(Node([]))) }",
            "cannot create reference to zero-sized type `[]`",
        ),
        (
            "mod W(T: Any) { pub type W[T] }\nmod N(T: Any) { pub type N[ref next: N(W(T))] }\nfn main(): int { @convert(int, @size(N(int))) }",
            "module instantiation depth limit",
        ),
    ] {
        fs::write(&source, input).unwrap();
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {input}");
        assert_failure(Command::new(&stage1).arg(&source), None, expected);
    }
    fs::remove_dir_all(&dir).expect("remove parameterized-module test directory");
}
