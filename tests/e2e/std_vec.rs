use std::path::Path;

use crate::harness::{STR_SOURCE, compile_sources_and_run, compile_sources_expect_err};
#[cfg(unix)]
use crate::harness::{compile_source_expect_signal, compile_sources_expect_signal};

const VEC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/vec.brf");
const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");
const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");

fn vec_sources() -> [&'static Path; 3] {
    [
        Path::new(VEC_SOURCE),
        Path::new(MEMORY_SOURCE),
        Path::new(ARR_SOURCE),
    ]
}

fn run(name: &str, source: &str) {
    assert_eq!(
        compile_sources_and_run(name, source, &vec_sources()),
        0,
        "{name}"
    );
}

fn run_with_str(name: &str, source: &str) {
    let [vec, memory, arr] = vec_sources();
    assert_eq!(
        compile_sources_and_run(name, source, &[vec, memory, arr, Path::new(STR_SOURCE)]),
        0,
        "{name}"
    );
}

#[test]
fn constructs_frees_and_reuses_storage() {
    run(
        "std_vec_lifecycle",
        r#"
use std.Vec
use std.Vec(int) as IntVec

fn is_unallocated(ref v: IntVec.t): bln {
    IntVec.is_empty(v) && IntVec.len(v) == 0 && IntVec.cap(v) == 0 && v.data.adr == null
}

fn main(): int {
    let empty: IntVec.t = Vec(int).new()
    let zero: IntVec.t = IntVec.with_capacity(0)
    if !is_unallocated(empty) || !is_unallocated(zero) { ret 1 }
    IntVec.free(empty)
    if !is_unallocated(empty) { ret 2 }

    let v: IntVec.t = IntVec.with_capacity(3)
    if !IntVec.is_empty(v) || IntVec.len(v) != 0 || IntVec.cap(v) != 3 || v.data.adr == null { ret 3 }
    IntVec.add(v, 42)
    if IntVec.is_empty(v) || IntVec.len(v) != 1 || IntVec.cap(v) != 3 { ret 4 }

    IntVec.free(v)
    if !is_unallocated(v) { ret 5 }
    IntVec.free(v)
    if !is_unallocated(v) { ret 6 }

    IntVec.add(v, 73)
    if IntVec.len(v) != 1 || IntVec.cap(v) != 4 || IntVec.first(v) != 73 { ret 7 }
    IntVec.free(v)
    0
}
"#,
    );
}

#[test]
fn grows_geometrically_and_takes_in_lifo_order() {
    run(
        "std_vec_growth",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let v: IntVec.t = IntVec.new()
    let expected_cap: ulng = 4
    for i: ulng in 0..32 {
        if i == expected_cap { expected_cap *= 2 }
        IntVec.add(v, @convert(int, i) * 3)
        if IntVec.len(v) != i + 1 || IntVec.cap(v) != expected_cap { ret 1 }
    }
    let i: ulng = 32
    for i > 0 {
        i -= 1
        if IntVec.peek(v) != @convert(int, i) * 3 { ret 2 }
        if IntVec.take(v) != @convert(int, i) * 3 { ret 2 }
        if IntVec.len(v) != i || IntVec.cap(v) != 32 { ret 3 }
    }
    if !IntVec.is_empty(v) || v.data.adr == null { ret 4 }
    IntVec.free(v)
    0
}
"#,
    );
}

#[test]
fn returns_writable_element_references() {
    run(
        "std_vec_refs",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let v: IntVec.t = IntVec.with_capacity(3)
    IntVec.add(v, 1)
    IntVec.add(v, 2)
    IntVec.add(v, 3)
    v.1 = 40
    v.1 += 2
    ref slot: int = v.1
    if slot != 42 || slot.adr != v.data.adr + 1 { ret 1 }
    IntVec.first(v) = 17
    IntVec.last(v) += 35
    IntVec.peek(v) += 1
    if v.0 != 17 || v.2 != 39 { ret 2 }
    if IntVec.first(v).adr != v.data.adr || IntVec.last(v).adr != v.data.adr + 2 || IntVec.peek(v).adr != v.data.adr + 2 { ret 3 }
    IntVec.free(v)
    0
}
"#,
    );
}

#[test]
fn reserves_truncates_clears_and_shrinks() {
    run(
        "std_vec_capacity",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let v: IntVec.t = IntVec.new()
    IntVec.reserve(v, 0)
    IntVec.reserve_exact(v, 0)
    IntVec.shrink_to_fit(v)
    if IntVec.cap(v) != 0 || v.data.adr != null { ret 1 }

    IntVec.reserve_exact(v, 3)
    if IntVec.cap(v) != 3 || IntVec.len(v) != 0 { ret 2 }
    for i: ulng in 0..3 {
        IntVec.add(v, @convert(int, i) + 1)
    }
    IntVec.reserve(v, 1)
    if IntVec.cap(v) != 6 || IntVec.len(v) != 3 { ret 3 }
    ref saved: int = v.data.adr
    IntVec.reserve(v, 3)
    IntVec.reserve_exact(v, 2)
    if IntVec.cap(v) != 6 || v.data.adr != saved.adr { ret 4 }
    IntVec.reserve_exact(v, 4)
    if IntVec.cap(v) != 7 || IntVec.len(v) != 3 || IntVec.last(v) != 3 { ret 5 }

    IntVec.truncate(v, 10)
    if IntVec.len(v) != 3 || IntVec.cap(v) != 7 { ret 6 }
    IntVec.truncate(v, 2)
    if IntVec.len(v) != 2 || IntVec.cap(v) != 7 { ret 7 }
    IntVec.shrink_to_fit(v)
    if IntVec.len(v) != 2 || IntVec.cap(v) != 2 { ret 8 }
    if IntVec.first(v) != 1 || IntVec.last(v) != 2 { ret 9 }

    saved.adr = v.data.adr
    IntVec.shrink_to_fit(v)
    if v.data.adr != saved.adr || IntVec.cap(v) != 2 { ret 10 }
    IntVec.clear(v)
    if !IntVec.is_empty(v) || IntVec.cap(v) != 2 || v.data.adr != saved.adr { ret 11 }
    IntVec.add(v, 99)
    if IntVec.len(v) != 1 || IntVec.first(v) != 99 || v.data.adr != saved.adr { ret 12 }
    IntVec.clear(v)
    IntVec.shrink_to_fit(v)
    if IntVec.len(v) != 0 || IntVec.cap(v) != 0 || v.data.adr != null { ret 13 }
    IntVec.free(v)
    0
}
"#,
    );
}

#[test]
fn inserts_and_removes_at_each_position() {
    run(
        "std_vec_insert_remove",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let v: IntVec.t = IntVec.new()
    IntVec.insert(v, 0, 20)
    if IntVec.len(v) != 1 || IntVec.first(v) != 20 { ret 1 }
    IntVec.insert(v, 0, 10)
    IntVec.insert(v, 2, 50)
    IntVec.insert(v, 2, 40)
    IntVec.insert(v, 2, 30)
    if IntVec.len(v) != 5 || IntVec.cap(v) != 8 { ret 2 }
    for i: ulng in 0..5 {
        if v.(i) != (@convert(int, i) + 1) * 10 { ret 3 }
    }

    if IntVec.remove(v, 0) != 10 || IntVec.len(v) != 4 { ret 4 }
    if IntVec.remove(v, 1) != 30 || IntVec.len(v) != 3 { ret 5 }
    if IntVec.remove(v, 2) != 50 || IntVec.len(v) != 2 { ret 6 }
    if IntVec.first(v) != 20 || IntVec.last(v) != 40 || IntVec.cap(v) != 8 { ret 7 }

    IntVec.add(v, 60)
    IntVec.add(v, 80)
    if IntVec.swap_remove(v, 0) != 20 || IntVec.len(v) != 3 { ret 8 }
    if IntVec.first(v) != 80 || v.1 != 40 || IntVec.last(v) != 60 { ret 9 }
    if IntVec.swap_remove(v, 1) != 40 || IntVec.len(v) != 2 || IntVec.last(v) != 60 { ret 10 }
    if IntVec.swap_remove(v, 1) != 60 || IntVec.len(v) != 1 || IntVec.first(v) != 80 { ret 11 }
    if IntVec.remove(v, 0) != 80 || !IntVec.is_empty(v) || IntVec.cap(v) != 8 { ret 12 }
    IntVec.free(v)
    0
}
"#,
    );
}

#[test]
fn swaps_and_reverses_empty_singleton_even_and_odd_lengths() {
    run(
        "std_vec_reorder",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let v: IntVec.t = IntVec.new()
    IntVec.reverse(v)
    if !IntVec.is_empty(v) || v.data.adr != null { ret 1 }
    IntVec.add(v, 1)
    IntVec.reverse(v)
    IntVec.swap(v, 0, 0)
    if IntVec.len(v) != 1 || IntVec.first(v) != 1 { ret 2 }
    for i: int in 2..=4 {
        IntVec.add(v, i)
    }
    IntVec.swap(v, 1, 2)
    if v.1 != 3 || v.2 != 2 { ret 3 }
    IntVec.swap(v, 2, 1)
    IntVec.reverse(v)
    if IntVec.len(v) != 4 { ret 4 }
    for i: ulng in 0..4 {
        if v.(i) != 4 - @convert(int, i) { ret 5 }
    }
    IntVec.reverse(v)
    IntVec.add(v, 5)
    IntVec.reverse(v)
    if IntVec.len(v) != 5 || IntVec.cap(v) != 8 { ret 6 }
    for i: ulng in 0..5 {
        if v.(i) != 5 - @convert(int, i) { ret 7 }
    }
    IntVec.free(v)
    0
}
"#,
    );
}

#[test]
fn adds_all_from_disjoint_empty_and_aliased_vectors() {
    run(
        "std_vec_add_all",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let dst: IntVec.t = IntVec.with_capacity(1)
    let src: IntVec.t = IntVec.with_capacity(3)
    IntVec.add(dst, 10)
    IntVec.add_all(dst, src)
    IntVec.add_all(src, src)
    if IntVec.len(dst) != 1 || IntVec.cap(dst) != 1 || IntVec.first(dst) != 10 { ret 1 }
    if !IntVec.is_empty(src) || IntVec.cap(src) != 3 { ret 2 }

    IntVec.add(src, 20)
    IntVec.add(src, 30)
    IntVec.add_all(dst, src)
    if IntVec.len(dst) != 3 || IntVec.cap(dst) != 4 { ret 3 }
    if IntVec.len(src) != 2 || IntVec.first(src) != 20 || IntVec.last(src) != 30 { ret 4 }
    IntVec.free(src)

    IntVec.add_all(dst, dst)
    if IntVec.len(dst) != 6 || IntVec.cap(dst) != 8 { ret 5 }
    for i: ulng in 0..6 {
        if dst.(i) != (@convert(int, i % 3) + 1) * 10 { ret 6 }
    }
    IntVec.reserve_exact(dst, 6)
    ref saved: int = dst.data.adr
    IntVec.add_all(dst, dst)
    if IntVec.len(dst) != 12 || IntVec.cap(dst) != 12 || dst.data.adr != saved.adr { ret 7 }
    for i: ulng in 0..12 {
        if dst.(i) != (@convert(int, i % 3) + 1) * 10 { ret 8 }
    }
    IntVec.free(dst)
    0
}
"#,
    );
}

#[test]
fn clones_elements_into_independent_storage_at_exact_capacity() {
    run(
        "std_vec_clone",
        r#"
use std.Vec(int) as IntVec

fn main(): int {
    let original: IntVec.t = IntVec.with_capacity(8)
    let empty: IntVec.t = IntVec.clone(original)
    if !IntVec.is_empty(empty) || IntVec.cap(empty) != 0 || empty.data.adr != null { ret 1 }
    if IntVec.cap(original) != 8 || original.data.adr == null { ret 2 }
    for i: ulng in 0..3 {
        IntVec.add(original, @convert(int, i) + 1)
    }
    let copy: IntVec.t = IntVec.clone(original)
    if IntVec.len(copy) != 3 || IntVec.cap(copy) != 3 || copy.data.adr == original.data.adr { ret 3 }
    for i: ulng in 0..3 {
        if copy.(i) != original.(i) { ret 4 }
    }
    IntVec.first(copy) = 27
    IntVec.last(original) = 99
    if IntVec.first(original) != 1 || IntVec.last(copy) != 3 { ret 5 }
    IntVec.free(original)
    if IntVec.first(copy) != 27 || IntVec.last(copy) != 3 { ret 6 }
    IntVec.free(copy)
    0
}
"#,
    );
}

#[test]
fn supports_bytes_and_doubles() {
    run(
        "std_vec_numeric",
        r#"
use std.Vec(byt) as Bytes
use std.Vec(dbl) as Doubles

fn main(): int {
    let bytes: Bytes.t = Bytes.new()
    let doubles: Doubles.t = Doubles.new()
    for i: ulng in 0..9 {
        Bytes.add(bytes, @convert(byt, 240 + i))
        Doubles.add(doubles, @convert(dbl, i) + 0.25)
    }
    if Bytes.cap(bytes) != 16 || Doubles.cap(doubles) != 16 { ret 1 }
    Bytes.reverse(bytes)
    Doubles.first(doubles) += 1.0
    Doubles.last(doubles) = 42.5
    if Doubles.take(doubles) != 42.5 || Doubles.first(doubles) != 1.25 { ret 2 }
    for i: ulng in 0..9 {
        if bytes.(i) != @convert(byt, 248 - i) { ret 3 }
    }
    for i: ulng in 1..8 {
        if doubles.(i) != @convert(dbl, i) + 0.25 { ret 4 }
    }
    Bytes.free(bytes)
    Doubles.free(doubles)
    0
}
"#,
    );
}

#[test]
fn supports_structs_and_strings() {
    run_with_str(
        "std_vec_struct_and_str",
        r#"
type Point[x: int, y: int]
mod Points = std.Vec(Point)
use std.Str
use std.Vec(Str.t) as Strings

fn main(): int {
    let points: Points.t = Points.with_capacity(1)
    Points.add(points, Point[10, 20])
    Points.insert(points, 0, Point[30, 40])
    points.1.x += 5
    points.1.y = 42
    Points.swap(points, 0, 1)
    let removed: Point = Points.remove(points, 0)
    if removed.x != 15 || removed.y != 42 { ret 1 }
    Points.add(points, Point[50, 60])
    let saved: Point = Points.swap_remove(points, 0)
    if saved.x != 30 || saved.y != 40 { ret 2 }
    let last: Point = Points.take(points)
    if last.x != 50 || last.y != 60 || !Points.is_empty(points) { ret 3 }
    Points.free(points)

    let strings: Strings.t = Strings.with_capacity(2)
    Strings.add(strings, "start")
    Strings.add(strings, "end")
    Strings.insert(strings, 1, "middle")
    let copy: Strings.t = Strings.clone(strings)
    Strings.reverse(copy)
    if !Strings.first(copy).eq("end") || !copy.1.eq("middle") { ret 4 }
    if !Strings.last(copy).eq("start") || !Strings.first(strings).eq("start") { ret 5 }
    Strings.last(copy) = "changed"
    if !Strings.remove(copy, 1).eq("middle") || !Strings.last(copy).eq("changed") { ret 6 }
    if !Strings.take(strings).eq("end") || !Strings.last(strings).eq("middle") { ret 7 }
    Strings.free(copy)
    Strings.free(strings)
    0
}
"#,
    );
}

#[test]
fn interoperates_with_arr_in_the_shared_std_module() {
    assert_eq!(
        compile_sources_and_run(
            "std_vec_arr",
            r#"
use std.Arr
use std.Vec(int) as IntVec

fn main(): int {
    let v: IntVec.t = IntVec.with_capacity(5)
    IntVec.add(v, 2)
    IntVec.add(v, 3)
    let view: Arr(int).t = Arr(int).from(v.data, v.length)
    if Arr(int).len(view) != 2 || Arr(int).first(view) != 2 { ret 1 }
    Arr(int).last(view) += 39
    if IntVec.last(v) != 42 { ret 2 }
    IntVec.first(v) = 17
    if Arr(int).first(view) != 17 { ret 3 }
    IntVec.free(v)
    0
}
"#,
            &[
                Path::new(VEC_SOURCE),
                Path::new(ARR_SOURCE),
                Path::new(MEMORY_SOURCE),
            ],
        ),
        0
    );
}

#[test]
fn builds_arr_and_vec_literals_and_calls_methods() {
    assert_eq!(
        compile_sources_and_run(
            "std_list_literals",
            r#"
use std.Arr
use std.Vec

fn values(): std.Vec(int).t {
    [1, 2, 3, 4, 5]
}

fn main(): int {
    let a: Arr(int).t = [1, 2, 3, 4, 5]
    let v: Vec(int).t = [1, 2, 3, 4, 5]
    let x: int = a.0
    if x != 1 || a.len() != 5 || v.len() != 5 { ret 1 }
    a.0 = 99
    a.0 += 1
    v.add(6)
    if a.0 != 100 || a.4 != 5 || v.0 != 1 { ret 2 }
    if v.peek() != 6 || v.take() != 6 || v.peek() != 5 { ret 3 }
    let empty_a: Arr(int).t = []
    let empty_v: Vec(int).t = []
    let zero: Vec(int).t = Vec(int).from(null, 0)
    let unit: [] = []
    if !empty_a.is_empty() || empty_a.data.adr != null { ret 4 }
    if !empty_v.is_empty() || zero.cap() != 0 || zero.data.adr != null { ret 5 }

    let copied: Vec(int).t = std.Vec(int).from(a.0, a.len())
    a.0 = 11
    if copied.0 != 100 || copied.4 != 5 { ret 6 }

    let returned: Vec(int).t = values()
    if returned.0 != 1 || returned.4 != 5 { ret 7 }

    let nested: Vec(Arr(int).t).t = [[1, 2], [3, 4]]
    nested.0.1 += 40
    if nested.0.1 != 42 || nested.1.0 != 3 { ret 8 }
    if @size(std.Vec(int).t) != @size(v) || @align(Vec(int).t) != @align(v) { ret 9 }
    v.free()
    copied.free()
    returned.free()
    nested.free()
    0
}
"#,
            &[
                Path::new(VEC_SOURCE),
                Path::new(ARR_SOURCE),
                Path::new(MEMORY_SOURCE),
            ],
        ),
        0
    );
}

#[test]
fn copies_structs_and_strings_and_preserves_receiver_places() {
    run_with_str(
        "std_list_aggregate_methods",
        r#"
use std.Vec
use std.Str

mod Geo {
    type t [ x: int, y: int ]
    fn new(x: int, y: int): t { t[x, y] }
    fn sum(p: t): int { p.x + p.y }
    fn scale(ref p: t, factor: int) {
        p.x *= factor
        p.y *= factor
    }
    fn pick(ref v: Vec(t).t): ref t { v.0 }
}
mod Shadow { fn double(): int { 3 } }
fn double(n: int): int { n * 2 }
fn dot(p: Geo.t, q: Geo.t): int { p.x * q.x + p.y * q.y }

fn pick(ref v: Vec(Geo.t).t, ref hits: int): ref Geo.t {
    hits += 1
    v.0
}

fn main(): int {
    let p: Geo.t = Geo.new(1, 2)
    let q: Geo.t = Geo.t[3, 4]
    let v: Vec(Geo.t).t = [p, q]
    v.0.x += 5
    v.0.scale(2)
    let hits: int = 0
    pick(v, hits).scale(3)
    pick(v, hits).x.double()
    Geo.pick(v).scale(1)
    if hits != 2 || v.0.x != 36 || p.dot(q) != 11 { ret 1 }
    if Geo.new(4, 5).sum() != 9 || Geo.new(4, 5).x.double() != 8 { ret 1 }
    if v.0.adr != v.data.adr { ret 2 }
    let Shadow: int = 21
    if Shadow.double() != 42 || (5 + 1).double() != 12 { ret 3 }

    let s: Str.t = "original"
    let strings: Vec(Str.t).t = [s, { s = "changed"
        s }, "last"]
    if !strings.0.eq("original") || !strings.1.eq("changed") || !strings.2.eq("last") { ret 4 }
    strings.free()
    v.free()
    0
}
"#,
    );
}

#[test]
fn stops_a_list_at_a_diverging_element() {
    run(
        "std_list_diverging",
        r#"
use std.Vec

fn main(): int {
    let hits: int = 0
    let unused: Vec(int).t = [{ hits += 1
        hits }, { ret hits - 1 }, @trap()]
    1
}
"#,
    );
}

#[cfg(unix)]
#[test]
fn invalid_operations_trap() {
    let trap_signal =
        compile_source_expect_signal("std_vec_trap_signal", "fn main(): int { @trap() }");
    for (name, operation) in [
        ("index_empty", "empty.0 = 1"),
        ("index_len", "single.1 = 1"),
        ("first_empty", "IntVec.first(empty) = 1"),
        ("last_empty", "IntVec.last(empty) = 1"),
        ("peek_empty", "IntVec.peek(empty) = 1"),
        ("take_empty", "IntVec.take(empty)"),
        ("insert_oob", "IntVec.insert(single, 2, 1)"),
        ("remove_oob", "IntVec.remove(single, 1)"),
        ("swap_remove_oob", "IntVec.swap_remove(single, 1)"),
        ("swap_a_oob", "IntVec.swap(single, 1, 0)"),
        ("swap_b_oob", "IntVec.swap(single, 0, 1)"),
        ("swap_same_oob", "IntVec.swap(single, 1, 1)"),
        ("reserve_sum_overflow", "IntVec.reserve(single, max)"),
        (
            "reserve_exact_sum_overflow",
            "IntVec.reserve_exact(single, max)",
        ),
        ("reserve_growth_overflow", "IntVec.reserve(empty, max)"),
        (
            "reserve_exact_size_overflow",
            "IntVec.reserve_exact(empty, wrap_count)",
        ),
        ("with_capacity_overflow", "IntVec.with_capacity(wrap_count)"),
        ("from_null", "IntVec.from(null, 1)"),
    ] {
        let source = format!(
            r#"
use std.Vec(int) as IntVec

fn main(): int {{
    let empty: IntVec.t = IntVec.new()
    let single: IntVec.t = IntVec.with_capacity(3)
    IntVec.add(single, 42)
    let max: ulng = 18446744073709551615
    // Multiplication by @size(int) would wrap to 4.
    let wrap_count: ulng = 4611686018427387905
    {operation}
    IntVec.free(single)
    IntVec.free(empty)
    0
}}
"#,
        );
        assert_eq!(
            compile_sources_expect_signal(&format!("std_vec_{name}"), &source, &vec_sources()),
            trap_signal,
            "{name}"
        );
    }
}

#[test]
fn rejects_zero_sized_elements() {
    for (name, element) in [("unit", "[]"), ("empty_struct", "Empty")] {
        let source = format!(
            r#"
type Empty[]
use std.Vec({element}) as ZeroVec

fn main(): int {{
    let v: ZeroVec.t = ZeroVec.new()
    0
}}
"#,
        );
        let err = compile_sources_expect_err(&format!("std_vec_{name}"), &source, &vec_sources());
        assert!(
            err.contains(&format!(
                "cannot create reference to zero-sized type `{element}`"
            )),
            "{name}: {err}"
        );
    }
}

#[test]
fn exposes_elements_as_arr_view() {
    run(
        "std_vec_values",
        r#"
use std.Vec
use std.Arr

fn main(): int {
    let empty: Vec(int).t = Vec(int).new()
    if !empty.values().is_empty() { ret 1 }
    let v: Vec(int).t = [1, 2, 3]
    let view: Arr(int).t = v.values()
    view.reverse()
    view.(0) += 10
    if view.len() != 3 || v.(0) != 13 || v.(2) != 1 || v.values().slice(1, 3).(0) != 2 { ret 2 }
    v.free()
    0
}
"#,
    );
}
