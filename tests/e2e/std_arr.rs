use std::path::Path;

use crate::harness::{STR_SOURCE, compile_sources_and_run, compile_sources_expect_err};
#[cfg(unix)]
use crate::harness::{compile_source_expect_signal, compile_sources_expect_signal};

const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");
const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");

fn run(name: &str, source: &str) {
    assert_eq!(
        compile_sources_and_run(name, source, &[Path::new(ARR_SOURCE)]),
        0,
        "{name}"
    );
}

#[test]
fn array_examples_build_and_run() {
    let arr = Path::new(ARR_SOURCE);
    let stack_sources: &[&Path] = &[arr];
    let heap_sources: &[&Path] = &[arr, Path::new(MEMORY_SOURCE)];
    for (name, source, modules) in [
        (
            "arr_stack",
            include_str!("../../docs/examples/arr_stack.brf"),
            stack_sources,
        ),
        (
            "arr_heap",
            include_str!("../../docs/examples/arr_heap.brf"),
            heap_sources,
        ),
        (
            "arr_algorithms",
            include_str!("../../docs/examples/arr_algorithms.brf"),
            heap_sources,
        ),
    ] {
        assert_eq!(compile_sources_and_run(name, source, modules), 0, "{name}");
    }
}

#[test]
fn constructs_views_and_returns_writable_element_refs() {
    run(
        "std_arr_refs",
        r#"
use std.Arr
use std.Arr(int) as IntArr

fn main(): int {
    let empty: IntArr.t = IntArr.empty()
    if IntArr.len(empty) != 0 || !IntArr.is_empty(empty) || empty.data.adr != null { ret 1 }

    ref raw: int = @stack(int, 4)
    let values: IntArr.t = Arr(int).from(raw, 4)
    if IntArr.len(values) != 4 || IntArr.is_empty(values) || values.data.adr != raw.adr { ret 2 }
    IntArr.fill(values, 10)
    for i: ulng in 0..4 {
        if IntArr.at(values, i) != 10 { ret 3 }
    }
    IntArr.at(values, 2) = 40
    IntArr.at(values, 2) += 2
    ref slot: int = IntArr.at(values, 2)
    if slot != 42 || IntArr.at(values, 2).adr != raw.adr + 2 { ret 4 }
    IntArr.first(values) = 17
    IntArr.last(values) = 38
    if IntArr.at(values, 0) != 17 || IntArr.at(values, 3) != 38 { ret 5 }

    let local: int = 5
    let single: IntArr.t = IntArr.from(local, 1)
    IntArr.first(single) += 1
    if local != 6 || IntArr.last(single).adr != local.adr { ret 6 }
    let zero_length: IntArr.t = IntArr.from(local, 0)
    if !IntArr.is_empty(zero_length) || zero_length.data.adr != null { ret 7 }
    let zero_stack: IntArr.t = IntArr.from(@stack(int, 0), 0)
    if !IntArr.is_empty(zero_stack) || zero_stack.data.adr != null { ret 8 }
    0
}
"#,
    );
}

#[test]
fn wraps_runtime_stack_allocations_including_zero() {
    run(
        "std_arr_runtime_stack",
        r#"
use std.Arr(byt) as Bytes
use std.Arr(dbl) as Doubles

fn check(count: ulng): int {
    ref byte_data: byt = @stack(byt, count)
    ref double_data: dbl = @stack(dbl, count)
    let bytes: Bytes.t = Bytes.from(byte_data, count)
    let doubles: Doubles.t = Doubles.from(double_data, count)
    if Bytes.len(bytes) != count || Doubles.len(doubles) != count { ret 1 }

    Bytes.fill(bytes, 250)
    Doubles.fill(doubles, 1.25)
    if count == 0 {
        if byte_data.adr != null || double_data.adr != null { ret 2 }
        if !Bytes.is_empty(bytes) || bytes.data.adr != null { ret 3 }
        if !Doubles.is_empty(doubles) || doubles.data.adr != null { ret 4 }
        ret 0
    }

    Bytes.last(bytes) = 230
    Doubles.last(doubles) = 2.5
    for i: ulng in 0..count - 1 {
        if Bytes.at(bytes, i) != 250 || Doubles.at(doubles, i) != 1.25 { ret 5 }
    }
    ref last_byte: byt = byte_data.adr + (count - 1)
    ref last_double: dbl = double_data.adr + (count - 1)
    if last_byte != 230 || last_double != 2.5 { ret 6 }
    0
}

fn main(): int {
    let empty_result: int = check(0)
    if empty_result != 0 { ret empty_result }
    check(5)
}
"#,
    );
}

#[test]
fn supports_structs_and_strings() {
    assert_eq!(
        compile_sources_and_run(
            "std_arr_struct_and_str",
            r#"
type Point[x: int, y: int]
use std.Arr(Point) as Points
use std.Str
mod StrArr = std.Arr(Str)

fn main(): int {
    let points: Points.t = Points.from(@stack(Point, 2), 2)
    Points.fill(points, Point[10, 20])
    Points.at(points, 1).x += 5
    Points.at(points, 1).y = 42
    Points.swap(points, 0, 1)
    ref first: Point = Points.first(points)
    ref last: Point = Points.last(points)
    if first.x != 15 || first.y != 42 || last.x != 10 || last.y != 20 { ret 1 }

    let strings: StrArr.t = StrArr.from(@stack(Str, 3), 3)
    StrArr.fill(strings, "middle")
    StrArr.first(strings) = "start"
    StrArr.last(strings) = "end"
    let copy: StrArr.t = StrArr.from(@stack(Str, 3), 3)
    StrArr.copy_from(copy, strings)
    StrArr.reverse(copy)
    if !StrArr.first(copy).eq("end") || !StrArr.at(copy, 1).eq("middle") { ret 2 }
    if !StrArr.last(copy).eq("start") || !StrArr.first(strings).eq("start") { ret 3 }
    0
}
"#,
            &[Path::new(ARR_SOURCE), Path::new(STR_SOURCE)],
        ),
        0
    );
}

#[test]
fn slices_share_storage_and_canonicalize_empty_ranges() {
    run(
        "std_arr_slice",
        r#"
use std.Arr(int) as IntArr

fn is_canonical_empty(ref values: IntArr.t): bln {
    IntArr.is_empty(values) && values.data.adr == null
}

fn main(): int {
    let values: IntArr.t = IntArr.from(@stack(int, 5), 5)
    IntArr.fill(values, 19)
    let middle: IntArr.t = IntArr.slice(values, 1, 4)
    if IntArr.len(middle) != 3 || middle.data.adr != IntArr.at(values, 1).adr { ret 1 }
    IntArr.fill(middle, 42)
    if IntArr.at(values, 0) != 19 || IntArr.at(values, 4) != 19 { ret 2 }
    for i: ulng in 1..4 {
        if IntArr.at(values, i) != 42 { ret 3 }
    }
    IntArr.at(values, 2) = 55
    if IntArr.at(middle, 1) != 55 { ret 4 }

    let at_start: IntArr.t = IntArr.slice(values, 0, 0)
    let at_middle: IntArr.t = IntArr.slice(values, 2, 2)
    let at_end: IntArr.t = IntArr.slice(values, 5, 5)
    if !is_canonical_empty(at_start) { ret 5 }
    if !is_canonical_empty(at_middle) { ret 6 }
    if !is_canonical_empty(at_end) { ret 7 }
    0
}
"#,
    );
}

#[test]
fn copies_disjoint_identical_and_overlapping_views() {
    run(
        "std_arr_copy",
        r#"
use std.Arr(int) as IntArr

fn seed(ref values: IntArr.t) {
    for i: ulng in 0..IntArr.len(values) {
        IntArr.at(values, i) = @convert(int, i) + 1
    }
}

fn main(): int {
    let values: IntArr.t = IntArr.from(@stack(int, 5), 5)
    let copy: IntArr.t = IntArr.from(@stack(int, 5), 5)
    seed(values)
    IntArr.copy_from(copy, values)
    let same: IntArr.t = IntArr.slice(copy, 0, 5)
    IntArr.copy_from(copy, same)
    for i: ulng in 0..5 {
        if IntArr.at(copy, i) != @convert(int, i) + 1 { ret 1 }
    }
    let empty: IntArr.t = IntArr.empty()
    IntArr.copy_from(empty, empty)

    let left: IntArr.t = IntArr.slice(values, 0, 4)
    let right: IntArr.t = IntArr.slice(values, 1, 5)
    IntArr.copy_from(left, right)
    for i: ulng in 0..4 {
        if IntArr.at(values, i) != @convert(int, i) + 2 { ret 2 }
    }
    if IntArr.last(values) != 5 { ret 3 }

    seed(values)
    IntArr.copy_from(right, left)
    if IntArr.first(values) != 1 { ret 4 }
    for i: ulng in 1..5 {
        if IntArr.at(values, i) != @convert(int, i) { ret 5 }
    }
    0
}
"#,
    );
}

#[test]
fn swaps_elements_and_reverses_views_of_varying_lengths() {
    run(
        "std_arr_swap_reverse",
        r#"
use std.Arr(int) as IntArr

fn main(): int {
    let empty: IntArr.t = IntArr.empty()
    IntArr.reverse(empty)
    if !IntArr.is_empty(empty) || empty.data.adr != null { ret 1 }
    let item: int = 42
    let single: IntArr.t = IntArr.from(item, 1)
    IntArr.swap(single, 0, 0)
    IntArr.reverse(single)
    if item != 42 { ret 2 }

    let odd: IntArr.t = IntArr.from(@stack(int, 5), 5)
    for i: ulng in 0..5 {
        IntArr.at(odd, i) = @convert(int, i) + 1
    }
    IntArr.reverse(odd)
    for i: ulng in 0..5 {
        if IntArr.at(odd, i) != 5 - @convert(int, i) { ret 3 }
    }

    let even: IntArr.t = IntArr.slice(odd, 0, 4)
    IntArr.reverse(even)
    for i: ulng in 0..4 {
        if IntArr.at(even, i) != @convert(int, i) + 2 { ret 4 }
    }
    if IntArr.last(odd) != 1 { ret 5 }
    0
}
"#,
    );
}

#[test]
fn wraps_heap_storage_with_both_std_modules_linked() {
    assert_eq!(
        compile_sources_and_run(
            "std_arr_heap",
            r#"
use std.memory as mem
use std.Arr(int) as IntArr

fn main(): int {
    ref raw: byt = mem.alloc_zeroed(4, @size(int))
    if raw.adr == null { ret 1 }
    ref data: int = @cast(int, raw.adr)
    let values: IntArr.t = IntArr.from(data, 4)
    if IntArr.len(values) != 4 || IntArr.last(values) != 0 { ret 2 }
    IntArr.fill(values, 5)
    IntArr.at(values, 2) += 40
    ref third: int = data.adr + 2
    if data != 5 || third != 45 { ret 3 }
    mem.free(raw)
    0
}
"#,
            &[Path::new(ARR_SOURCE), Path::new(MEMORY_SOURCE)],
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn invalid_view_operations_trap() {
    let trap_signal =
        compile_source_expect_signal("std_arr_trap_signal", "fn main(): int { @trap() }");
    for (name, operation) in [
        ("from_null", "IntArr.from(null, 1)"),
        ("at_empty", "IntArr.at(empty, 0) = 1"),
        ("at_len", "IntArr.at(single, 1) = 1"),
        ("first_empty", "IntArr.first(empty) = 1"),
        ("last_empty", "IntArr.last(empty) = 1"),
        ("slice_reversed", "IntArr.slice(single, 1, 0)"),
        ("slice_end_oob", "IntArr.slice(single, 0, 2)"),
        ("slice_empty_oob", "IntArr.slice(single, 2, 2)"),
        ("copy_length_mismatch", "IntArr.copy_from(empty, single)"),
        ("swap_a_oob", "IntArr.swap(single, 1, 0)"),
        ("swap_b_oob", "IntArr.swap(single, 0, 1)"),
        ("swap_same_oob", "IntArr.swap(single, 1, 1)"),
    ] {
        let source = format!(
            r#"
use std.Arr(int) as IntArr

fn main(): int {{
    let item: int = 42
    let single: IntArr.t = IntArr.from(item, 1)
    let empty: IntArr.t = IntArr.empty()
    {operation}
    0
}}
"#,
        );
        assert_eq!(
            compile_sources_expect_signal(
                &format!("std_arr_{name}"),
                &source,
                &[Path::new(ARR_SOURCE)],
            ),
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
use std.Arr({element}) as ZeroArr

fn main(): int {{
    let empty: ZeroArr.t = ZeroArr.empty()
    0
}}
"#,
        );
        let err = compile_sources_expect_err(
            &format!("std_arr_{name}"),
            &source,
            &[Path::new(ARR_SOURCE)],
        );
        assert!(
            err.contains(&format!(
                "cannot create reference to zero-sized type `{element}`"
            )),
            "{name}: {err}"
        );
    }
}
