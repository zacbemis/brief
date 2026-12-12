use crate::harness::{compile_source_and_run, compile_with_str_and_run};

#[test]
fn base_pointer_example_and_pick_return_ref() {
    // Mirrors docs/examples/base.brf verbatim (including // comments) plus verifying bools & pick.
    assert_eq!(
        compile_source_and_run(
            "ptr_base_example",
            "\
type Container [
    ref value: int
]

fn increment(ref x: int): int {
    x += 1
    x
}

fn pick(ref a: int, ref b: int): ref int {
    if a > b {
        ret a
    }
    b
}

fn main(): int {
    let x: int = 10
    let z: int = 20

    // Value copying
    let copy: int = x
    copy += 5

    // Reference creation and mutation
    ref a: int = x
    a += 5

    // Reference copying
    ref b: int = a
    b += 5

    // Reference creation from an explicit address
    ref c: int = x.adr

    // Reference rebinding
    b.adr = z.adr
    b += 5

    // Reference parameters
    increment(x)

    // References inside records
    let container: Container = Container[x]
    container.value += 5

    // Value and address comparisons
    let n: int = 26
    ref q: int = n

    let sameValue: bln = a == q         // true
    let sameAddress: bln = a.adr == q.adr // false
    let sameTarget: bln = a.adr == c.adr // true

    // Bootstrap-only null
    ref empty: int = null

    if empty.adr != null {
        empty += 1
    }

    if !sameValue || sameAddress || !sameTarget || copy != 15 || null != empty.adr {
        ret 1
    }

    // x = 26, z = 25 -> x + z = 51
    x + z
}
",
        ),
        51
    );

    // Returning `ref`: value read, ref binding, direct assign, compound assign (single eval), and .adr.
    assert_eq!(
        compile_source_and_run(
            "ptr_return_ref_and_single_eval",
            "\
type Point [ x: int, y: int ]

fn pick(ref a: int, ref b: int, ref calls: int): ref int {
    calls += 1
    if a > b {
        ret a
    }
    b
}

fn pick_point(ref a: Point, ref b: Point): ref Point {
    if a.x >= b.x { a } else { b }
}

fn main(): int {
    let x: int = 10
    let y: int = 25
    let calls: int = 0

    // Read by value (auto-deref)
    let biggest: int = pick(x, y, calls)
    // Bind as ref
    ref r: int = pick(x, y, calls)
    r += 5 // y becomes 30
    // Direct compound assignment through ref-returning call (must call pick once)
    pick(x, y, calls) += 2 // y becomes 32
    // Direct assignment through ref-returning call
    pick(x, y, calls) = 35 // y becomes 35
    // Address check on ref-returning call
    let addr_ok: bln = pick(x, y, calls).adr == y.adr

    let p1: Point = Point[2, 3]
    let p2: Point = Point[5, 4]
    pick_point(p1, p2).x += 2 // p2.x becomes 7

    // calls == 5, biggest == 25, y == 35, p2.x == 7 -> 35 + 7 = 42
    if calls == 5 && biggest == 25 && addr_ok && x == 10 && p1.x == 2 {
        y + p2.x
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn recursive_linked_list_and_nested_refs() {
    // Recursive struct linked via `ref next: Node`, traversed and mutated until `null`.
    assert_eq!(
        compile_source_and_run(
            "ptr_recursive_linked_list",
            "\
type Node [
    val: int
    ref next: Node
]

fn sum_and_double(ref head: Node): int {
    let total: int = 0
    ref cur: Node = head
    for cur.adr != null {
        total += cur.val
        cur.val *= 2
        cur.adr = cur.next.adr
    }
    total
}

fn main(): int {
    let n3: Node = Node[10, null]
    let n2: Node = Node[7, n3]
    let n1: Node = Node[4, n2]

    let first_sum: int = sum_and_double(n1) // 4 + 7 + 10 = 21
    let second_sum: int = sum_and_double(n1) // 8 + 14 + 20 = 42
    if first_sum == 21 {
        second_sum
    } else {
        1
    }
}
",
        ),
        42
    );

    // Multi-level nested refs, rebinding ref fields, and ref field on temporary struct.
    assert_eq!(
        compile_source_and_run(
            "ptr_nested_refs_and_temp_container",
            "\
type Inner [ v: int ]
type Middle [ ref inner: Inner ]
type Outer [ ref mid: Middle ]

fn make_mid(ref i: Inner): Middle {
    Middle[i]
}

fn main(): int {
    let i1: Inner = Inner[10]
    let i2: Inner = Inner[20]
    let m: Middle = Middle[i1]
    let o: Outer = Outer[m]
    ref ro: Outer = o

    // Mutate through 3 levels of ref indirection
    ro.mid.inner.v += 5 // i1.v = 15

    // Rebind nested ref field through ref
    ro.mid.inner.adr = i2.adr
    ro.mid.inner.v += 7 // i2.v = 27

    // Access & mutate ref field on a temporary struct return
    make_mid(i1).inner.v += 0
    ref alias: Inner = make_mid(i1).inner
    let same: bln = make_mid(i1).inner.adr == i1.adr

    if same && alias.v == 15 {
        i1.v + i2.v // 15 + 27 = 42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn element_scaled_address_arithmetic_and_ordering() {
    // Safely exercise element-scaled pointer arithmetic inside contiguous struct fields
    // for sizes 1 (`byt`), 4 (`int`), and 8 (`Point`), with constant, signed, and unsigned offsets.
    assert_eq!(
        compile_source_and_run(
            "ptr_element_scaled_arith",
            "\
type Bytes4 [ a: byt, b: byt, c: byt, d: byt ]
type Ints3 [ a: int, b: int, c: int ]
type Point [ x: int, y: int ]
type TwoPoints [ p0: Point, p1: Point ]

fn main(): int {
    // 1-byte scaling (`byt`)
    let bs: Bytes4 = Bytes4[1, 2, 3, 4]
    ref rb: byt = bs.a
    rb.adr += 3
    let byte_ok: bln = rb.adr == bs.d.adr && rb == 4
    let neg_one: int = -1
    ref rb_prev: byt = rb.adr + neg_one
    let byte_prev_ok: bln = rb_prev.adr == bs.c.adr && rb_prev == 3

    // 4-byte scaling (`int`) with loop using address ordering `<` and `+= 1`
    let ns: Ints3 = Ints3[10, 12, 20]
    ref cur: int = ns.a
    ref end: int = ns.c.adr + 1
    let sum: int = 0
    for cur.adr < end.adr {
        sum += cur
        cur.adr += 1
    }
    // Step back by 2 with unsigned offset
    let two: uint = 2
    cur.adr -= two
    let int_back_ok: bln = cur.adr == ns.b.adr && cur == 12

    // 8-byte scaling (`Point`)
    let tp: TwoPoints = TwoPoints[Point[1, 2], Point[30, 40]]
    ref rp: Point = tp.p0
    rp.adr += 1
    let pt_ok: bln = rp.adr == tp.p1.adr && rp.x == 30 && rp.y == 40
    ref rp0: Point = rp.adr - 1
    let pt_back_ok: bln = rp0.adr == tp.p0.adr && rp0.x == 1

    if byte_ok && byte_prev_ok && int_back_ok && pt_ok && pt_back_ok {
        sum // 10 + 12 + 20 = 42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn refs_to_structs_strings_and_control_flow() {
    // Aggregate auto-deref, value copying vs ref mutation, self-swap through ref,
    // `Str` ref aliasing safety, and `if` expressions producing refs and addresses.
    assert_eq!(
        compile_with_str_and_run(
            "ptr_structs_str_and_control_flow",
            "\
use std.Str

type Point [ x: int, y: int ]

fn take_two(a: Point, b: Point): int {
    a.x * 10 + b.x
}

fn main(): int {
    // Ref to struct: field access, value copy, self-swap, and call-arg aliasing
    let p: Point = Point[3, 7]
    ref rp: Point = p
    rp = Point[rp.y, rp.x] // p is now Point[7, 3]
    let snap: Point = rp
    rp.x = 20 // p is Point[20, 3], snap stays Point[7, 3]

    let alias_pt: int = take_two(rp, {
        p.x = 5
        rp
    })
    // alias_pt = 20 * 10 + 5 = 205; p is Point[5, 3]

    // Ref to Str: comparison, mutation, and aliasing safety
    let s: Str.t = \"hello\"
    ref rs: Str.t = s
    let alias_str: bln = rs.eq({
        rs = \"world\"
        \"hello\"
    })
    let str_ok: bln = alias_str && s.eq(\"world\") && rs.eq(\"world\")

    // `if` producing `ref` and `adr` (including `null` branch)
    let a: int = 10
    let b: int = 30
    ref chosen: int = if a < b { b } else { a }
    chosen += 2 // b = 32

    ref opt: int = if false { a } else { null }
    let opt_null: bln = opt.adr == null
    opt.adr = if true { a.adr } else { null }
    opt += 5 // a = 15

    if snap.x == 7 && snap.y == 3 && alias_pt == 205 && str_ok && opt_null && a == 15 {
        b + p.x + p.y + 2 // 32 + 5 + 3 + 2 = 42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn refs_across_all_primitive_types() {
    assert_eq!(
        compile_with_str_and_run(
            "ptr_all_primitives",
            "\
use std.Str

fn main(): int {
    // Subword wrapping through refs
    let b: byt = 250
    ref rb: byt = b
    rb += 10 // wraps to 4
    let b_ok: bln = b == 4 && rb == 4

    let s: sht = -32768
    ref rs: sht = s
    rs -= 1 // wraps to 32767
    let s_ok: bln = s == 32767 && rs == 32767

    let us: usht = 65535
    ref rus: usht = us
    rus += 1 // wraps to 0
    let us_ok: bln = us == 0 && rus == 0

    // Boolean, 32-bit, 64-bit, float, double, unicode char
    let flag: bln = true
    ref rflag: bln = flag
    rflag = !rflag
    let flag_ok: bln = !flag && !rflag

    let i: int = -10
    ref ri: int = i
    ri = -ri + 2 // 12

    let ui: uint = 100
    ref rui: uint = ui
    rui /= 4 // 25

    let l: lng = 10000000000
    ref rl: lng = l
    rl += 5

    let ul: ulng = 20000000000
    ref rul: ulng = ul
    rul -= 5

    let f: flt = 1.5
    ref rf: flt = f
    rf *= 2.0

    let d: dbl = 2.5
    ref rd: dbl = d
    rd += 1.5

    let c: chr = '🚀'
    ref rc: chr = c
    let c_was_rocket: bln = rc == '🚀'
    rc = '✓'

    // Strings: content equality vs address identity
    let s1: Str.t = \"same\"
    let s2: Str.t = \"same\"
    ref rstr: Str.t = s1
    let str_ok: bln = s1.eq(s2) && s1.adr != s2.adr && rstr.adr == s1.adr && rstr.eq(s2)

    if b_ok && s_ok && us_ok && flag_ok && i == 12 && ui == 25 && l == 10000000005 && ul == 19999999995 && f == 3.0 && d == 4.0 && c_was_rocket && c == '✓' && str_ok {
        42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn compound_assignment_aliasing_shadowing_and_abi_isolation() {
    assert_eq!(
        compile_source_and_run(
            "ptr_aliasing_shadowing_abi",
            "\
type Container [ ref value: int ]
type TwoInts [ a: int, b: int ]
type Point [ x: int, y: int ]
type Big [ a: lng, b: lng, c: lng ]

fn pick_container(cond: bln, ref c1: Container, ref c2: Container): ref Container {
    if cond { c1 } else { c2 }
}

fn make_container(ref v: int, tag: int): Container {
    Container[v]
}

fn mutate_and_sum_point(ref p: Point, copy: Point): int {
    p.x = 999
    copy.x + copy.y
}

fn mutate_and_sum_big(ref b: Big, copy: Big): lng {
    b.a = 999
    copy.a + copy.b + copy.c
}

fn main(): int {
    // Compound assignment evaluates LHS address & value before RHS rebinds `a`
    let x: int = 10
    let z: int = 100
    ref a: int = x
    a += {
        a.adr = z.adr
        5
    }
    // x must be 15, z untouched (100), and `a` now points to `z`
    let rhs_rebind_ok: bln = x == 15 && z == 100 && a.adr == z.adr

    // Compound address arithmetic evaluates LHS base ptr before RHS rebinds `a`
    let pair: TwoInts = TwoInts[7, 8]
    ref p: int = pair.a
    p.adr += {
        p.adr = z.adr
        1
    }
    let ptr_compound_ok: bln = p.adr == pair.b.adr && p == 8

    // Plain `.adr =` evaluates RHS with side-effecting rebind, final bind wins
    p.adr = {
        p.adr = z.adr
        pair.a.adr
    }
    let ptr_assign_ok: bln = p.adr == pair.a.adr && p == 7

    // Ref local shadowing: inner `ref x` binds to outer `x`, inner `ref r` rebind does not affect outer `r`
    let shadowed: int = 20
    {
        ref shadowed: int = shadowed
        shadowed += 7 // outer shadowed becomes 27
    }
    ref outer_r: int = shadowed
    {
        ref outer_r: int = outer_r
        outer_r.adr = z.adr
        outer_r += 1 // z becomes 101
    }
    let shadow_ok: bln = shadowed == 27 && outer_r.adr == shadowed.adr && z == 101

    // Rebinding a `ref` field through a `ref`-returning call
    let v1: int = 1
    let v2: int = 2
    let c1: Container = Container[v1]
    let c2: Container = Container[v2]
    pick_container(false, c1, c2).value.adr = v1.adr
    c2.value += 3 // v1 becomes 4, v2 stays 2
    let rebind_call_field_ok: bln = c2.value.adr == v1.adr && v1 == 4 && v2 == 2

    // Temporary struct with block inside call arg (regression test for single-pass checking)
    let tmp_target: int = 5
    make_container(tmp_target, {
        let bonus: int = 1
        bonus
    }).value += 6 // tmp_target becomes 11
    let tmp_call_ok: bln = tmp_target == 11

    // Passing the same struct both by `ref` and by value (small and >16-byte SysV ABI)
    let pt: Point = Point[3, 4]
    let pt_sum: int = mutate_and_sum_point(pt, pt)
    let big: Big = Big[10, 20, 30]
    let big_sum: lng = mutate_and_sum_big(big, big)
    let abi_ok: bln = pt_sum == 7 && pt.x == 999 && big_sum == 60 && big.a == 999

    if rhs_rebind_ok && ptr_compound_ok && ptr_assign_ok && shadow_ok && rebind_call_field_ok && tmp_call_ok && abi_ok {
        42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn pointer_arithmetic_edge_cases_and_padded_ref_structs() {
    assert_eq!(
        compile_source_and_run(
            "ptr_arith_edges_and_padded",
            "\
type ThreeInts [ a: int, b: int, c: int ]
type PaddedRef [ flag: byt, ref ptr: int, tail: byt ]
type TwoPaddedRef [ p0: PaddedRef, p1: PaddedRef ]

fn mutate_and_rebind_by_value(pr: PaddedRef, ref other: int) {
    pr.ptr += 1
    pr.ptr.adr = other.adr
}

fn rebind_by_ref(ref pr: PaddedRef, ref other: int) {
    pr.ptr.adr = other.adr
}

fn main(): int {
    let ns: ThreeInts = ThreeInts[10, 20, 30]
    ref r: int = ns.b

    // Zero offsets, negative literal offsets, chained arithmetic, and ref offsets
    let zero_ok: bln = (r.adr + 0) == ns.b.adr && (r.adr - 0) == ns.b.adr
    r.adr += 0
    r.adr -= 0
    ref prev_neg: int = r.adr + (-1)
    ref next_neg_sub: int = r.adr - (-1)
    ref chained: int = ns.a.adr + 1 + 1 - 1
    let lit_ok: bln = prev_neg.adr == ns.a.adr && next_neg_sub.adr == ns.c.adr && chained.adr == ns.b.adr

    // Mutating with negative literal and subword/64-bit offsets
    r.adr += -1 // now at ns.a
    let neg_step_ok: bln = r.adr == ns.a.adr && r == 10

    let b_off: byt = 2
    ref via_byt: int = r.adr + b_off // ns.c
    let s_neg: sht = -1
    ref via_sht: int = via_byt.adr + s_neg // ns.b
    let us_off: usht = 1
    ref via_usht: int = via_sht.adr - us_off // ns.a
    let l_off: lng = 2
    let ul_off: ulng = 1
    ref via_wide: int = via_usht.adr + l_off - ul_off // ns.b

    let off_var: int = 1
    ref roff: int = off_var
    ref via_ref_off: int = via_wide.adr + roff // ns.c
    r.adr += roff // ns.b
    let subword_ok: bln = via_byt == 30 && via_sht == 20 && via_usht == 10 && via_wide == 20 && via_ref_off == 30 && r == 20

    // Padded struct with `ref` field (24 bytes, align 8): value vs ref semantics & 24-byte stride
    let x: int = 5
    let y: int = 99
    let tp: TwoPaddedRef = TwoPaddedRef[
        PaddedRef[1, x, 2],
        PaddedRef[3, y, 4]
    ]
    mutate_and_rebind_by_value(tp.p0, y)
    let val_pass_ok: bln = x == 6 && tp.p0.ptr.adr == x.adr

    rebind_by_ref(tp.p0, y)
    let ref_pass_ok: bln = tp.p0.ptr.adr == y.adr && tp.p0.ptr == 99

    ref rpr: PaddedRef = tp.p0
    rpr.adr += 1
    let stride_ok: bln = rpr.adr == tp.p1.adr && rpr.flag == 3 && rpr.ptr == 99 && rpr.tail == 4

    if zero_ok && lit_ok && neg_step_ok && subword_ok && val_pass_ok && ref_pass_ok && stride_ok {
        42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn ref_control_flow_divergence_and_comments() {
    assert_eq!(
        compile_with_str_and_run(
            "ptr_control_flow_diverge_comments",
            "\
use std.Str

type Point [ x: int, y: int ]

fn bump(ref n: int) {
    n += 1
}

// Returning a `ref` parameter by value auto-derefs to an independent `int` copy.
fn read_copy(ref x: int): int { x }

fn early_unit() {
    ret // bare unit return followed by unreachable expression on next line
    5
}

fn diverge_ref_init(): int {
    ref r: int = { ret 10 }
    r
}

fn diverge_ref_arg(): int {
    bump({ ret 11 })
    0
}

fn diverge_adr_rebind(): int {
    let x: int = 0
    ref r: int = x
    r.adr = { ret 12 }
    r
}

fn diverge_adr_arith(): int {
    let x: int = 0
    ref r: int = x
    r.adr += { ret 13 }
    r
}

fn diverge_ref_assign(): int {
    let x: int = 0
    ref r: int = x
    r = { ret 14 }
    r
}

fn diverge_ref_if_no_else(): int {
    ref r: int = if { ret 15 } { }
    r
}

fn main(): int {
    early_unit()

    // Loop condition and range upper bound reading through `ref int`
    let limit: int = 4
    ref rlimit: int = limit
    let range_sum: int = 0
    for i: int in 0..rlimit {
        range_sum += i // 0 + 1 + 2 + 3 = 6
    }
    let count: int = 3
    ref rc: int = count
    let ticks: int = 0
    for rc > 0 {
        rc -= 1
        ticks += 1
    }
    let loop_ok: bln = range_sum == 6 && ticks == 3 && count == 0

    // `null` in parenthesized / `if`-first positions
    let v: int = 7
    ref empty: int = null
    let null_ok: bln = (if false { null } else { v.adr }) == v.adr && (null) == empty.adr && empty.adr == (null)

    // Unannotated `read_copy` returns value copy, unaffected by later mutation
    let orig: int = 20
    let copied: int = read_copy(orig)
    orig = 99
    let copy_ok: bln = copied == 20 && orig == 99

    // Comments with URLs and multi-line struct literal with negative field
    let url: Str.t = \"http://example.com//v1\" // trailing comment
    let pt: Point = Point[
        10 // x field
        -2 // negative y field, not subtraction
    ]
    let comment_ok: bln = url.eq(\"http://example.com//v1\") && pt.x == 10 && pt.y == -2

    let div_sum: int = diverge_ref_init() + diverge_ref_arg() + diverge_adr_rebind() + diverge_adr_arith() + diverge_ref_assign() + diverge_ref_if_no_else()
    // 10 + 11 + 12 + 13 + 14 + 15 = 75

    if loop_ok && null_ok && copy_ok && comment_ok && div_sum == 75 {
        42
    } else {
        1
    }
}
",
        ),
        42
    );
}

#[test]
fn discarded_null_refs_grouped_assigns_and_overlapping_aggregate_blit() {
    assert_eq!(
        compile_source_and_run(
            "ptr_discarded_null_and_overlap_blit",
            "\
type Holder [ ref ptr: int ]
type Point [ x: int, y: int ]
type FourLngs [ a: lng, b: lng, c: lng, d: lng ]
type ThreeLngs [ a: lng, b: lng, c: lng ]

fn maybe_null(): ref int {
    null
}

fn discard_null_ref(ref nr: int) {
    nr
}

fn main(): int {
    // Discarded null `ref` fields, blocks, `if`/`else`, `for`, and unit-fn tails must not auto-deref.
    ref nr: int = null
    let h: Holder = Holder[null]
    discard_null_ref(nr)
    h.ptr
    { nr }
    { h.ptr }
    { maybe_null() }
    if true { nr } else { h.ptr }
    if true { h.ptr }
    for i: int in 0..2 {
        if i == 0 { h.ptr } else { nr }
    }

    // Grouped assignment targets (value, field, and `.adr` rebinding).
    let x: int = 1
    let y: int = 2
    (x) = 10
    (x) += 5
    let p: Point = Point[1, 2]
    (p).x = 20
    ((p).y) += 8
    ref r: int = x
    (r).adr = y.adr
    r = 99
    let grouped_ok: bln = x == 15 && y == 99 && p.x == 20 && p.y == 10

    // Overlapping aggregate assignment via `@cast` (dst > src, partial overlap).
    let buf: FourLngs = FourLngs[10, 20, 30, 40]
    ref base_lng: lng = @cast(lng, buf.adr)
    ref src_slice: ThreeLngs = @cast(ThreeLngs, base_lng.adr)
    ref dst_slice: ThreeLngs = @cast(ThreeLngs, base_lng.adr + 1)
    dst_slice = src_slice
    let overlap_ok: bln = buf.a == 10 && buf.b == 10 && buf.c == 20 && buf.d == 30

    if grouped_ok && overlap_ok { 0 } else { 1 }
}
",
        ),
        0
    );
}
