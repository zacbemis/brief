#[cfg(unix)]
use crate::harness::compile_source_expect_signal;
use crate::harness::{compile_source_and_run, compile_source_expect_err};

fn run(name: &str, source: &str) {
    assert_eq!(compile_source_and_run(name, source), 0, "{name}");
}

#[test]
fn map_adds_replaces_indexes_and_removes_by_key() {
    run(
        "std_map_basics",
        r#"
use std.Map
use std.Str

fn main(): int {
    let ages: Map(Str, int) = Map(Str, int).new()
    if ages.len() != 0 || !ages.is_empty() || ages.cap() != 0 || ages.has("ann") { ret 1 }

    ages.add("ann", 31)
    ages.add("bob", 42)
    ages.add("cat", 7)
    ages.add("ann", 32)
    if ages.len() != 3 || ages.("ann") != 32 || ages.("bob") != 42 { ret 2 }
    if !ages.has("cat") || ages.has("dan") || ages.has("") { ret 3 }

    ages.("bob") += 1
    if ages.("bob") != 43 { ret 4 }

    // Entries keep insertion order until a removal swaps the last entry into the hole.
    if ages.key_at(0) != "ann" || ages.key_at(2) != "cat" || ages.values().(1) != 43 { ret 5 }
    if ages.remove("ann") != 32 || ages.len() != 2 || ages.has("ann") { ret 6 }
    if ages.key_at(0) != "cat" || ages.values().(0) != 7 || ages.key_at(1) != "bob" { ret 7 }

    for i: ulng in 0..ages.len() {
        ages.values().(i) *= 2
    }
    if ages.("cat") != 14 || ages.("bob") != 86 { ret 8 }

    ages.free()
    if ages.len() != 0 || ages.cap() != 0 || ages.has("bob") { ret 9 }
    ages.free()
    0
}
"#,
    );
}

#[test]
fn set_deduplicates_literals_and_supports_membership() {
    run(
        "std_set_basics",
        r#"
use std.Set
use std.Str

fn main(): int {
    let seen: Set(int) = [3, 1, 3, 2, 1]
    if seen.len() != 3 || !seen.has(1) || !seen.has(2) || !seen.has(3) || seen.has(4) { ret 1 }
    if seen.value_at(0) != 3 || seen.value_at(1) != 1 || seen.value_at(2) != 2 { ret 2 }

    seen.add(2)
    seen.add(-5)
    if seen.len() != 4 || !seen.has(-5) { ret 3 }
    if seen.remove(3) != 3 || seen.has(3) || seen.len() != 3 { ret 4 }

    let empty: Set(Str) = []
    if !empty.is_empty() || empty.cap() != 0 { ret 5 }
    let words: Set(Str) = ["a", "b", "a"]
    if words.len() != 2 || !words.has("b") { ret 6 }

    seen.free()
    words.free()
    0
}
"#,
    );
}

#[test]
fn collections_share_lifecycle_operations() {
    run(
        "std_hash_lifecycle",
        r#"
use std.Map
use std.Set

fn main(): int {
    let map: Map(lng, bln) = Map(lng, bln).with_capacity(10)
    let set: Set(lng) = Set(lng).with_capacity(10)
    if map.cap() < 10 || set.cap() < 10 { ret 1 }
    let reserved: ulng = map.cap()
    for i: lng in 0..@convert(lng, reserved) {
        map.add(i * 1000003, i % 2 == 0)
        set.add(i * 1000003)
    }
    if map.cap() != reserved || set.cap() != reserved { ret 2 }

    map.add(-1, true)
    set.add(-1)
    if map.cap() <= reserved || set.cap() <= reserved { ret 3 }

    map.reserve(100)
    set.reserve_exact(100)
    if map.cap() < map.len() + 100 || set.cap() < set.len() + 100 { ret 4 }

    let map_copy: Map(lng, bln) = map.clone()
    let set_copy: Set(lng) = set.clone()
    map.clear()
    set.clear()
    if map.len() != 0 || set.len() != 0 || map.has(0) || set.has(0) || map.cap() == 0 { ret 5 }
    if map_copy.len() != reserved + 1 || !map_copy.(0) || map_copy.(1000003) { ret 6 }
    if set_copy.len() != reserved + 1 || !set_copy.has(-1) { ret 7 }

    map.add_all(map_copy)
    map.add_all(map)
    set.add_all(set_copy)
    set.add_all(set)
    if map.len() != reserved + 1 || set.len() != reserved + 1 || !map.(-1) { ret 8 }

    map.shrink_to_fit()
    set.shrink_to_fit()
    if map.cap() < map.len() || set.cap() < set.len() || !map.has(2000006) { ret 9 }
    map.clear()
    map.shrink_to_fit()
    if map.cap() != 0 { ret 10 }

    map.free()
    set.free()
    map_copy.free()
    set_copy.free()
    0
}
"#,
    );
}

#[test]
fn custom_keys_use_their_hash_and_eq_contracts() {
    run(
        "std_hash_custom_keys",
        r#"
use std.Map
use std.Set

// Case-insensitive ASCII letters: equal keys must hash equally.
mod Letter: @Eq & @Hash {
    pub type Letter [pub code: byt]

    pub fn lower(self: Letter): byt {
        if self.code >= 65 && self.code <= 90 { self.code + 32 } else { self.code }
    }
    pub fn @eq(self: Letter, other: Letter): bln { lower(self) == lower(other) }
    pub fn @hash(self: Letter): ulng { @hash(lower(self)) }
}

mod Point: @Eq & @Hash {
    pub type Point [pub x: int, pub y: int]

    pub fn @eq(self: Point, other: Point): bln { self.x == other.x && self.y == other.y }
    pub fn @hash(self: Point): ulng { @hash(self.x) * 31 + @hash(self.y) }
}

fn main(): int {
    let letters: Set(Letter) = [Letter[65], Letter[97], Letter[66]]
    if letters.len() != 2 || !letters.has(Letter[98]) { ret 1 }
    if letters.remove(Letter[97]).code != 65 { ret 2 }

    let grid: Map(Point, int) = Map(Point, int).new()
    for x: int in 0..20 {
        for y: int in 0..20 {
            grid.add(Point[x, y], x * 100 + y)
        }
    }
    if grid.len() != 400 || grid.(Point[7, 3]) != 703 || grid.has(Point[3, 20]) { ret 3 }
    let first: Point = grid.key_at(0)
    first.x = 30
    if grid.key_at(0).x != 0 || !grid.has(Point[0, 0]) || grid.has(first) { ret 4 }

    letters.free()
    grid.free()
    0
}
"#,
    );
}

// Random operations checked against a direct-indexed shadow table. The colliding key type
// forces long probe chains, exercising backward-shift deletion across wrapped slots.
#[test]
fn randomized_operations_match_shadow_table() {
    for (name, key_ty, key, unwrap, range, steps) in [
        ("std_hash_random_int", "int", "{k}", "", 3000, 200_000),
        (
            "std_hash_random_colliding",
            "Bucketed",
            "Bucketed[{k}]",
            ".v",
            300,
            40_000,
        ),
    ] {
        let wrap = |k: &str| key.replace("{k}", k);
        let (key_k, key_i) = (wrap("key"), wrap("i"));
        let source = format!(
            r#"
use std.Map
use std.Set
use std.Vec

mod Bucketed: @Eq & @Hash {{
    pub type Bucketed [pub v: int]
    pub fn @eq(self: Bucketed, other: Bucketed): bln {{ self.v == other.v }}
    pub fn @hash(self: Bucketed): ulng {{ @convert(ulng, self.v % 7) }}
}}

fn main(): int {{
    let map: Map({key_ty}, lng) = Map({key_ty}, lng).new()
    let set: Set({key_ty}) = Set({key_ty}).new()
    let present: Vec(bln) = Vec(bln).new()
    let shadow: Vec(lng) = Vec(lng).new()
    let range: int = {range}
    for 0..range {{
        present.add(false)
        shadow.add(0)
    }}
    let seed: ulng = 12345
    let count: ulng = 0
    for step: int in 0..{steps} {{
        seed = seed * 6364136223846793005 + 1442695040888963407
        let r: ulng = seed / 4294967296
        let key: int = @convert(int, r % @convert(ulng, range))
        let slot: ulng = @convert(ulng, key)
        let op: ulng = (r / 4096) % 10
        // Alternate phases that favor growth and shrinkage.
        let grow: bln = (step / ({steps} / 8)) % 2 == 0
        if op < 5 || (grow && op < 8) {{
            map.add({key_k}, @convert(lng, step))
            set.add({key_k})
            if !present.(slot) {{ count += 1 }}
            present.(slot) = true
            shadow.(slot) = @convert(lng, step)
        }} else if op < 9 {{
            if present.(slot) {{
                if map.remove({key_k}) != shadow.(slot) {{ ret 1 }}
                if set.remove({key_k}){unwrap} != key {{ ret 2 }}
                present.(slot) = false
                count -= 1
            }}
        }} else if map.has({key_k}) != present.(slot) || set.has({key_k}) != present.(slot) {{
            ret 3
        }} else if present.(slot) && map.({key_k}) != shadow.(slot) {{
            ret 4
        }}
        if map.len() != count || set.len() != count || map.len() > map.cap() {{ ret 5 }}
        if step % 9973 == 0 {{
            map.shrink_to_fit()
            set.shrink_to_fit()
        }}
    }}
    for i: int in 0..range {{
        let slot: ulng = @convert(ulng, i)
        if map.has({key_i}) != present.(slot) || set.has({key_i}) != present.(slot) {{ ret 6 }}
        if present.(slot) && map.({key_i}) != shadow.(slot) {{ ret 7 }}
    }}
    for i: ulng in 0..map.len() {{
        let slot: ulng = @convert(ulng, map.key_at(i){unwrap})
        if !present.(slot) || map.values().(i) != shadow.(slot) {{ ret 8 }}
    }}
    map.free()
    set.free()
    present.free()
    shadow.free()
    0
}}
"#
        );
        run(name, &source);
    }
}

#[test]
fn rejects_key_types_without_hash() {
    for (name, decl, expected) in [
        (
            "float",
            "let m: Map(dbl, int) = Map(dbl, int).new()",
            "`dbl` does not satisfy `@Hash` required by type parameter `K` of `std.Map`",
        ),
        (
            "struct",
            "let s: Set(Plain) = Set(Plain).new()",
            "`Plain` does not satisfy `@Hash` required by type parameter `T` of `std.Set`",
        ),
        (
            "table",
            "let t: std.HashTable(int) = std.HashTable(int).new()",
            "`std.HashTable` is private",
        ),
    ] {
        let source = format!(
            "use std.Map\nuse std.Set\ntype Plain [v: int]\nfn main(): int {{\n    {decl}\n    0\n}}\n"
        );
        let err = compile_source_expect_err(&format!("std_hash_reject_{name}"), &source);
        assert!(err.contains(expected), "{name}: {err}");
    }
}

#[cfg(unix)]
#[test]
fn missing_keys_and_out_of_bounds_traversal_trap() {
    let trap_signal =
        compile_source_expect_signal("std_hash_trap_signal", "fn main(): int { @trap() }");
    for (name, operation) in [
        ("index_missing", "map.(2)"),
        ("index_empty", "Map(int, int).new().(0)"),
        ("map_remove_missing", "map.remove(2)"),
        ("set_remove_missing", "set.remove(2)"),
        ("remove_twice", "map.remove(1) + map.remove(1)"),
        ("map_key_at_out_of_bounds", "map.key_at(1)"),
        ("set_value_at_out_of_bounds", "set.value_at(1)"),
    ] {
        let source = format!(
            r#"
use std.Map
use std.Set

fn main(): int {{
    let map: Map(int, int) = Map(int, int).new()
    map.add(1, 10)
    let set: Set(int) = [1]
    {operation}
}}
"#,
        );
        assert_eq!(
            compile_source_expect_signal(&format!("std_hash_{name}"), &source),
            trap_signal,
            "{name}"
        );
    }
}
