use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::{ARR_SOURCE, MEMORY_SOURCE, REPO_ROOT, VEC_SOURCE};

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both, run_both_files};

#[test]
fn index_contract_reads_and_places_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_indexing_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create indexing test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("index.brf");

    let fixture = r#"
mod Record: @Index(ulng, int) {
    pub type Record[pub int, pub value: int]
    pub fn @index(r: Record, key: ulng): int { r.value + @convert(int, key) }
}
mod Narrow: @Index(byt, int) {
    pub type Narrow[pub value: int]
    pub fn @index(n: Narrow, key: byt): int { n.value + @convert(int, key) }
}
fn make(): Record { Record[1, 40] }
fn main(): int {
    let r: Record = make()
    r.0 = 7
    let copied: int = r.({ r.value = 99
        2
    })
    if r.0 != 7 || copied != 42 || r.1 != 100 || make().(2) != 42 { ret 1 }
    let n: Narrow = Narrow[-213]
    if @size(n.255) != 4 { ret 2 }
    n.255
}
"#;
    fs::write(&source, fixture).unwrap();
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }

    // Compile the real standard modules explicitly, without list literals or
    // auto-loading. This exercises all three library index implementations.
    fs::write(
        &source,
        r#"
use std.Arr
use std.Vec
use std.Map
mod Key: @Eq & @Hash {
    pub type Key[pub n: int]
    pub fn @eq(a: Key, b: Key): bln { a.n == b.n }
    pub fn @hash(a: Key): ulng { @convert(ulng, a.n) }
}
type Holder[const values: Arr(int)]
fn pick(ref v: Vec(int), ref hits: int): ref Vec(int) {
    hits += 1
    v
}
fn early(ref a: Arr(int)): int { a.({ ret 42 }) = 0 }
fn main(): int {
    ref mem: int = @stack(int, 3)
    let h: Holder = Holder[Arr(int).from(mem, 3)]
    let i: ulng = 1
    h.values.0 = 2
    h.values.(i) = 18
    let plain: Arr(int) = h.values
    plain.adr.(i + 1) = 20
    h.values.(i) += 2
    ref x: int = h.values.(i)
    if x != 20 || x.adr != h.values.1.adr || early(plain) != 42 { ret 1 }
    let v: Vec(int) = Vec(int).new()
    v.add(h.values.2)
    let hits: int = 0
    pick(v, hits).(0) += 2
    if @size(pick(v, hits).(0)) != 4 || hits != 1 { ret 2 }
    let map: Map(Key, int) = Map(Key, int).new()
    map.add(Key[1], x)
    map.(Key[1]) += v.0
    let total: int = map.(Key[1])
    map.free()
    v.free()
    total
}
"#,
    )
    .unwrap();
    let hash = Path::new(REPO_ROOT).join("std/collections/hash.brf");
    let inputs = [
        &source,
        Path::new(ARR_SOURCE),
        Path::new(VEC_SOURCE),
        Path::new(MEMORY_SOURCE),
        &hash,
    ];
    for output in run_both_files(&dir, &stage1, &inputs, &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }

    let fixture = r#"
mod Value: @Index(byt, int) {
    pub type Value[pub stored: int]
    pub fn @index(v: Value, index: byt): int { v.stored }
}
mod Slot: @Index(ulng, int) {
    pub type Slot[pub stored: int]
    pub fn @index(ref s: Slot, index: ulng): ref int { s.stored }
}
"#;
    for (body, diagnostic) in [
        ("1.(0)", "does not implement `@Index`"),
        ("Value[1].256", "integer literal does not fit in `byt`"),
        ("Value[1].(true)", "expected `byt`, found `bln`"),
        ("Value[1].(0) = 2\n0", "invalid assignment target"),
        ("Slot[1].(0)", "cannot create reference to temporary value"),
        (
            "let s: Slot = Slot[1]\ns.(0).adr = null\n0",
            "cannot rebind temporary reference",
        ),
    ] {
        fs::write(&source, format!("{fixture}\nfn main(): int {{ {body} }}\n")).unwrap();
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }
    fs::remove_dir_all(&dir).expect("remove indexing test directory");
}
