use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn records_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_records_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create record test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("records.brf");

    // Adapted from stage 0's structs, pointers, and builtins tests.
    for input in [
        r#"
fn make(): Pair {
    Pair[
        50
        -8
    ]
}
fn sum(p: Pair): int { p.a + p.b }
fn main(): int { sum(make()) }
type Pair[a: int, b: int]
"#,
        r#"
type Point[x: int, y: int]
type Rect[tl: Point, br: Point]
fn take_two(a: Point, b: Point): int { a.x * 10 + b.x }
fn churn(p: Point): Point {
    p.x *= 2
    p
}
fn main(): int {
    let p: Point = Point[3, 7]
    p = Point[p.y, p.x]
    p = p
    let alias1: int = take_two(p, { p.x = 2
        p
    })
    let r: Rect = Rect[Point[1, 2], Point[4, 5]]
    r = Rect[r.br, r.tl]
    r.tl = r.tl
    let alias2: int = take_two(r.tl, { r.tl.x = 6
        r.tl
    })
    let copy: Point = churn(r.tl)
    if alias1 != 72 || alias2 != 46 || r.tl.x != 6 || copy.x != 12 || r.br.x != 1 { ret 1 }
    let result: Point = if alias1 > alias2 { Point[20, 22] } else { r.tl }
    result.x + result.y
}
"#,
        r#"
type Tiny[byt, byt, byt]
type Mixed[tag: byt, amount: dbl]
type Large[t: Tiny, mid: Mixed, payload: lng, tail: flt]
fn tiny(v: Tiny): Tiny { v }
fn mixed(v: Mixed): Mixed { v }
fn large(v: Large): Large { v }
fn main(): int {
    let a: Tiny = tiny(Tiny[1, 2, 3])
    let b: Mixed = mixed(Mixed[9, 2.5])
    let c: Large = large(Large[a, b, 42, 1.5])
    if @size(Tiny) != 3 || @align(Tiny) != 1 || @size(Mixed) != 16 || @size(Large) != 40 { ret 1 }
    if @align(Large) != 8 || @size(c.mid) != 16 || c.t.0 != 1 || c.t.1 != 2 || c.t.2 != 3 { ret 2 }
    if c.mid.tag != 9 || c.mid.amount != 2.5 || c.tail != 1.5 { ret 3 }
    @convert(int, c.payload)
}
"#,
        r#"
type Empty[]
type Wrap[Empty, [], Empty]
type Layer[Wrap, Box]
type Box[int, const sht]
fn nothing(ref calls: int): Empty {
    calls += 1
    Empty[]
}
fn test(unit: Wrap, n: int): Box { Box[n, -1] }
fn main(): int {
    let hits: int = 0
    let zero: Wrap = Wrap[nothing(hits), [], nothing(hits)]
    let layer: Layer = Layer[zero, test(zero, 1)]
    layer.1.0 += 41
    if hits != 2 || @size(Empty) != 0 || @align(Wrap) != 1 || @size(layer) != 8 { ret 1 }
    let u: Empty = layer.0.2
    if layer.1.1 != -1 || @size(u) != 0 { ret 2 }
    layer.1.0
}
"#,
        r#"
type Node[value: int, ref next: Node]
type Holder[const ref node: Node]
fn visit(ref node: Node): int {
    node.value += 1
    node.value
}
fn view(ref n: Node): ref Node { n }
fn holder(ref n: Node): Holder { Holder[n] }
fn main(): int {
    let tail: Node = Node[19, null]
    let head: Node = Node[20, tail]
    let saved: Node = head
    let h: Holder = holder(head)
    h.node.next.value += 1
    view(head).value += 1
    holder(head).node.value += 1
    let ref_ok: bln = saved.next.adr == head.next.adr
    let n: int = visit(head.next)
    head.next.adr = null
    if !ref_ok || saved.value != 20 || head.value != 22 || head.next.adr != null || n != 21 { ret 1 }
    ref nil: Node = null
    let null_holder: Holder = Holder[nil]
    null_holder.node
    { null_holder.node }
    if true { null_holder.node }
    tail.value * 2
}
"#,
        r#"
type Item[flag: byt, val: lng]
fn main(): int {
    ref a: Item = @stack(Item, 2)
    ref b: Item = a.adr + 1
    a = Item[3, 20]
    b = Item[4, 22]
    ref last_value: lng = b.val.adr
    ref round: Item = @cast(Item, @cast(byt, a.adr))
    if @size(Item) != 16 || @align(Item) != 8 || @size(@stack(Item, 0)) != 8 { ret 1 }
    if round.adr != a.adr || last_value != 22 { ret 2 }
    @convert(int, a.val + b.val)
}
"#,
        r#"
type Pair[int, int]
type Deep[Pair, Pair]
type Outer[Deep]
type Empty[]
fn fib(n: int): Pair {
    if n == 0 { Pair[0, 1] } else {
        let p: Pair = fib(n - 1)
        Pair[p.1, p.0 + p.1]
    }
}
fn first(ref p: Pair): ref int { p.0 }
fn side(ref n: int, e: Empty): Empty { n += 11
    e
}
fn diverges(): int {
    let p: Pair = Pair[{ ret 10 }, @trap()]
    p.0
}
fn main(): int {
    let p: Pair = fib(6)
    let nested: Outer = Outer[Deep[p, Pair[1, 5]]]
    let sum: int = 0
    for i: int in nested.0.1.0..nested.0.1.1 { sum += i }
    let calls: int = 0
    let e: Empty = side(calls, Empty[])
    first(p) += 1
    if p.0 != 9 || nested.0.0.0 != 8 || @size(e) != 0 { ret 1 }
    let chosen: int = (if sum == 10 { nested.0.0 } else { p }).1
    chosen + sum + calls + diverges() - 2
}
"#,
        r#"
type Triple[lng, lng, lng]
fn main(): int {
    ref buf: lng = @stack(lng, 4)
    ref src: Triple = @cast(Triple, buf.adr)
    ref dst: Triple = @cast(Triple, buf.adr + 1)
    src = Triple[10, 12, 20]
    dst = src
    if src.0 != 10 || src.1 != 10 || src.2 != 12 { ret 1 }
    @convert(int, dst.0 + dst.1 + dst.2)
}
"#,
    ] {
        fs::write(&source, input).expect("write record case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{input}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{input}");
        }
    }

    for (input, diagnostic) in [
        (
            "type Node[tail: Node]\nfn main(): int { 0 }",
            "has infinite size",
        ),
        (
            "type A[B]\ntype B[A]\nfn main(): int { 0 }",
            "has infinite size",
        ),
        (
            "type A[Unknown]\nfn main(): int { 0 }",
            "unknown type `Unknown`",
        ),
        (
            "type A[ref E]\ntype E[]\nfn main(): int { 0 }",
            "cannot create reference to zero-sized type `E`",
        ),
        (
            "type A[x: int, x: sht]\nfn main(): int { 0 }",
            "duplicate field `x`",
        ),
        (
            "type A[adr: int]\nfn main(): int { 0 }",
            "reserved field name `adr`",
        ),
        (
            "type A[int]\nfn main(): int { A[]\n0 }",
            "wrong number of fields",
        ),
        (
            "type A[int]\nfn main(): int { A[true]\n0 }",
            "expected `int`, found `bln`",
        ),
        ("type A[x: int]\nfn main(): int { A[0].y }", "no field `y`"),
        (
            "type A[x: int]\nfn main(): int { A[0].0 }",
            "access named field by its name",
        ),
        (
            "type A[int]\nfn main(): int { A[0].1 }",
            "positional field index out of range",
        ),
        (
            "type A[x: int]\nfn main(): int { A[0].x = 9\n0 }",
            "invalid assignment target",
        ),
        (
            "type A[int]\ntype B[int]\nfn main(): int { let a: A = B[0]\n0 }",
            "expected `A`, found `B`",
        ),
        (
            "type A[int]\nfn main(): int { A[0] == A[0]\n0 }",
            "cannot compare values of type `A`",
        ),
        (
            "type A[const x: int]\nfn main(): int { let a: A = A[0]\na.x = 1\n0 }",
            "cannot modify `const` field",
        ),
        (
            "type A[const x: int]\nfn main(): int { let a: A = A[0]\nref b: int = a.x\n0 }",
            "cannot create reference to `const` field",
        ),
        (
            "type A[const x: int]\ntype B[const a: A]\nfn main(): int { let b: B = B[A[0]]\nb.a.x += 1\n0 }",
            "cannot modify `const` field",
        ),
        (
            "type A[const ref x: int]\nfn main(): int { let a: A = A[null]\na.x.adr = null\n0 }",
            "cannot modify `const` field",
        ),
    ] {
        fs::write(&source, input).expect("write invalid record case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {input}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }
    fs::remove_dir_all(&dir).expect("remove record test directory");
}
