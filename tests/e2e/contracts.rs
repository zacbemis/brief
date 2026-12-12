use std::path::Path;

use crate::harness::{
    compile_source_and_run, compile_source_expect_err, compile_sources_and_run,
    compile_with_str_and_run,
};

#[test]
fn const_collections_allow_access_to_elements_not_the_header() {
    let source = r#"
use std.Arr
use std.Vec

type Holder [const array: Arr(int).t, const vector: Vec(int).t]

fn main(): int {
    let original: Vec(int).t = [11, 12]
    let holder: Holder = Holder[[3, 4], original]
    if holder.array.len() != 2 || holder.array.is_empty() { ret 1 }
    if holder.vector.len() != 2 || holder.vector.is_empty() || holder.vector.cap() < 2 { ret 2 }
    holder.array.(0) = 8
    holder.array.last() += 1
    holder.vector.0 += 9
    holder.vector.peek() = 30
    if holder.array.first() != 8 || holder.array.(1) != 5 { ret 3 }
    if original.(0) != 20 || original.(1) != 30 { ret 4 }
    original.free()
    0
}
"#;
    assert_eq!(compile_source_and_run("const_collection_views", source), 0);
    let invalid = source.replace("original.free()", "holder.vector.free()");
    let error = compile_source_expect_err("const_vector_header_mutation", &invalid);
    assert!(
        error.contains("cannot create reference to `const` field `vector`"),
        "{error}"
    );
}

#[test]
fn indexes_arr_and_vec_places_without_re_evaluating_the_receiver() {
    let std = |name| Path::new(env!("CARGO_MANIFEST_DIR")).join("std").join(name);
    let result = compile_sources_and_run(
        "collection_index_places",
        r#"
use std.Arr
use std.Vec

type Point[x: int]
fn scale(ref p: Point, factor: int) { p.x *= factor }

fn pick(ref values: Vec(int).t, ref hits: int): ref Vec(int).t {
    hits += 1
    values
}

fn set_or_return(ref a: Arr(int).t): int {
    a.({ ret 42 }) = 0
}

fn main(): int {
    let a: Arr(int).t = [1, 2, 3]
    let i: ulng = 1
    if a.0 != 1 || a.(0) != 1 || a.(i) != 2 || a.(i + 1) != 3 { ret 1 }
    a.(i) = 50
    a.(i) += 5
    a.0 = 99
    a.0 += 1
    if a.(1) != 55 || a.0 != 100 { ret 2 }
    a.adr.(i) += 1
    if a.(i) != 56 { ret 8 }
    ref first: int = a.0
    ref second: int = a.(i)
    if first.adr != a.0.adr || second.adr != a.(i).adr { ret 3 }
    if @size(a.(i)) != @size(int) || @align(a.0) != @align(int) || set_or_return(a) != 42 { ret 4 }

    let grid: Arr(Arr(int).t).t = [[1, 2], [3, 4]]
    if grid.0.1 != 2 || grid.(1).(0) != 3 { ret 5 }
    let pts: Arr(Point).t = [Point[16]]
    pts.(0).x += 5
    pts.(0).scale(2)
    if pts.0.x != 42 { ret 6 }

    let values: Vec(int).t = [12]
    let hits: int = 0
    pick(values, hits).(0) += 1
    let ok: bln = hits == 1 && values.0 == 13
    values.free()
    if ok { 0 } else { 7 }
}
"#,
        &[&std("arr.brf"), &std("vec.brf"), &std("memory.brf")],
    );
    assert_eq!(result, 0);
}

#[test]
fn indexes_by_string_keys_and_prefers_positional_fields_for_numeric_shorthand() {
    let result = compile_with_str_and_run(
        "custom_index_keys",
        r#"
use std.Str

mod Map(K: Any, T: Any): @Index(K, T) {
    type t[key: K, value: T]
    fn @index(self: t, key: K): T { self.value }
}

mod Record: @Index(ulng, int) {
    type t[int, value: int]
    fn @index(self: t, key: ulng): int { self.value + @convert(int, key) }
}

fn make(): Record.t { Record.t[1, 42] }

fn main(): int {
    let key: Str.t = "hello"
    let m: Map(Str.t, int).t = Map(Str.t, int).t[key, 42]
    if m.("hello") != 42 || m.(key) != 42 { ret 1 }
    let r: Record.t = make()
    r.0 = 7
    if r.0 != 7 || r.(0) != 42 || r.1 != 43 || make().(0) != 42 { ret 2 }
    0
}
"#,
    );
    assert_eq!(result, 0);
}

#[test]
fn compares_and_indexes_strings_with_contract_syntax() {
    let result = compile_with_str_and_run(
        "string_contract_operators",
        r#"
use std.Str

fn left_eq(s: Str.t): bln { { ret true } == s }
fn right_ne(s: Str.t): bln { s != { ret true } }
fn left_ord(s: Str.t): bln { { ret true } < s }
fn right_ord(s: Str.t): bln { s >= { ret true } }
fn index_with_return(s: Str.t): chr { s.({ ret '!' }) }

fn main(): int {
    let s: Str.t = "hello"
    let i: ulng = 1
    if s.0 != 'h' || s.(i) != 'e' || index_with_return(s) != '!' { ret 1 }
    if !(s == "hello" && "hello" == s && s != "world" && "world" != s) { ret 2 }
    if !(s < "z" && "a" < s && s <= "hello" && s >= "hello" && s > "a") { ret 3 }
    if !(left_eq(s) && right_ne(s) && left_ord(s) && right_ord(s)) { ret 4 }
    0
}
"#,
    );
    assert_eq!(result, 0);
}
