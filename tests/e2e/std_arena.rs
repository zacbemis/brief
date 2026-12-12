use std::path::Path;

use crate::harness::{
    compile_source_expect_signal, compile_sources_and_run, compile_sources_expect_err,
    compile_sources_expect_signal, compile_sources_with_c_helper_and_run,
};

const ARENA_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arena.brf");
const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");
const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");

fn arena_sources() -> [&'static Path; 3] {
    [
        Path::new(ARENA_SOURCE),
        Path::new(ARR_SOURCE),
        Path::new(MEMORY_SOURCE),
    ]
}

fn run(name: &str, source: &str) {
    assert_eq!(
        compile_sources_and_run(name, source, &arena_sources()),
        0,
        "{name}"
    );
}

#[test]
fn keeps_typed_values_alive_across_chunk_growth() {
    run(
        "std_arena_growth",
        r#"
use std.Arena
use std.Arr

type Node [
    value: lng
    ref next: Node
]

fn main(): int {
    let arena: Arena.t = Arena.new()

    // Far more than one 4 KiB chunk, so the list spans several chunks.
    ref list: Node = null
    for i: lng in 0..2000 {
        ref node: Node = arena.create(Node)()
        node = Node[i, list.adr]
        list.adr = node.adr
    }
    let xs: Arr(int).t = arena.alloc_array(int)(5000)
    for i: ulng in 0..5000 {
        xs.(i) = @convert(int, i) * 3
    }

    let expected: lng = 1999
    ref cursor: Node = list.adr
    for cursor.adr != null {
        if cursor.value != expected { ret 2 }
        expected -= 1
        cursor.adr = cursor.next.adr
    }
    if expected != -1 { ret 3 }
    for i: ulng in 0..5000 {
        if xs.(i) != @convert(int, i) * 3 { ret 4 }
    }

    arena.free()
    arena.free()
    0
}
"#,
    );
}

#[test]
fn bumps_contiguously_and_reuses_storage_after_reset() {
    run(
        "std_arena_bump_reset",
        r#"
use std.Arena

fn main(): int {
    let arena: Arena.t = Arena.with_capacity(64)
    ref first: byt = Arena.alloc(arena, 3, 1)
    ref second: byt = Arena.alloc(arena, 5, 1)
    if first.adr == null || second.adr != first.adr + 3 { ret 1 }
    ref rest: byt = Arena.alloc(arena, 56, 1)
    if rest.adr != first.adr + 8 { ret 2 }
    // The initial chunk is exactly full, so this must come from a new chunk.
    ref spill: byt = Arena.alloc(arena, 1, 1)
    if spill.adr == null || spill.adr == first.adr + 64 { ret 3 }

    for i: ulng in 0..16 {
        ref dirty: byt = spill.adr + i
        dirty = 255
    }
    arena.reset()
    ref reused: byt = Arena.alloc_zeroed(arena, 16, 1)
    if reused.adr != spill.adr { ret 4 }
    for i: ulng in 0..16 {
        ref slot: byt = reused.adr + i
        if slot != 0 { ret 5 }
    }

    if Arena.alloc(arena, 0, 8).adr != null { ret 6 }
    if arena.alloc_array(lng)(0).len() != 0 { ret 7 }
    arena.free()

    let lazy: Arena.t = Arena.new()
    lazy.reset()
    lazy.free()
    0
}
"#,
    );
}

#[test]
fn honors_requested_alignment() {
    assert_eq!(
        compile_sources_with_c_helper_and_run(
            "std_arena_alignment",
            r#"
use std.Arena

extern fn is_aligned(ref ptr: byt, align: ulng): int

fn main(): int {
    let arena: Arena.t = Arena.new()
    let align: ulng = 1
    for align <= 4096 {
        // An odd-sized allocation first forces padding before the aligned one.
        Arena.alloc(arena, 1, 1)
        ref raw: byt = Arena.alloc(arena, 3, align)
        if is_aligned(raw, align) != 1 { ret 1 }
        align *= 2
    }

    Arena.alloc(arena, 1, 1)
    ref wide: lng = arena.create(lng)()
    if is_aligned(@cast(byt, wide.adr), @align(lng)) != 1 { ret 2 }
    arena.free()
    0
}
"#,
            &arena_sources(),
            r#"
#include <stddef.h>
#include <stdint.h>

int is_aligned(const void *ptr, size_t align) {
    return ptr != NULL && (uintptr_t)ptr % align == 0;
}
"#,
        ),
        0
    );
}

#[cfg(unix)]
#[test]
fn invalid_requests_trap() {
    let trap_signal =
        compile_source_expect_signal("std_arena_trap_signal", "fn main(): int { @trap() }");
    for (name, operation) in [
        ("zero_align", "Arena.alloc(arena, 8, 0)"),
        ("non_power_of_two_align", "Arena.alloc(arena, 8, 12)"),
        ("size_overflow", "Arena.alloc(arena, max, 8)"),
        ("array_overflow", "arena.alloc_array(int)(wrap_count)"),
        ("with_capacity_overflow", "Arena.with_capacity(max)"),
    ] {
        let source = format!(
            r#"
use std.Arena

fn main(): int {{
    let arena: Arena.t = Arena.new()
    let max: ulng = 18446744073709551615
    // Multiplication by @size(int) would wrap to 4.
    let wrap_count: ulng = 4611686018427387905
    {operation}
    arena.free()
    0
}}
"#,
        );
        assert_eq!(
            compile_sources_expect_signal(&format!("std_arena_{name}"), &source, &arena_sources()),
            trap_signal,
            "{name}"
        );
    }
}

#[test]
fn hides_chunk_internals() {
    for (name, operation, expected) in [
        (
            "head",
            "arena.head.adr == null",
            "field `head` of `std.Arena.t` is private",
        ),
        (
            "used",
            "arena.used == 0",
            "field `used` of `std.Arena.t` is private",
        ),
        (
            "align_up",
            "Arena.align_up(3, 4) == 4",
            "`std.Arena.align_up` is private",
        ),
    ] {
        let source = format!(
            r#"
use std.Arena

fn main(): int {{
    let arena: Arena.t = Arena.new()
    if {operation} {{ ret 1 }}
    0
}}
"#,
        );
        let err =
            compile_sources_expect_err(&format!("std_arena_{name}"), &source, &arena_sources());
        assert!(err.contains(expected), "{name}: {err}");
    }
}
