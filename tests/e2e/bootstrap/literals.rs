use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::{ARR_SOURCE, REPO_ROOT, STR_SOURCE};

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both_files};

#[test]
fn string_and_list_literals_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_literals_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create literal test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("literals.brf");

    // Strings follow stage 0's @StrLiteral contract, escapes, and interning:
    // equal literals share one static buffer.
    let str_source = dir.join("strings.brf");
    fs::write(
        &str_source,
        r#"
use std.Str
type Tag[const label: Str]
fn greet(): Str { "hello" }
fn pick(flag: bln): Str { if flag { "hello" } else { "hello" } }
fn main(): int {
    let a: Str = "hello"
    let b: Str = "hello"
    let built: Tag = Tag["ok"]
    let escaped: Str = "A\t\u{1F680}\x42\\\""
    let empty: Str = ""
    if a.data.adr != b.data.adr || greet().data.adr != a.data.adr || pick(true).data.adr != a.data.adr { ret 1 }
    if a.length != 5 || a != "hello" || !(a > "a" && a < "z") { ret 2 }
    if escaped.length != 9 || escaped.(0) != 'A' || escaped.(1) != '\t' { ret 3 }
    if escaped.(2) != '\u{1F680}' || escaped.(3) != 'B' || escaped.(4) != '\\' || escaped.(5) != '"' { ret 4 }
    if empty.length != 0 || !built.label.eq("ok") { ret 5 }
    if a.(1) != 'e' { ret 6 }
    42
}
"#,
    )
    .unwrap();
    for output in run_both_files(
        &dir,
        &stage1,
        &[&str_source, Path::new(STR_SOURCE)],
        &wrapper,
    ) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }

    // Lists follow @Sequence: custom modules, empty lists, nested element
    // types, positional indexing, and left-to-right element evaluation.
    let list_source = dir.join("lists.brf");
    fs::write(
        &list_source,
        r#"
use std.Arr
mod Buf: @Sequence(int) & @Index(ulng, int) {
    pub type Buf[pub ref data: int, pub len: ulng]
    pub fn @sequence(ref data: int, length: ulng): Buf { Buf[data, length] }
    pub fn @index(self: Buf, i: ulng): ref int { self.data.adr + i }
}
mod Rows: @Sequence(Buf) & @Index(ulng, Buf) {
    pub type Rows[pub ref data: Buf, pub len: ulng]
    pub fn @sequence(ref data: Buf, length: ulng): Rows { Rows[data, length] }
    pub fn @index(self: Rows, i: ulng): ref Buf { self.data.adr + i }
}
fn sum(b: Buf): int {
    let n: int = 0
    for i: ulng in 0..b.len { n += b.(i) }
    n
}
fn total(r: Rows): int {
    let n: int = 0
    for i: ulng in 0..r.len { n += sum(r.(i)) }
    n
}
fn main(): int {
    let b: Buf = [10, 12, 20]
    let e: Buf = []
    let side: int = 0
    let c: Buf = [
        { side += 1
            1 },
        2,
        { side += 39
            3 },
    ]
    b.(1) += b.(0)
    if sum(b) != 52 || e.len != 0 || c.len != 3 || side != 40 || sum(c) != 6 { ret 1 }
    let rows: Rows = [b, e, c]
    let arr: Arr(int) = [40, 2]
    let first: int = arr.0
    if rows.len != 3 || total(rows) != 58 || first != 40 { ret 2 }
    rows.(0).(2) += 2
    if sum(b) != 54 { ret 3 }
    if first != 40 { ret 4 }
    42
}
"#,
    )
    .unwrap();
    for output in run_both_files(
        &dir,
        &stage1,
        &[&list_source, Path::new(ARR_SOURCE)],
        &wrapper,
    ) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }

    let pair_fixture = "type Pair[x: int, y: int]\n";
    for (body, diagnostic) in [
        (
            "let x: int = \"hi\"\n0",
            "type `int` cannot be constructed from a string literal",
        ),
        (
            "let x: int = [1]\n0",
            "type `int` cannot be constructed from a list literal",
        ),
        ("let x: Pair = []\n0", "expected `Pair`, found `[]`"),
        ("\"hi\"\n0", "cannot infer type for string literal"),
        ("[1]\n0", "cannot infer type for list literal"),
        ("\"unterminated\n0", "unterminated string literal"),
        ("\"bad\\q\"\n0", "invalid character escape"),
    ] {
        fs::write(
            &source,
            format!("{pair_fixture}fn main(): int {{\n{body}\n}}\n"),
        )
        .unwrap();
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    // Contract-free targets cannot construct literals even with a hint.
    fs::write(
        &source,
        "type Pair[x: int]\nfn main(): int { let b: Pair = [1]\n0 }\n",
    )
    .unwrap();
    let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--emit-qbe")
        .arg(&source)
        .output()
        .expect("run stage 0");
    assert!(!stage0.status.success());
    assert_failure(
        Command::new(&stage1).arg(&source),
        None,
        "type `Pair` cannot be constructed from a list literal",
    );

    // One module instance for both comparisons keeps repeated literals cheap.
    fs::write(&source, "use std.Str\nfn same(s: Str): bln { s == \"ab\" }\nfn main(): int { if same(\"ab\") { 42 } else { 1 } }\n")
        .unwrap();
    for output in run_both_files(&dir, &stage1, &[&source, Path::new(STR_SOURCE)], &wrapper) {
        assert!(output.status.success(), "{}", output.status);
        assert_eq!(output.stdout, b"42\n");
    }
    fs::remove_dir_all(&dir).expect("remove literal test directory");
}
