use std::path::Path;

#[cfg(unix)]
use crate::harness::compile_sources_expect_signal;
use crate::harness::{
    STR_SOURCE, compile_source_and_run, compile_sources_and_run, compile_sources_expect_err,
    compile_with_str_and_run,
};

const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");

#[test]
fn dispatches_to_a_user_defined_literal_constructor_without_the_stdlib() {
    let result = compile_source_and_run(
        "custom_string_literal",
        r#"
mod Tagged: @StrLiteral {
    type t [ first: byt, length_with_tag: ulng ]

    fn from_str(ref data: byt, length: ulng): t {
        t[data, length + 1]
    }
}

fn main(): int {
    let value: Tagged = "é\0🚀"
    if value.first == 195 && value.length_with_tag == 8 { 0 } else { 1 }
}
"#,
    );
    assert_eq!(result, 0);
}

#[test]
fn constructs_literals_and_reads_unicode_scalars() {
    let result = compile_with_str_and_run(
        "std_str_literals",
        r#"
use std.Str

fn greeting(): Str { "hello" }

fn main(): int {
    let empty: Str = Str.empty()
    let literal_empty: Str = ""
    let data: byt = 42
    let zero: Str = Str.from_str(data, 0)
    if empty.data.adr != null || !empty.is_empty() || empty.len() != 0 || empty.count() != 0 { ret 1 }
    if literal_empty.data.adr != null || !literal_empty.eq(empty) || zero.data.adr != null { ret 2 }
    if greeting().len() != 5 || greeting().is_empty() || greeting().at(1) != 'e' { ret 3 }

    let escaped: Str = "a\0b\n\t\r\\\""
    if escaped.len() != 8 || escaped.count() != 8 || escaped.byte_at(1) != 0 { ret 4 }
    if escaped.at(1) != '\0' || escaped.byte_at(3) != 10 || escaped.byte_at(4) != 9 { ret 5 }
    if escaped.byte_at(5) != 13 || escaped.byte_at(6) != 92 || escaped.byte_at(7) != 34 { ret 6 }

    let text: Str = "café €🚀"
    if text.len() != 13 || text.count() != 7 || text.data.adr == null { ret 7 }
    if text.at(0) != 'c' || text.at(3) != 'é' || text.at(4) != ' ' || text.at(5) != '€' || text.at(6) != '🚀' { ret 8 }
    if text.byte_at(3) != 195 || text.byte_at(4) != 169 || text.byte_at(12) != 128 { ret 9 }
    if !text.eq("caf\u{E9} \u{20AC}\u{1F680}") { ret 10 }
    0
}
"#,
    );
    assert_eq!(result, 0);
}

#[test]
fn validates_runtime_memory_and_byte_lists() {
    let std_path = |file| Path::new(env!("CARGO_MANIFEST_DIR")).join("std").join(file);
    let result = compile_sources_and_run(
        "std_str_runtime_and_collections",
        r#"
use std.Str
use std.Arr
use std.Vec
use std.memory

fn main(): int {
    let empty: Str = Str.from(null, 0)
    let zero: byt = 255
    let empty_buffer: Str = Str.from(zero, 0)
    if !empty.is_empty() || empty.data.adr != null || empty_buffer.data.adr != null { ret 1 }

    // Scalar boundaries: U+0080, U+07FF, U+0800, U+D7FF, U+E000, U+FFFF,
    // U+10000, and U+10FFFF.
    let raw_boundaries: Arr(byt) = [194, 128, 223, 191, 224, 160, 128, 237, 159, 191,
        238, 128, 128, 239, 191, 191, 240, 144, 128, 128, 244, 143, 191, 191]
    let boundaries: Str = Str.from(raw_boundaries.0, raw_boundaries.len())
    if boundaries.count() != 8 || boundaries.len() != 24 { ret 2 }
    if !boundaries.eq("\u{80}\u{7FF}\u{800}\u{D7FF}\u{E000}\u{FFFF}\u{10000}\u{10FFFF}") { ret 3 }
    if boundaries.at(0) != '\u{80}' || boundaries.at(2) != '\u{800}' || boundaries.at(7) != '\u{10FFFF}' { ret 4 }

    ref raw: byt = memory.alloc(3)
    let buffer: Arr(byt) = Arr(byt).from(raw, 3)
    buffer.at(0) = 65
    buffer.at(1) = 0
    buffer.at(2) = 66
    let runtime: Str = Str.from(raw, buffer.len())
    let literals: Arr(Str) = ["a", "A\0B"]
    let strings: Vec(Str) = ["a", "b"]
    strings.add(runtime)
    let ok: bln = runtime.data.adr == raw.adr && runtime.eq(literals.at(1))
        && strings.at(0).eq("a") && strings.at(1).eq("b") && strings.at(2).eq("A\0B")
    strings.free()
    memory.free(raw)
    if ok { 0 } else { 5 }
}
"#,
        &[
            Path::new(STR_SOURCE),
            &std_path("arr.brf"),
            &std_path("vec.brf"),
            &std_path("memory.brf"),
        ],
    );
    assert_eq!(result, 0);
}

#[test]
fn slices_and_compares_utf8_views_by_byte() {
    let result = compile_sources_and_run(
        "std_str_slices_and_comparisons",
        r#"
use std.Str
use std.Arr

fn main(): int {
    let text: Str = "café 🚀"
    let full: Str = text.slice(0, text.len())
    let middle: Str = text.slice(3, 5)
    let empty: Str = text.slice(5, 5)
    let empty_end: Str = text.slice(text.len(), text.len())
    if !full.eq(text) || full.data.adr != text.data.adr { ret 1 }
    if !middle.eq("é") || middle.data.adr != text.data.adr + 3 || !text.slice(6, 10).eq("🚀") { ret 2 }
    if empty.data.adr != null || empty_end.data.adr != null || !Str.empty().slice(0, 0).is_empty() { ret 3 }

    let raw: Arr(byt) = [97, 0, 98]
    let bytes: Str = Str.from(raw.0, raw.len())
    if !bytes.eq("a\0b") || bytes.eq("a") || bytes.eq("a\0c") || bytes.cmp("a\0b") != 0 { ret 4 }
    if bytes.cmp("a\0c") != -1 || bytes.cmp("a\0a") != 1 || bytes.cmp("a") != 1 { ret 5 }
    let prefix: Str = "a"
    if prefix.cmp("a\0") != -1 || prefix.cmp("") != 1 || empty.cmp("") != 0 { ret 6 }
    if middle.cmp("z") != 1 || prefix.cmp("é") != -1 || middle.cmp("ê") != -1 { ret 7 }

    if !text.starts_with("café") || !text.ends_with(" 🚀") || !text.ends_with(text) { ret 8 }
    if text.starts_with("cafè") || text.ends_with("é") || text.starts_with("café 🚀!") || text.ends_with("!café 🚀") { ret 9 }
    if !text.starts_with("") || !text.ends_with("") || !empty.starts_with("") || empty.ends_with("x") { ret 10 }
    if !bytes.starts_with("a\0") || !bytes.ends_with("\0b") || bytes.ends_with("\0c") { ret 11 }
    0
}
"#,
        &[Path::new(STR_SOURCE), Path::new(ARR_SOURCE)],
    );
    assert_eq!(result, 0);
}

#[cfg(unix)]
#[test]
fn traps_on_invalid_bounds_boundaries_and_null_data() {
    for (name, action) in [
        ("byte_oob", "text.byte_at(text.len())"),
        ("at_oob", "text.at(2)"),
        ("slice_oob", "text.slice(0, text.len() + 1)"),
        ("slice_reversed", "text.slice(2, 0)"),
        ("slice_start_mid_char", "text.slice(1, 2)"),
        ("slice_end_mid_char", "text.slice(0, 3)"),
        ("slice_empty_mid_char", "text.slice(1, 1)"),
        ("from_null", "Str.from(null, 1)"),
        ("from_str_null", "Str.from_str(null, 1)"),
    ] {
        let source =
            format!("use std.Str\nfn main(): int {{ let text: Str = \"é🚀\"\n{action}\n0 }}");
        assert!(compile_sources_expect_signal(name, &source, &[Path::new(STR_SOURCE)]) > 0);
    }
}

#[cfg(unix)]
#[test]
fn traps_on_invalid_runtime_utf8() {
    for (name, bytes) in [
        ("overlong2", "192, 128"),
        ("overlong3", "224, 128, 128"),
        ("overlong4", "240, 143, 191, 191"),
        ("surrogate", "237, 160, 128"),
        ("above_max", "244, 144, 128, 128"),
        ("invalid_lead", "245, 128, 128, 128"),
        ("stray_continuation", "128"),
        ("invalid_second", "194, 65"),
        ("invalid_third", "226, 130, 65"),
        ("invalid_fourth", "240, 144, 128, 65"),
        ("truncated", "65, 240, 159, 154"),
    ] {
        let source = format!(
            "use std.Str\nuse std.Arr\nfn main(): int {{ let raw: Arr(byt) = [{bytes}]\n\
             let text: Str = Str.from(raw.0, raw.len())\n0 }}"
        );
        assert!(
            compile_sources_expect_signal(
                name,
                &source,
                &[Path::new(STR_SOURCE), Path::new(ARR_SOURCE)]
            ) > 0
        );
    }
}

#[test]
fn rejects_byte_lists_as_str_literals() {
    let err = compile_sources_expect_err(
        "std_str_no_sequence",
        "use std.Str\nfn main(): int { let s: Str = [65]\n0 }",
        &[Path::new(STR_SOURCE)],
    );
    assert!(
        err.contains("cannot be constructed from a list literal"),
        "{err}"
    );
}
