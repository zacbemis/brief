use crate::harness::compile_source_and_run;

#[test]
fn modules_basic_nested_lookup_and_cross_module_recursion() {
    assert_eq!(
        compile_source_and_run(
            "modules_core",
            "\
type Tag [
    v: int
]

fn level(): int { 1000 }

mod Point {
    type t [
        x: int
        y: int
    ]

    fn new(x: int, y: int): t {
        t[x, y]
    }

    fn sum(ref p: t): int {
        p.x + p.y
    }

    fn pick(ref a: t, ref b: t): ref t {
        if sum(a) >= sum(b) {
            a
        } else {
            b
        }
    }
}

mod Size {
    type t [
        w: int
        h: int
    ]

    fn new(w: int, h: int): t {
        t[w, h]
    }

    fn area(s: t): int {
        s.w * s.h
    }
}

// Forward declarations & mutual recursion across modules (functions and `ref` structs).
mod Even {
    type Node [
        v: int
        ref next: Odd.Node
    ]

    fn is_even(n: int): bln {
        if n == 0 { true } else { Odd.is_odd(n - 1) }
    }
}

mod Odd {
    type Node [
        v: int
        ref next: Even.Node
    ]

    fn is_odd(n: int): bln {
        if n == 0 { false } else { Even.is_even(n - 1) }
    }
}

// Nested modules and lexical lookup order:
// 1. Local/param > 2. Current module > 3. Enclosing modules (inner -> outer) > 4. Top-level.
mod Outer {
    type Tag [
        v: int
        extra: int
    ]

    fn level(): int { 100 }

    mod Sibling {
        fn value(): int { 7 }
    }

    mod Mid {
        fn level(): int { 10 }

        mod Inner {
            fn own(): int { 1 }

            fn resolve_order(param_val: int): int {
                // `own()` -> Inner (1); `level()` -> Mid (10); `Tag` -> Outer.Tag;
                // `Sibling.value()` -> walks up to Outer.Sibling (7); `Size.area` -> top-level.
                let t: Tag = Tag[2, 3]
                let s: Size.t = Size.new(2, 4)
                param_val + own() + level() + t.v + t.extra + Sibling.value() + Size.area(s)
            }

            fn main(x: int): int {
                x * 2
            }
        }

        fn from_mid(): int {
            level() + Outer.level() + Inner.own()
        }
    }
}

fn main(): int {
    // Base example: `Point.new`, `Point.t`, `Point.sum`, plus qualified struct construction & postfix access.
    let p: Point.t = Point.new(10, 20)
    if Point.sum(p) != 30 { ret 1 }

    let q: Point.t = Point.t[3, 4]
    if Point.t[5, 6].y != 6 || Point.new(8, 9).x != 8 { ret 2 }

    // Qualified call returning `ref` used as direct assignment and field assignment target.
    Point.pick(p, q).x += 5
    if p.x != 15 || Point.sum(p) != 35 { ret 3 }
    Point.pick(p, q) = Point.t[1, 2]
    if p.x != 1 || p.y != 2 { ret 4 }

    // Identical names (`t`, `new`) in separate modules coexist cleanly.
    let sz: Size.t = Size.new(6, 7)
    if Size.area(sz) != 42 { ret 5 }

    // Cross-module mutual recursion (functions & ref structs).
    if !Even.is_even(10) || Even.is_even(7) || !Odd.is_odd(9) || Odd.is_odd(4) { ret 6 }
    let o_node: Odd.Node = Odd.Node[2, null]
    let e_node: Even.Node = Even.Node[1, o_node]
    if e_node.v + e_node.next.v != 3 { ret 7 }

    // Lexical lookup order & nested `fn main` inside a module.
    // 5 + 1 + 10 + 2 + 3 + 7 + 8 = 36
    if Outer.Mid.Inner.resolve_order(5) != 36 { ret 8 }
    // 10 + 100 + 1 = 111
    if Outer.Mid.from_mid() != 111 { ret 9 }
    if Outer.Mid.Inner.main(21) != 42 { ret 10 }
    let top_tag: Tag = Tag[level()]
    if top_tag.v != 1000 { ret 11 }

    // Local variable shadows module name for value/field access while type annotation still sees module.
    let Point: Point.t = Point.new(11, 22)
    let shadow_sum: int = Point.x + Point.y
    if shadow_sum != 33 { ret 12 }

    // Anonymous range loop using qualified bounds.
    let count: int = 0
    for 0..Point.x {
        count += 1
    }
    if count != 11 { ret 13 }

    0
}
"
        ),
        0
    );
}

#[test]
fn modules_symbol_mangling_isolation_and_extern_ffi() {
    assert_eq!(
        compile_source_and_run(
            "modules_mangle_and_ffi",
            "\
// Verify injective mangling across underscore/module boundary combinations.
type A_B_t [ v: int ]
fn A_B_c(): int { 1 }

mod A_B {
    type t [ v: int ]
    fn c(): int { 2 }
}

mod A {
    type B_t [ v: int ]
    fn B_c(): int { 4 }

    mod B {
        type t [ v: int ]
        fn c(): int { 8 }
    }
}

// Nested module shadowing its own enclosing module name.
mod Same {
    fn outer_only(): int { 10 }
    mod Same {
        fn inner(): int { 20 }
        fn check(): int { outer_only() + inner() + Same.inner() }
    }
}

// `extern fn` inside modules links directly to unmangled C symbols;
// duplicate raw C externs in separate modules and Brief functions with the same name coexist.
mod LibC {
    extern fn malloc(size: ulng): ref byt
    extern fn free(ref memory: byt)
    extern fn memset(ref dst: byt, c: int, n: ulng): ref byt
    extern fn memchr(ref s: byt, c: int, n: ulng): ref byt
    extern fn memcpy(ref dst: Vec2.t, ref src: Vec2.t, n: ulng): ref Vec2.t
    extern fn abs(n: int): int
    extern fn htons(hostshort: usht): usht
    extern fn ntohs(netshort: usht): usht
}

mod AltC {
    extern fn abs(n: int): int
}

mod BriefMath {
    fn abs(n: int): int { n * 3 }
}

mod Vec2 {
    type t [
        x: int
        y: int
    ]
}

fn main(): int {
    // 1. All 4 function & 4 struct mangling variants remain distinct.
    let s1: A_B_t = A_B_t[10]
    let s2: A_B.t = A_B.t[20]
    let s3: A.B_t = A.B_t[30]
    let s4: A.B.t = A.B.t[40]
    if s1.v + s2.v + s3.v + s4.v != 100 { ret 1 }
    if A_B_c() + A_B.c() + A.B_c() + A.B.c() != 15 { ret 2 }

    // 2. Self-named nested module `Same.Same`.
    if Same.Same.check() != 50 { ret 3 }

    // 3. Raw C FFI calls via `LibC.*` and `AltC.*` alongside `BriefMath.abs`.
    ref mem: byt = LibC.malloc(8)
    if mem.adr == null { ret 4 }
    LibC.memset(mem, 77, 8)
    // Discarded null-returning extern call via qualified path must not dereference.
    LibC.memchr(mem, 99, 8)
    if mem != 77 {
        LibC.free(mem)
        ret 5
    }
    LibC.free(mem)

    let src: Vec2.t = Vec2.t[19, 23]
    let dst: Vec2.t = Vec2.t[0, 0]
    LibC.memcpy(dst, src, 8)
    if dst.x != 19 || dst.y != 23 { ret 6 }

    if LibC.abs(-7) != 7 || AltC.abs(-9) != 9 || BriefMath.abs(-5) != -15 { ret 7 }
    let port: usht = 4660
    if LibC.ntohs(LibC.htons(port)) != port { ret 8 }

    0
}
"
        ),
        0
    );
}

#[test]
fn module_mangling_collision_resistance_and_nested_main() {
    assert_eq!(
        compile_source_and_run(
            "modules_mangling_and_nested_main",
            "\
// Verify length-prefixed mangling distinguishes underscore boundaries and nested `main`.
mod a_b {
    type c [ v: int ]
    fn c_fn(): int { 1 }
    fn main(): int { 10 }
}

mod a {
    mod b {
        type c [ v: int ]
        fn c_fn(): int { 2 }
    }

    fn b_1c(): int { 4 }
}

mod sub {
    mod deep {
        fn val(): int { 999 }
    }
}

mod outer {
    mod sub {
        mod deep {
            fn val(): int { 20 }
        }
    }
}

mod inner {
    // Order-independent shadowing: `sub.deep` resolves through `use outer.sub as sub` (20),
    // NOT root `mod sub` (999).
    use sub.deep as d
    use outer.sub as sub

    fn run(): int { d.val() }
}

fn main(): int {
    let x: a_b.c = a_b.c[3]
    let y: a.b.c = a.b.c[2]
    // 1 + 10 + 2 + 4 + 20 + 3 + 2 = 42
    a_b.c_fn() + a_b.main() + a.b.c_fn() + a.b_1c() + inner.run() + x.v + y.v
}
",
        ),
        42
    );
}

#[test]
fn private_state_is_encapsulated_behind_public_functions() {
    assert_eq!(
        compile_source_and_run(
            "private_encapsulation",
            "\
mod Counter {
    type t [priv count: int, priv step: int]
    priv mod Rules {
        fn clamp(value: int): int { if value > 100 { 100 } else { value } }
    }

    fn new(step: int): t { t[0, step] }
    fn tick(ref self: t) { self.count = Rules.clamp(self.count + self.step) }
    fn get(self: t): int { self.count }
}

fn main(): int {
    let counter: Counter.t = Counter.new(30)
    for 0..5 { counter.tick() }
    counter.get() - 100
}
",
        ),
        0
    );
}
