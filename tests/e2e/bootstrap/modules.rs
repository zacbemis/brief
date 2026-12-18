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
            "fn helper(p: Pair): int { p.x + p.y } // last line without a newline",
            "fn main(): int { helper(Pair[21, 21]) }\ntype Pair[x: int, y: int]",
            "",
        ),
        (
            r#"
mod Lib {
    mod Left {
        type Left[priv value: int]
        type Link[ref target: Right]
        fn make(value: int): Left { Left[value] }
        priv fn value(p: Left): int { p.value }
        mod Inner {
            fn read(p: Left): int { Left.value(p) }
        }
        fn odd(n: int): bln { if n == 0 { false } else { Right.even(n - 1) } }
    }
    mod Bias { fn amount(): int { 2 } }
}
"#,
            r#"
use Lib.Left as Chosen
mod Lib {
    use Bias as Offset
    mod Left {
        fn sum(p: Chosen): int { Inner.read(p) + Offset.amount() }
    }
    mod Right {
        type Right[value: int]
        fn even(n: int): bln { if n == 0 { true } else { Left.odd(n - 1) } }
        fn main(n: int): int { n }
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
mod A { fn value(): int { 20 } }
mod Shared {
    use A as Local
    fn first(): int { Local.value() }
}
"#,
            r#"
mod B { fn value(): int { 22 } }
mod Shared {
    use B as Local
    fn second(): int { Local.value() }
}
"#,
            "fn main(): int { Shared.first() + Shared.second() }",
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

    for (first, second, diagnostic) in [
        (
            "mod M { priv fn secret(): int { 42 } }",
            "fn main(): int { M.secret() }",
            "private item `secret`",
        ),
        (
            "mod M { priv mod Inner { fn value(): int { 42 } } }",
            "fn main(): int { M.Inner.value() }",
            "private item `Inner`",
        ),
        (
            "mod M { type M[priv v: int]\nfn new(): M { M[42] } }",
            "fn main(): int { M.new().v }",
            "private field `v`",
        ),
        (
            "mod M { type M[priv v: int] }",
            "fn main(): int { M[42]\n0 }",
            "cannot construct type with private field",
        ),
        (
            "mod M { priv type M[int] }",
            "fn main(): int { M[42]\n0 }",
            "private type `M`",
        ),
        (
            "mod M { fn a(): int { 42 } }\nuse M as Alias",
            "fn main(): int { Alias.a() }",
            "unknown module `Alias`",
        ),
        (
            "mod A { mod B { fn a(): int { 42 } } }\nmod M { use A.B }",
            "fn main(): int { M.B.a() }",
            "no item `B` in module",
        ),
        (
            "mod A { fn f(): int { 42 } }",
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
            "mod A { priv mod M {} }",
            "mod A { mod M {} }\nfn main(): int { 0 }",
            "conflicting visibility for module `M`",
        ),
        (
            "mod M { fn f(): int { 1 } }",
            "mod M { fn f(): int { 2 } }\nfn main(): int { 0 }",
            "duplicate function `f`",
        ),
        (
            "mod A { type T[int] }\nmod B { type T[int] }",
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
