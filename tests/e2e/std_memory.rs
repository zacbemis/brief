use std::path::Path;

use crate::harness::{compile_sources_and_run, compile_sources_with_c_helper_and_run};

const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");

fn run(name: &str, source: &str) {
    assert_eq!(
        compile_sources_and_run(name, source, &[Path::new(MEMORY_SOURCE)]),
        0
    );
}

#[test]
fn allocates_records_and_zeroed_arrays() {
    run(
        "std_memory_alloc",
        r#"
use std.memory
use std.memory as mem

type Pair [
    left: int
    right: int
]

fn main(): int {
    ref raw: byt = memory.alloc(@size(Pair))
    if raw.adr == null { ret 1 }
    ref pair: Pair = @cast(Pair, raw.adr)
    pair = Pair[40, 2]
    if pair.left != 40 || pair.right != 2 { ret 2 }
    mem.free(raw)

    ref values: byt = mem.alloc_array(3, @size(int))
    if values.adr == null { ret 3 }
    ref first: int = @cast(int, values.adr)
    ref last: int = first.adr + 2
    first = 789
    last = 456
    if first != 789 || last != 456 { ret 4 }
    mem.free(values)

    ref zeroed: byt = mem.alloc_zeroed(3, @size(Pair))
    if zeroed.adr == null { ret 5 }
    for i: ulng in 0..3 {
        ref item: Pair = @cast(Pair, zeroed.adr) + i
        if item.left != 0 || item.right != 0 { ret 6 }
    }
    mem.free(zeroed)
    0
}
"#,
    );
}

#[test]
fn reallocates_without_losing_data() {
    run(
        "std_memory_realloc",
        r#"
use std.memory as mem

fn main(): int {
    ref ptr: byt = mem.realloc(null, @size(lng))
    if ptr.adr == null { ret 1 }
    ref first: lng = @cast(lng, ptr.adr)
    first = 123456789

    ref grown: byt = mem.realloc(ptr, 256)
    if grown.adr == null { ret 2 }
    first.adr = @cast(lng, grown.adr)
    if first != 123456789 { ret 3 }
    ref end: byt = grown.adr + 255
    end = 201

    ref shrunk: byt = mem.realloc(grown, @size(lng))
    if shrunk.adr == null { ret 4 }
    first.adr = @cast(lng, shrunk.adr)
    if first != 123456789 { ret 5 }
    // A size greater than PTRDIFF_MAX must fail without freeing shrunk.
    ref failed: byt = mem.realloc(shrunk, 18446744073709551615)
    if failed.adr != null || first != 123456789 { ret 6 }
    ref empty: byt = mem.realloc(shrunk, 0)
    if empty.adr != null { ret 7 }

    ref array: byt = mem.realloc_array(null, 2, @size(lng))
    if array.adr == null { ret 8 }
    first.adr = @cast(lng, array.adr)
    ref second: lng = first.adr + 1
    first = 87654321
    second = 98765432

    ref larger: byt = mem.realloc_array(array, 17, @size(lng))
    if larger.adr == null { ret 9 }
    first.adr = @cast(lng, larger.adr)
    second.adr = first.adr + 1
    if first != 87654321 || second != 98765432 { ret 10 }

    ref smaller: byt = mem.realloc_array(larger, 1, @size(lng))
    if smaller.adr == null { ret 11 }
    first.adr = @cast(lng, smaller.adr)
    if first != 87654321 { ret 12 }
    mem.free(smaller)
    0
}
"#,
    );
}

#[test]
fn rejects_zero_sizes_and_overflow() {
    run(
        "std_memory_zero_and_overflow",
        r#"
use std.memory as mem

fn main(): int {
    ref zero: byt = mem.alloc(0)
    ref zero_count: byt = mem.alloc_zeroed(0, 8)
    ref zero_size: byt = mem.alloc_zeroed(8, 0)
    ref empty_count: byt = mem.alloc_array(0, 8)
    ref empty_size: byt = mem.alloc_array(8, 0)
    ref empty_realloc: byt = mem.realloc(null, 0)
    if zero.adr != null || zero_count.adr != null || zero_size.adr != null { ret 1 }
    if empty_count.adr != null || empty_size.adr != null || empty_realloc.adr != null { ret 2 }
    mem.free(null)

    // This product would wrap to 2 without an overflow check.
    let count: ulng = 9223372036854775809
    ref overflow_zeroed: byt = mem.alloc_zeroed(count, 2)
    ref overflow_array: byt = mem.alloc_array(count, 2)
    if overflow_zeroed.adr != null || overflow_array.adr != null { ret 3 }

    ref ptr: byt = mem.alloc_array(2, 4)
    if ptr.adr == null { ret 4 }
    ptr = 99
    ref overflow_realloc: byt = mem.realloc_array(ptr, count, 2)
    if overflow_realloc.adr != null || ptr != 99 { ret 5 }
    ref zero_count_realloc: byt = mem.realloc_array(ptr, 0, count)
    if zero_count_realloc.adr != null { ret 6 }

    ref other: byt = mem.alloc(1)
    if other.adr == null { ret 7 }
    ref zero_size_realloc: byt = mem.realloc_array(other, count, 0)
    if zero_size_realloc.adr != null { ret 8 }
    0
}
"#,
    );
}

#[test]
fn validates_and_rounds_aligned_allocations() {
    assert_eq!(
        compile_sources_with_c_helper_and_run(
            "std_memory_aligned",
            r#"
use std.memory as mem

extern fn is_aligned(ref ptr: byt, align: ulng): int

fn main(): int {
    ref tiny: byt = mem.alloc_aligned(1, 1)
    if is_aligned(tiny, @size(ref byt)) != 1 { ret 1 }
    tiny = 42
    mem.free(tiny)

    ref exact: byt = mem.alloc_aligned(64, 64)
    if is_aligned(exact, 64) != 1 { ret 2 }
    mem.free(exact)

    ref rounded: byt = mem.alloc_aligned(4101, 4096)
    if is_aligned(rounded, 4096) != 1 { ret 3 }
    ref last: byt = rounded.adr + 4100
    last = 250
    mem.free(rounded)

    ref zero_size: byt = mem.alloc_aligned(0, 64)
    ref zero_align: byt = mem.alloc_aligned(32, 0)
    ref invalid_small: byt = mem.alloc_aligned(32, 6)
    ref invalid_large: byt = mem.alloc_aligned(32, 48)
    ref overflow: byt = mem.alloc_aligned(18446744073709551615, 64)
    if zero_size.adr != null || zero_align.adr != null { ret 4 }
    if invalid_small.adr != null || invalid_large.adr != null { ret 5 }
    if overflow.adr != null { ret 6 }
    0
}
"#,
            &[Path::new(MEMORY_SOURCE)],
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
