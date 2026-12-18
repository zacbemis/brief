use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn scalar_references_and_addresses_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_refs_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create reference test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("references.brf");

    // Adapt the scalar cases from tests/e2e/pointers.rs and builtins.rs.
    for input in [
        r#"
fn main(): int {
    let x: int = 10
    let y: int = 20
    let copied: int = x
    ref a: int = x
    ref b: int = a
    b += 5
    ref c: int = (x).adr
    (b).adr = y.adr
    (b) += 3
    bump(c)
    ref empty: int = null
    if empty.adr != null || (null) != empty.adr || copied != 10 { ret 1 }
    if a.adr != c.adr || b.adr == a.adr || a != 19 { ret 2 }
    a + b
}
fn bump(ref n: int) { n += 4 }
"#,
        r#"
fn pick(ref a: int, ref b: int, ref calls: int): ref int {
    calls += 1
    if a < b { ret a }
    b
}
fn forward(ref a: int, ref b: int, choose: bln): ref int {
    if choose { { a } } else if b > 0 { b } else { null }
}
fn main(): int {
    let a: int = 10
    let b: int = 23
    let calls: int = 0
    let copy: int = pick(a, b, calls)
    (pick(a, b, calls)) += 1
    pick(a, b, calls) = 18
    ref saved: int = (pick(a, b, calls))
    saved += 1
    ref selected: int = forward(a.adr, { b }, false)
    if copy != 10 || calls != 4 || selected.adr != b.adr { ret 1 }
    if @size(selected) != 4 || @size((selected)) != 4 || @align(selected.adr) != 8 { ret 2 }
    a + b
}
"#,
        r#"
fn empty(): ref int { null }
fn discard(ref r: int) { r }
fn only_call(ref calls: int): ref int {
    calls += 1
    ret null
}
fn main(): int {
    ref unused: int = empty()
    let calls: int = 0
    discard(unused)
    unused
    { unused }
    { only_call(calls) }
    if false { unused } else { empty() }
    if true { unused }
    for 0..3 { if true { unused } else { empty() } }
    if (if false { null } else { unused.adr }) != null || calls != 1 { ret 1 }
    let n: int = 0
    if !({ null } < n.adr && n.adr > (null)) { ret 2 }
    42
}
"#,
        r#"
fn main(): int {
    let x: int = 10
    let y: int = 20
    ref r: int = x
    r = { r.adr = y.adr
        18
    }
    r += { r.adr = x.adr
        4
    }
    if r.adr != x.adr || x != 18 { ret 1 }
    x + y
}
"#,
        r#"
fn recurse(ref value: sht, n: int): ref sht {
    if n == 0 { value } else { recurse(value, n - 1) }
}
fn done(ref a: sht): sht { a }
fn diverge(): int {
    ref r: int = if { ret 42 } { }
    r
}
fn main(): int {
    let s: sht = -32768
    ref a: sht = recurse(s, 3)
    let copy: sht = done(a)
    a += 32767
    let d: dbl = 2.5
    ref f: dbl = d
    f *= -2.0
    if f != -5.0 || s != -1 || copy != -32768 { ret 1 }
    diverge()
}
"#,
        r#"
fn main(): int {
    ref buf: int = @stack(int, 3)
    ref middle: int = buf.adr + 1
    ref last: int = middle.adr + 1
    buf = 10
    middle = 12
    last = 20
    ref cursor: int = last
    let neg: sht = -1
    let two: byt = 2
    cursor.adr += neg
    if cursor.adr != middle.adr || cursor != 12 { ret 1 }
    cursor.adr -= neg
    if cursor.adr != last.adr { ret 2 }
    cursor.adr -= two
    if cursor.adr != buf.adr || (last.adr + (-1)) != middle.adr { ret 3 }
    ref end: int = buf.adr + 3
    let total: int = 0
    for cursor.adr < end.adr {
        total += cursor
        cursor.adr += 1
    }
    if !(cursor.adr >= end.adr) || end.adr <= last.adr { ret 4 }
    total
}
"#,
        r#"
fn count(ref calls: int, n: ulng): ulng {
    calls += 1
    n
}
fn check(n: ulng): int {
    let calls: int = 0
    ref bytes: byt = @stack(byt, count(calls, n))
    if n == 0 { ret if bytes.adr == null && calls == 1 { 0 } else { 1 } }
    ref byte_last: byt = bytes.adr + (n - 1)
    bytes = 7
    byte_last = 11
    ref doubles: dbl = @stack(dbl, n)
    ref last: dbl = doubles.adr + (n - 1)
    doubles = 2.5
    last = 3.25
    if calls != 1 || bytes != 7 || byte_last != 11 || doubles != 2.5 || last != 3.25 { ret 2 }
    if @stack(int, 0) != null || @align(@stack(byt, 2147483632)) != 8 { ret 3 }
    if @size(ref byt) != 8 || @align(ref dbl) != 8 || @size(doubles) != 8 || @size(bytes) != 1 { ret 4 }
    if @size(@stack(int, count(calls, n))) != 8 || calls != 1 { ret 5 }
    42
}
fn main(): int { check(0) + check(3) }
"#,
        r#"
fn forward(ref n: int): ref int { n }
fn main(): int {
    let x: int = 21
    let y: int = 0
    ref r: int = @cast(int, @cast(byt, x.adr))
    r += 20
    r.adr = if r == 41 { @cast(int, y.adr) } else { null }
    forward(@cast(int, r.adr)) = 1
    if @cast(byt, { null }) != null || @cast(int, if false { null } else { null }) != null { ret 1 }
    if @cast(int, if false { null } else { x.adr }) != x.adr { ret 2 }
    if @size(@cast(int, null)) != 8 { ret 3 }
    x + y
}
"#,
    ] {
        fs::write(&source, input).expect("write reference case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{input}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{input}");
        }
    }

    for (body, diagnostic) in [
        (
            "ref r: int = 42\n0",
            "cannot create reference to temporary value",
        ),
        (
            "let x: lng = 42\nref r: int = x\n0",
            "expected `ref int`, found `ref lng`",
        ),
        (
            "ref r: [] = null\n0",
            "cannot create reference to zero-sized type",
        ),
        (
            "let x: [] = []\nx.adr\n0",
            "cannot take address of zero-sized type",
        ),
        ("(1 + 2).adr\n0", "cannot take address of temporary value"),
        (
            "let x: int = 0\nx.adr = null\n0",
            "cannot assign to address of non-reference `x`",
        ),
        (
            "let x: int = 0\nx.adr.adr\n0",
            "cannot access `.adr` on an address",
        ),
        ("give() = 1\n0", "invalid assignment target"),
        ("empty().adr = null\n0", "cannot rebind temporary reference"),
        (
            "ref r: int = null\nr.adr = r\n0",
            "expected `adr(int)`, found `int`",
        ),
        ("null == null\n0", "cannot infer type of `null`"),
        (
            "let x: int = 0\nx.adr + 1.5\n0",
            "address arithmetic requires integer offset",
        ),
        (
            "ref r: int = null\nr.adr += true\n0",
            "address arithmetic requires integer offset",
        ),
        (
            "let x: int = 0\nlet y: lng = 0\nif x.adr == y.adr { 1 } else { 0 }",
            "expected `adr(int)`, found `adr(lng)`",
        ),
        ("@cast(int, 42)\n0", "`@cast` requires an address"),
        (
            "@cast([], null)\n0",
            "cannot cast address to zero-sized type",
        ),
        (
            "@cast(ref int, null)\n0",
            "cannot cast address to reference type",
        ),
        ("@stack([], 1)\n0", "cannot stack-allocate zero-sized type"),
        (
            "@stack(ref int, 1)\n0",
            "cannot stack-allocate reference type",
        ),
        (
            "let n: int = 1\n@stack(byt, n)\n0",
            "expected `ulng`, found `int`",
        ),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\nfn give(): int {{ 42 }}\nfn empty(): ref int {{ null }}\n"))
            .expect("write invalid reference case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        fs::write(&source, "fn main(): int { @trap() }").expect("write trap baseline");
        let baseline = run_both(&dir, &stage1, &source, &wrapper)
            .map(|out| out.status.signal().expect("@trap must terminate by signal"));
        for input in [
            "fn main(): int { @stack(byt, 2147483632)\n0 }",
            "fn main(): int { @stack(byt, 2147483631 + 1)\n0 }",
            "fn allocate(n: ulng): bln { @stack(int, n) == null }\nfn main(): int { if allocate(18446744073709551615) { 1 } else { 0 } }",
        ] {
            fs::write(&source, input).expect("write stack overflow case");
            for (out, signal) in run_both(&dir, &stage1, &source, &wrapper)
                .into_iter()
                .zip(baseline)
            {
                assert_eq!(out.status.signal(), Some(signal), "{input}");
            }
        }
    }
    fs::remove_dir_all(&dir).expect("remove reference test directory");
}
