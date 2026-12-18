use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both_files};

#[test]
fn comparison_hash_contracts_and_bounds_match_stage_zero() {
    let dir =
        std::env::temp_dir().join(format!("brief_bootstrap_contracts_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create contract test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("main.brf");
    let library = dir.join("key.brf");

    fs::write(
        &library,
        r#"
mod Key: @Eq & @Ord & @Hash {
    type Key[code: int, ignored: int]
}
mod Wrapper(T: @Eq & @Ord & @Hash): @Eq & @Ord & @Hash {
    type Wrapper[value: T]
    fn @eq(a: Wrapper, b: Wrapper): bln { a.value == b.value }
    fn @ord(a: Wrapper, b: Wrapper): int {
        if a.value < b.value { -3 } else if a.value > b.value { 5 } else { 0 }
    }
    fn @hash(a: Wrapper): ulng { @hash(a.value) }
}
mod Use(K: @Hash) {
    fn matches(a: K, b: K): bln { a == b && @hash(a) == @hash(b) }
}
"#,
    )
    .unwrap();
    fs::write(
        &source,
        r#"
mod Key {
    fn @eq(a: Key, b: Key): bln { a.code == b.code }
    fn @ord(a: Key, b: Key): int {
        if a.code < b.code { -32 } else if a.code > b.code { 32 } else { 0 }
    }
    fn @hash(a: Key): ulng { @convert(ulng, a.code) }
    fn hash(a: Key): int { a.ignored }
}
fn early_eq(a: Key): bln { { ret true } == a }
fn early_ord(a: Key): bln { a >= { ret true } }
fn early_hash(): ulng { @hash({ ret 42 }) }
fn main(): int {
    let a: Key = Key[20, 1]
    let b: Key = Key[20, 2]
    let c: Key = Key[22, 0]
    if a != b || a == c || !(a < c && c > a && b <= a && b >= a) { ret 1 }
    if @hash(a) != @hash(b) || @hash(a) != @hash(@convert(ulng, 20)) || a.hash() != 1 { ret 2 }
    if !early_eq(a) || !early_ord(a) || early_hash() != 42 { ret 3 }
    let packed: Wrapper(Key) = Wrapper(Key)[a]
    let next: Wrapper(Key) = Wrapper(Key)[c]
    if !Use(Wrapper(Key)).matches(packed, Wrapper(Key)[b]) || !(next > packed) { ret 4 }
    let built: Wrapper(int) = Wrapper(int)[42]
    if !Use(int).matches(built.value, 42) || @hash(built) != @hash(@hash(42)) { ret 5 }
    a.code + c.code
}
"#,
    )
    .unwrap();
    for order in [
        [source.as_path(), library.as_path()],
        [library.as_path(), source.as_path()],
    ] {
        for output in run_both_files(&dir, &stage1, &order, &wrapper) {
            assert!(output.status.success(), "{}", output.status);
            assert_eq!(output.stdout, b"42\n");
        }
    }

    for (input, diagnostic) in [
        (
            "mod A: @Eq { type A[int] }\nfn main(): int { 0 }",
            "missing or invalid implementation of contract `@Eq`",
        ),
        (
            "mod A: @Hash { type A[int]\nfn @hash(a: A): ulng { 0 } }\nfn main(): int { 0 }",
            "`@Hash` requires `@Eq`",
        ),
        (
            "mod A: @Eq { type A[int]\nfn @eq(ref a: A, b: A): bln { true } }\nfn main(): int { 0 }",
            "missing or invalid implementation of contract `@Eq`",
        ),
        (
            "mod A: @Ord { type Other[int] }\nfn main(): int { 0 }",
            "contract requires a same-named record type for `@Ord`",
        ),
        (
            "mod A { type A[int]\nfn @eq(a: A, b: A): bln { true } }\nfn main(): int { 0 }",
            "contract function requires its module to declare `@Eq`",
        ),
        (
            "mod A: @Eq & @Eq { type A[int] }\nfn main(): int { 0 }",
            "duplicate contract `@Eq`",
        ),
        (
            "mod A: @Eq { type A[int]\npriv fn @eq(a: A, b: A): bln { true } }\nfn main(): int { 0 }",
            "contract functions cannot be `priv`",
        ),
        (
            "mod A: @Index(int) { type A[int] }\nfn main(): int { 0 }",
            "wrong number of type arguments for contract `@Index`",
        ),
        (
            "mod A: @Sequence([]) { type A[int] }\nfn main(): int { 0 }",
            "`@Sequence` cannot use zero-sized element type `[]`",
        ),
        (
            "mod A(T: @Ord & @Ord) {}\nfn main(): int { 0 }",
            "duplicate bound `@Ord`",
        ),
        (
            "mod A(T: @StrLiteral) {}\nfn main(): int { 0 }",
            "contract cannot bound a type parameter: `@StrLiteral`",
        ),
        (
            "mod A(T: @Hash) { fn value(): int { 0 } }\nfn main(): int { A(dbl).value() }",
            "type `dbl` does not satisfy `@Hash`",
        ),
        (
            "mod A(T: @Eq) { fn value(): int { 0 } }\nfn main(): int { A([]).value() }",
            "type `[]` does not satisfy `@Eq`",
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
    fs::remove_dir_all(&dir).expect("remove contract test directory");
}
