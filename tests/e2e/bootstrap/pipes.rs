use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn dotted_calls_pipe_the_receiver_like_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_pipes_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create pipe test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("pipes.brf");

    // Match stage 0's owning-module lookup, lexical fallback, grouped calls,
    // and receiver rules without requiring collection contracts.
    for input in [
        r#"
mod Counter(T: Any) {
    pub type Counter[pub value: T]
    pub fn make(value: T): Counter { Counter[value] }
    pub fn count(value: Counter): T { value.value }
    pub fn add(ref value: Counter, amount: T) { value.value += amount }
    pub fn get(ref value: Counter): ref T { value.value }
    pub fn set(U: type)(ref value: Counter)(V: type)(data: U, unused: V): ref T {
        value.value = @convert(T, data)
        value.value
    }
}
mod C = Counter(int)
fn count(n: int): int { n + 100 }
fn main(): int {
    let Counter: C = C.make(39)
    Counter.add(1)
    if Counter.count() != 40 || 1.count() != 101 { ret 1 }
    Counter.get() += 1
    if Counter.set(lng)()(bln)(41, false) != 41 { ret 2 }
    if C.count(Counter) != 41 || Counter.count() != 41 { ret 3 }
    C.make(42).count()
}
"#,
        r#"
type Pair[int, int]
fn plus(n: int, tail: int): int { n + tail }
fn pack(p: Pair, n: int): int { p.0 * 10 + n }
fn bump(ref p: int, n: int) { p += n }
fn capture(ref calls: int): Pair {
    calls += 1
    Pair[40, 0]
}
fn main(): int {
    let p: Pair = Pair[4, 9]
    let got: int = p.pack({ p.0 = 99
        2
    })
    let a: int = 40
    let b: int = 7
    ref r: int = a
    r.bump({ r.adr = b.adr
        1
    })
    a.adr.bump(1)
    if got != 42 || a != 42 || b != 7 || p.0 != 99 { ret 1 }
    let calls: int = 0
    let size: ulng = @size(capture(calls).0.plus(2))
    if size != 4 || calls != 0 { ret 2 }
    let sum: int = (capture(calls).0.plus
        (2))
    if calls != 1 { ret 3 }
    sum
}
"#,
        r#"
fn main(): int { ({ ret 42 }).not_found(missing) }
"#,
        r#"
mod Cell {
    pub type Cell[pub const ref slot: int]
    pub fn get(ref c: Cell): ref int { c.slot }
    pub fn make(ref n: int): Cell { Cell[n] }
}
fn view(ref n: int): ref int { n }
fn empty(ref n: int): ref int { null }
fn main(): int {
    let n: int = 20
    let c: Cell = Cell.make(n)
    c.get().view() += 22
    n.empty()
    if n.empty().adr != null { ret 1 }
    c.get()
}
"#,
    ] {
        fs::write(&source, input).unwrap();
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{input}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{input}");
        }
    }

    for (input, diagnostic) in [
        (
            "fn main(): int { 1.missing() }",
            "no function for piped call to `missing`",
        ),
        (
            "fn take(): int { 0 }\nfn main(): int { 1.take() }",
            "wrong number of arguments to function `take`",
        ),
        (
            "fn take(T: type): int { 0 }\nfn main(): int { 1.take(int) }",
            "has no runtime parameter for a receiver",
        ),
        (
            "fn take(x: lng): int { 0 }\nfn main(): int { 1.take() }",
            "expected `lng`, found `int`",
        ),
        (
            "fn take(ref x: int): int { x }\nfn main(): int { 1.take() }",
            "cannot create reference to temporary value",
        ),
        (
            "type Record[const x: int]\nfn take(ref x: int): int { x }\nfn main(): int { let r: Record = Record[0]\nr.x.take() }",
            "cannot create reference to `const` field",
        ),
        (
            "mod R { pub type R[pub int]\nfn read(r: R): int { r.0 } }\nfn main(): int { R[1].read() }",
            "private item `read`",
        ),
        (
            "type R[int]\nfn take(ref r: R): int { r.0 }\nfn main(): int { R[1].take() }",
            "cannot create reference to temporary value",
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
    fs::remove_dir_all(&dir).expect("remove pipe test directory");
}
