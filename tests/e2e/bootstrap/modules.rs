use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both_files};

#[test]
fn modules_and_multiple_inputs_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_modules_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create module test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let a = dir.join("a.brf");
    let b = dir.join("b.brf");
    let c = dir.join("c.brf");

    for (first, second, third) in [
        (
            r#"
mod Bank {
    mod Secret {
        type Secret[count: int]
        pub fn new(): Secret { Secret[40] }
        pub fn get(self: Secret): int { self.count }
    }
    pub fn open(): Secret { Secret.new() }
    pub mod Alias = Secret
}
"#,
            "mod Point { pub type Point[x: int, y: int] }\nfn pass(c: Bank.Alias): Bank.Alias { c }",
            r#"
fn main(): int {
    let counter: Bank.Alias = pass(Bank.open())
    if @size(Bank.Alias) != 4 || @align(Bank.Alias) != 4 { ret 1 }
    let point: Point = Point[counter.get(), 2]
    point.x += point.y
    point.x
}
"#,
        ),
        (
            "type Root[answer: int]\nfn read(r: Root): int { r.answer }\nmod Api { pub type Pair[const ref first: int, int] }",
            "mod Lib { pub mod Export = Api\npub fn sum(p: Export.Pair): int { read(Root[p.first + p.1]) } }",
            "fn main(): int { let x: int = 20\nLib.sum(Lib.Export.Pair[x, 22]) }",
        ),
        (
            "fn helper(p: Pair): int { p.x + p.y } // last line without a newline",
            "fn main(): int { helper(Pair[21, 21]) }\ntype Pair[x: int, y: int]",
            "",
        ),
        (
            r#"
mod Lib {
    pub mod Left {
        type Left[value: int]
        pub type Link[ref target: Right]
        pub fn make(value: int): Left { Left[value] }
        fn value(p: Left): int { p.value }
        pub mod Inner {
            pub fn read(p: Left): int { Left.value(p) }
        }
        pub fn odd(n: int): bln { if n == 0 { false } else { Right.even(n - 1) } }
    }
    pub mod Bias { pub fn amount(): int { 2 } }
}
"#,
            r#"
use Lib.Left as Chosen
mod Lib {
    use Bias as Offset
    pub mod Left {
        pub fn sum(p: Chosen): int { Inner.read(p) + Offset.amount() }
    }
    pub mod Right {
        pub type Right[value: int]
        pub fn even(n: int): bln { if n == 0 { true } else { Left.odd(n - 1) } }
        pub fn main(n: int): int { n }
    }
}
"#,
            r#"
use Forward as Selected
use Lib.Right as Chosen
mod Forward = Later
mod Later = Lib.Left
mod Values = Lib.Right
type Wrap[value: lng]
fn main(): int {
    let n: Selected = Selected.make(40)
    let m: Chosen = @convert(Values, Chosen[1])
    ref value: Values = @stack(Lib.Right, 1)
    value = m
    let link: Selected.Link = Selected.Link[value]
    if link.target.value != 1 || !Values.even(6) || Lib.Right.main(1) != 1 { ret 1 }
    if @size(Lib.Right) != 4 || @size(ref Selected) != 8 || @align(Lib.Left.Link) != 8 { ret 2 }
    let Lib: Wrap = Wrap[0]
    if @size(Lib.value) != 8 { ret 3 }
    Selected.sum(n)
}
"#,
        ),
        (
            r#"
mod A { pub fn value(): int { 20 } }
mod Shared {
    use A as Local
    pub fn first(): int { Local.value() }
}
"#,
            r#"
mod B { pub fn value(): int { 22 } }
mod Shared {
    use B as Local
    pub fn second(): int { Local.value() }
}
"#,
            "fn main(): int { Shared.first() + Shared.second() }",
        ),
        (
            r#"
mod M {
    mod N { pub fn base(): int { 10 } }
    pub mod P = N
    pub mod Inner { pub fn left(): int { 12 } }
}
"#,
            r#"
mod M {
    pub mod Inner { pub fn right(): int { 20 } }
}
"#,
            "fn main(): int { M.P.base() + M.Inner.left() + M.Inner.right() }",
        ),
    ] {
        fs::write(&a, first).expect("write first module fragment");
        fs::write(&b, second).expect("write second module fragment");
        fs::write(&c, third).expect("write module client");
        // The entry point and dependency declarations can follow their uses.
        for order in [
            [a.as_path(), b.as_path(), c.as_path()],
            [c.as_path(), b.as_path(), a.as_path()],
        ] {
            for output in run_both_files(&dir, &stage1, &order, &wrapper) {
                assert!(output.status.success(), "{}", output.status);
                assert_eq!(output.stdout, b"42\n", "{first}\n{second}\n{third}");
            }
        }
    }

    let root = "`pub` has no effect at the top level";
    let misplaced = "`pub` is only allowed on module items";
    for (decl, diagnostic) in [
        ("pub fn f() {}", root),
        ("pub extern fn abs(x: int): int", root),
        ("pub mod M {}", root),
        ("mod A {}\npub mod B = A", root),
        ("pub type T[int]", root),
        ("type T[pub int]", misplaced),
        ("type T[pub x: int]", misplaced),
        ("type T[x: pub int]", misplaced),
        ("type T[const pub x: int]", misplaced),
        ("type T[ref pub x: int]", misplaced),
        ("mod A {}\npub use A", "remove `pub`"),
        ("pub pub fn f() {}", "duplicate `pub` modifier"),
        ("type T[pub pub int]", misplaced),
        ("pub let x: int = 1", "after `pub`"),
        ("mod M { pub use M }", "remove `pub`"),
        ("mod M { pub pub fn f() {} }", "duplicate `pub` modifier"),
        ("mod M { pub }", "after `pub`"),
        ("mod M { type T[pub pub int] }", misplaced),
        ("mod M { type T[pub x: int] }", misplaced),
        ("mod M { pub type T[pub const ref x: int] }", misplaced),
        ("mod M { type T[const pub int] }", misplaced),
        ("mod M { type T[ref pub int] }", misplaced),
        ("mod M { type T[const ref pub int] }", misplaced),
        ("fn f(pub x: int) {}", misplaced),
        ("fn f(x: pub int) {}", misplaced),
        ("fn f() { pub let x: int = 1 }", misplaced),
        ("fn f() { let x: pub int = 1 }", misplaced),
        (
            "mod Box(T: Any): @Eq { pub type Box[T]\nfn @eq(a: Box, b: Box): bln { true } }",
            "contract functions must be `pub`",
        ),
    ] {
        fs::write(&a, format!("{decl}\nfn main(): int {{ 0 }}")).unwrap();
        for compiler in [Path::new(env!("CARGO_BIN_EXE_brief")), &stage1] {
            assert_failure(
                Command::new(compiler).arg("--emit-qbe").arg(&a),
                None,
                diagnostic,
            );
        }
    }

    for (first, second, diagnostic) in [
        (
            "fn priv() {}",
            "fn main(): int { 0 }",
            "expected function name",
        ),
        (
            "mod M { priv fn f() {} }",
            "fn main(): int { 0 }",
            "expected module item",
        ),
        (
            "mod M { type T[priv x: int] }",
            "fn main(): int { 0 }",
            "expected a type",
        ),
        (
            "",
            "fn main(): int { let priv: int = 42\npriv }",
            "expected variable name",
        ),
        (
            "mod M { extern fn abs(x: int): int }",
            "fn main(): int { M.abs(-42) }",
            "private item `abs`",
        ),
        (
            "mod A {}\nmod M { mod Hidden = A }",
            "use M.Hidden\nfn main(): int { 0 }",
            "private item `Hidden`",
        ),
        (
            "mod M { type M[int]\npub fn new(): M { M[42] } }",
            "fn main(): int { M[1, 2]\n0 }",
            "cannot construct type with private fields",
        ),
        (
            "mod M { type M[count: int]\npub fn new(): M { M[42] } }",
            "fn main(): int { let m: M = M.new()\nm.count += 1\n0 }",
            "private field `count`",
        ),
        (
            "mod M { type M[int]\npub fn new(): M { M[42] } }",
            "fn main(): int { M.new().0 }",
            "private field",
        ),
        (
            "mod M { fn secret(): int { 42 } }",
            "fn main(): int { M.secret() }",
            "private item `secret`",
        ),
        ("fn main(): int { 0 }", "pub", "after `pub`"),
        (
            "mod M { mod N(T: Any) { pub fn f(): int { 0 } } }",
            "fn main(): int { M.N(int).f() }",
            "private item `N`",
        ),
        (
            "mod M { mod Inner { type Inner[x: int] } }",
            "fn main(): int { @convert(int, @size(M.Inner)) }",
            "private item `Inner`",
        ),
        (
            "mod M { mod Inner { type Inner[x: int] }\nfn read(i: Inner): int { i.x } }",
            "fn main(): int { 0 }",
            "private field `x`",
        ),
        (
            "mod M { type M[v: int]\npub fn new(): M { M[42] } }",
            "fn main(): int { M.new().v }",
            "private field `v`",
        ),
        (
            "mod M { type M[v: int]\npub fn new(): M { M[42] } }",
            "fn main(): int { let m: M = M.new()\nm.v = 1\n0 }",
            "private field `v`",
        ),
        (
            "mod M { type M[v: int] }",
            "fn main(): int { M[42]\n0 }",
            "cannot construct type with private fields",
        ),
        (
            "mod Token { type Token[] }",
            "fn main(): int { Token[]\n0 }",
            "cannot construct type with private fields",
        ),
        (
            "mod M { type Secret[x: int]\npub fn make(): Secret { Secret[1] } }",
            "fn main(): int { let s: M.Secret = M.make()\n0 }",
            "private item `Secret`",
        ),
        (
            "mod M { type Secret[x: int]\npub fn make(): Secret { Secret[1] } }",
            "fn main(): int { M.make().x }",
            "private field `x`",
        ),
        (
            "mod M { pub fn a(): int { 42 } }\nuse M as Alias",
            "fn main(): int { Alias.a() }",
            "unknown module `Alias`",
        ),
        (
            "mod A { pub mod B { pub fn a(): int { 42 } } }\nmod M { use A.B }",
            "fn main(): int { M.B.a() }",
            "no item `B` in module",
        ),
        (
            "mod A { pub fn f(): int { 42 } }",
            "use A.f\nfn main(): int { 0 }",
            "`use` and module aliases only bind modules",
        ),
        (
            "mod M {}",
            "mod A = B\nmod B = A\nfn main(): int { 0 }",
            "cyclic module alias",
        ),
        (
            "mod M {}",
            "mod A {}\nmod A {}\nfn main(): int { 0 }",
            "duplicate module `A`",
        ),
        (
            "mod A { mod M {} }",
            "mod A { pub mod M {} }\nfn main(): int { 0 }",
            "conflicting visibility for module `M`",
        ),
        (
            "mod M { pub fn f(): int { 1 } }",
            "mod M { pub fn f(): int { 2 } }\nfn main(): int { 0 }",
            "duplicate function `f`",
        ),
        (
            "mod A { pub type T[int] }\nmod B { pub type T[int] }",
            "fn main(): int { let a: A.T = B.T[1]\n0 }",
            "expected `A.T`, found `B.T`",
        ),
    ] {
        fs::write(&a, first).expect("write module dependency");
        fs::write(&b, second).expect("write invalid module case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .args([&a, &b])
            .output()
            .expect("run stage 0");
        assert!(
            !stage0.status.success(),
            "stage 0 accepted {first}\n{second}"
        );
        assert_failure(Command::new(&stage1).args([&a, &b]), None, diagnostic);
    }

    fs::write(&a, "fn main(): int { 42 } // no newline").unwrap();
    fs::write(&b, "\nfn broken(): int {\n    missing\n}").unwrap();
    assert_failure(
        Command::new(&stage1).args([&a, &b]),
        Some(&b),
        ":3:5: error: undefined variable `missing`",
    );
    // These would form a valid character literal if input boundaries leaked.
    fs::write(&b, "fn broken(): chr { '").unwrap();
    fs::write(&c, "a' }").unwrap();
    let output = Command::new(&stage1).args([&a, &b, &c]).output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).starts_with(&format!("{}:1:", b.display())));

    fs::create_dir(dir.join("sub")).unwrap();
    let duplicate = dir.join("sub/../a.brf");
    assert_failure(
        Command::new(&stage1).args([&a, &duplicate]),
        None,
        "duplicate input file",
    );
    fs::remove_dir_all(&dir).expect("remove module test directory");
}
