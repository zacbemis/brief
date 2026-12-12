use std::path::Path;

#[cfg(unix)]
use crate::harness::compile_source_expect_signal;
use crate::harness::{STR_SOURCE, compile_sources_and_output, compile_sources_and_run};

const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");
const IO_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/io.brf");
const LIBC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/sys/libc.brf");
const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");
const NUM_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/num.brf");

#[test]
fn overriding_one_numeric_module_keeps_its_bundled_siblings() {
    let source = r#"
use std.Int
use std.Uint
use std.Dbl

mod std {
    mod Int {
        fn parse(s: Str.t): int { 17 }
    }
}
use std.Str

fn main(): int {
    if Int.parse("42") != 17 { ret 1 }
    if Uint.parse("42") != 42 || Dbl.parse("1.25") != 1.25 { ret 2 }
    0
}
"#;
    assert_eq!(compile_sources_and_run("std_num_override", source, &[]), 0);
}

#[test]
fn parses_and_formats_all_integer_types_and_prints_via_io() {
    let source = r#"
use std.Byt
use std.IO
use std.Int
use std.Lng
use std.Sht
use std.Str
use std.Uint
use std.Ulng
use std.Usht
use std.memory

fn check_str(actual: Str.t, expected: Str.t): bln {
    let ok: bln = actual == expected
    memory.free(actual.data)
    ok
}

fn main(): int {
    // User-requested ergonomics: Int.parse + Int.to_str + IO.println
    let n: int = Int.parse("123")
    let s: Str.t = Int.to_str(n)
    if n != 123 || s != "123" { ret 1 }
    IO.println(s)
    memory.free(s.data)

    // Non-NUL-terminated slices, signs, and leading zeros
    let wrapped: Str.t = "xx-0042yy"
    if Int.parse(wrapped.slice(2, 7)) != -42 { ret 2 }
    if Int.parse("+0") != 0 || Int.parse("-0") != 0 || Int.parse("+0099") != 99 { ret 3 }
    if Ulng.parse("+0007") != 7 { ret 4 }

    // Exact min/max parsing and formatting for all 7 integer types
    if Byt.parse("0") != @min(byt) || Byt.parse("255") != @max(byt) { ret 5 }
    if !check_str(Byt.to_str(@min(byt)), "0") || !check_str(Byt.to_str(@max(byt)), "255") { ret 6 }

    if Sht.parse("-32768") != @min(sht) || Sht.parse("32767") != @max(sht) { ret 7 }
    if !check_str(Sht.to_str(@min(sht)), "-32768") || !check_str(Sht.to_str(@max(sht)), "32767") { ret 8 }

    if Usht.parse("0") != @min(usht) || Usht.parse("65535") != @max(usht) { ret 9 }
    if !check_str(Usht.to_str(@min(usht)), "0") || !check_str(Usht.to_str(@max(usht)), "65535") { ret 10 }

    if Int.parse("-2147483648") != @min(int) || Int.parse("2147483647") != @max(int) { ret 11 }
    if !check_str(Int.to_str(@min(int)), "-2147483648") || !check_str(Int.to_str(@max(int)), "2147483647") { ret 12 }

    if Uint.parse("0") != @min(uint) || Uint.parse("4294967295") != @max(uint) { ret 13 }
    if !check_str(Uint.to_str(@min(uint)), "0") || !check_str(Uint.to_str(@max(uint)), "4294967295") { ret 14 }

    if Lng.parse("-9223372036854775808") != @min(lng) || Lng.parse("9223372036854775807") != @max(lng) { ret 15 }
    if !check_str(Lng.to_str(@min(lng)), "-9223372036854775808") || !check_str(Lng.to_str(@max(lng)), "9223372036854775807") { ret 16 }

    if Ulng.parse("0") != @min(ulng) || Ulng.parse("18446744073709551615") != @max(ulng) { ret 17 }
    if !check_str(Ulng.to_str(@min(ulng)), "0") || !check_str(Ulng.to_str(@max(ulng)), "18446744073709551615") { ret 18 }

    // Multiple live formatted strings do not alias each other
    let a: Str.t = Int.to_str(-1)
    let b: Str.t = Int.to_str(42)
    let indep: bln = a == "-1" && b == "42"
    memory.free(a.data)
    memory.free(b.data)
    if !indep { ret 19 }

    0
}
"#;

    // Explicit std/*.brf arguments verify standalone compilation of std/num.brf.
    let output = compile_sources_and_output(
        "std_num_ints_explicit",
        source,
        &[
            Path::new(MEMORY_SOURCE),
            Path::new(ARR_SOURCE),
            Path::new(STR_SOURCE),
            Path::new(LIBC_SOURCE),
            Path::new(IO_SOURCE),
            Path::new(NUM_SOURCE),
        ],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"123\n");
}

#[test]
fn parses_and_formats_floating_point_types_with_exact_round_trips() {
    // No explicit std/*.brf args: also verifies auto-loading of std/num.brf and its deps.
    let source = r#"
use std.Dbl
use std.Flt
use std.Str
use std.memory

fn check_dbl(val: dbl, expected: Str.t): bln {
    let s: Str.t = Dbl.to_str(val)
    let text_ok: bln = s == expected
    let parsed: dbl = Dbl.parse(s)
    memory.free(s.data)
    let v1: dbl = val
    let v2: dbl = parsed
    ref b1: ulng = @cast(ulng, v1.adr)
    ref b2: ulng = @cast(ulng, v2.adr)
    text_ok && b1 == b2
}

fn check_flt(val: flt, expected: Str.t): bln {
    let s: Str.t = Flt.to_str(val)
    let text_ok: bln = s == expected
    let parsed: flt = Flt.parse(s)
    memory.free(s.data)
    let v1: flt = val
    let v2: flt = parsed
    ref b1: uint = @cast(uint, v1.adr)
    ref b2: uint = @cast(uint, v2.adr)
    text_ok && b1 == b2
}

fn check_str(actual: Str.t, expected: Str.t): bln {
    let ok: bln = actual == expected
    memory.free(actual.data)
    ok
}

fn main(): int {
    // Common decimals, integers, negative values, scientific notation
    if !check_dbl(0.0, "0") { ret 1 }
    if !check_dbl(-0.0, "-0") { ret 2 }
    if !check_dbl(1.0, "1") { ret 3 }
    if !check_dbl(100.0, "100") { ret 4 }
    if !check_dbl(0.1, "0.1") { ret 5 }
    if !check_dbl(0.3, "0.3") { ret 6 }
    if !check_dbl(0.1 + 0.2, "0.30000000000000004") { ret 7 }
    if !check_dbl(123.45, "123.45") { ret 8 }
    if !check_dbl(-0.0001, "-0.0001") { ret 9 }
    if !check_dbl(0.00001, "1e-5") { ret 10 }
    if !check_dbl(1e15, "1e15") { ret 11 }
    if !check_dbl(3.141592653589793, "3.141592653589793") { ret 12 }

    // Exact bounds and smallest positive subnormal for dbl
    if !check_dbl(@max(dbl), "1.7976931348623157e308") { ret 13 }
    if !check_dbl(@min(dbl), "-1.7976931348623157e308") { ret 14 }
    let sub_d_bits: ulng = 1
    ref sub_d: dbl = @cast(dbl, sub_d_bits.adr)
    if !check_dbl(sub_d, "5e-324") { ret 15 }

    // Powers of 2 (unequal-boundary cases), smallest normal, and decimal-boundary edges
    if !check_dbl(0.5, "0.5") || !check_dbl(2.0, "2") || !check_dbl(1024.0, "1024") { ret 33 }
    let min_norm_d_bits: ulng = 4503599627370496
    ref min_norm_d: dbl = @cast(dbl, min_norm_d_bits.adr)
    if !check_dbl(min_norm_d, "2.2250738585072014e-308") { ret 34 }
    let next_pow2_d_bits: ulng = 9007199254740992
    ref next_pow2_d: dbl = @cast(dbl, next_pow2_d_bits.adr)
    if !check_dbl(next_pow2_d, "4.450147717014403e-308") { ret 35 }
    if !check_dbl(9.999999999999998, "9.999999999999998") { ret 36 }
    if !check_dbl(1e-4, "0.0001") || !check_dbl(9.999999999999999e-5, "9.999999999999999e-5") { ret 37 }

    // Common values, bounds, and smallest subnormal for flt
    let f_zero: flt = 0.0
    let f_neg_zero: flt = -0.0
    let f_tenth: flt = 0.1
    let f_pi: flt = 3.14
    let f_neg: flt = -12.5
    if !check_flt(f_zero, "0") { ret 16 }
    if !check_flt(f_neg_zero, "-0") { ret 17 }
    if !check_flt(f_tenth, "0.1") { ret 18 }
    if !check_flt(f_pi, "3.14") { ret 19 }
    if !check_flt(f_neg, "-12.5") { ret 20 }
    if !check_flt(@max(flt), "3.4028235e38") { ret 21 }
    if !check_flt(@min(flt), "-3.4028235e38") { ret 22 }
    let sub_f_bits: uint = 1
    ref sub_f: flt = @cast(flt, sub_f_bits.adr)
    if !check_flt(sub_f, "1e-45") { ret 23 }

    // Non-finite formatting (NaN, inf, -inf)
    let zero_d: dbl = 0.0
    let one_d: dbl = 1.0
    if !check_str(Dbl.to_str(zero_d / zero_d), "NaN") { ret 24 }
    if !check_str(Dbl.to_str(one_d / zero_d), "inf") { ret 25 }
    if !check_str(Dbl.to_str(-one_d / zero_d), "-inf") { ret 26 }

    let zero_f: flt = 0.0
    let one_f: flt = 1.0
    if !check_str(Flt.to_str(zero_f / zero_f), "NaN") { ret 27 }
    if !check_str(Flt.to_str(one_f / zero_f), "inf") { ret 28 }
    if !check_str(Flt.to_str(-one_f / zero_f), "-inf") { ret 29 }

    // Additional valid parse forms (leading dot, trailing dot, uppercase E, explicit +, slice, underflow)
    let wrapped: Str.t = "[[+2.5E+2]]"
    if Dbl.parse(wrapped.slice(2, 9)) != 250.0 { ret 30 }
    if Dbl.parse(".5") != 0.5 || Dbl.parse("5.") != 5.0 || Dbl.parse("1e-500") != 0.0 { ret 31 }
    let f_half: flt = 0.5
    if Flt.parse(".5") != f_half || Flt.parse("1e-100") != f_zero { ret 32 }

    0
}
"#;

    assert_eq!(compile_sources_and_run("std_num_floats", source, &[]), 0);
}

#[cfg(unix)]
#[test]
fn invalid_number_parses_trap() {
    let trap_signal = compile_source_expect_signal("std_num_trap", "fn main(): int { @trap() }");

    for (name, body) in [
        ("int_empty", r#"Int.parse("")"#),
        ("int_bare_minus", r#"Int.parse("-")"#),
        ("int_bare_plus", r#"Int.parse("+")"#),
        ("int_leading_space", r#"Int.parse(" 1")"#),
        ("int_trailing_space", r#"Int.parse("1 ")"#),
        ("int_trailing_alpha", r#"Int.parse("12a")"#),
        ("int_overflow_pos", r#"Int.parse("2147483648")"#),
        ("int_overflow_neg", r#"Int.parse("-2147483649")"#),
        ("byt_negative", r#"Byt.parse("-1")"#),
        ("byt_overflow", r#"Byt.parse("256")"#),
        ("ulng_neg_zero", r#"Ulng.parse("-0")"#),
        ("ulng_overflow", r#"Ulng.parse("18446744073709551616")"#),
        ("lng_overflow_pos", r#"Lng.parse("9223372036854775808")"#),
        ("lng_overflow_neg", r#"Lng.parse("-9223372036854775809")"#),
        ("dbl_empty", r#"Dbl.parse("")"#),
        ("dbl_bare_dot", r#"Dbl.parse(".")"#),
        ("dbl_incomplete_exp", r#"Dbl.parse("1e+")"#),
        ("dbl_leading_space", r#"Dbl.parse(" 1.5")"#),
        ("dbl_trailing_garbage", r#"Dbl.parse("1.5x")"#),
        ("dbl_hex_float", r#"Dbl.parse("0x1p4")"#),
        ("dbl_inf_rejected", r#"Dbl.parse("inf")"#),
        ("dbl_nan_rejected", r#"Dbl.parse("NaN")"#),
        ("dbl_overflow", r#"Dbl.parse("1e400")"#),
        ("flt_overflow", r#"Flt.parse("1e40")"#),
    ] {
        let src = format!(
            "\
use std.Byt
use std.Dbl
use std.Flt
use std.Int
use std.Lng
use std.Ulng

fn main(): int {{
    {body}
    0
}}
"
        );
        assert_eq!(
            compile_source_expect_signal(&format!("std_num_trap_{name}"), &src),
            trap_signal,
            "case `{name}` did not trap"
        );
    }
}
