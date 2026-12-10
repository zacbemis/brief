use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn integer_widths_boundaries_wrapping_and_signedness() {
    assert_eq!(
        compile_source_and_run(
            "prim_int_widths_and_ops",
            "\
fn add_byt(a: byt, b: byt): byt { a + b }
fn add_sht(a: sht, b: sht): sht { a + b }
fn add_usht(a: usht, b: usht): usht { a + b }
fn add_uint(a: uint, b: uint): uint { a + b }
fn add_lng(a: lng, b: lng): lng { a + b }
fn add_ulng(a: ulng, b: ulng): ulng { a + b }

fn main(): int {
    let ok: int = 0

    let b1: byt = 255
    let b2: byt = add_byt(b1, 1)
    if b2 == 0 { ok += 1 }
    let b3: byt = 200
    if b3 > 100 && b3 / 3 == 66 && b3 % 3 == 2 { ok += 1 }
    let b4: byt = 0
    if b4 - 1 == 255 { ok += 1 }

    let s1: sht = 32767
    if add_sht(s1, 1) == -32768 { ok += 1 }
    let s2: sht = -32768
    if -s2 == -32768 && s2 < 0 && s2 / 2 == -16384 { ok += 1 }
    let s3: sht = -100
    if s3 / 7 == -14 && s3 % 7 == -2 { ok += 1 }

    let us1: usht = 65535
    if add_usht(us1, 1) == 0 && us1 > 32767 && us1 / 2 == 32767 { ok += 1 }

    let u1: uint = 4294967295
    if add_uint(u1, 1) == 0 { ok += 1 }
    let u2: uint = 3000000000
    if u2 > 2000000000 && u2 / 2 == 1500000000 && u2 % 1000 == 0 { ok += 1 }

    let l1: lng = 9223372036854775807
    let l2: lng = -9223372036854775808
    if add_lng(l1, 1) == l2 && l2 < 0 && l1 > l2 { ok += 1 }
    let l3: lng = -5000000000
    if l3 / 3 == -1666666666 && l3 % 3 == -2 { ok += 1 }

    let ul1: ulng = 18446744073709551615
    if add_ulng(ul1, 1) == 0 && ul1 > 0 && ul1 / 2 == 9223372036854775807 && ul1 % 2 == 1 {
        ok += 1
    }

    b3 += 10
    s3 -= 20
    us1 -= 5
    u2 /= 3
    l3 *= 2
    ul1 -= 15
    if b3 == 210 && s3 == -120 && us1 == 65530 && u2 == 1000000000 && l3 == -10000000000 && ul1 == 18446744073709551600 {
        ok += 1
    }

    ok
}
"
        ),
        13
    );
}

#[test]
fn range_loops_across_all_integer_types_including_max_inclusive() {
    assert_eq!(
        compile_source_and_run(
            "prim_range_loops_all_ints",
            "\
fn main(): int {
    let ok: int = 0

    let bc: int = 0
    for b: byt in 250..=255 {
        bc += 1
    }
    if bc == 6 { ok += 1 }

    let sc: int = 0
    for s: sht in 32765..=32767 {
        sc += 1
    }
    if sc == 3 { ok += 1 }

    let usc: int = 0
    for u: usht in 65532..=65535 {
        usc += 1
    }
    if usc == 4 { ok += 1 }

    let uc: int = 0
    for u: uint in 3000000000..3000000005 {
        uc += 1
    }
    if uc == 5 { ok += 1 }

    let lc: int = 0
    for l: lng in 9223372036854775805..=9223372036854775807 {
        lc += 1
    }
    if lc == 3 { ok += 1 }

    let ulc: int = 0
    for ul: ulng in 18446744073709551613..=18446744073709551615 {
        ulc += 1
    }
    if ulc == 3 { ok += 1 }

    ok
}
"
        ),
        6
    );
}

#[test]
fn float_and_double_arithmetic_comparisons_nan_inf_and_abi() {
    assert_eq!(
        compile_source_and_run(
            "prim_floats_and_doubles",
            "\
fn sum10_dbl(
    a: dbl, b: dbl, c: dbl, d: dbl, e: dbl,
    f: dbl, g: dbl, h: dbl, i: dbl, j: dbl
): dbl {
    a + b + c + d + e + f + g + h + i + j
}

fn mix_flt_int(
    a: int, b: flt, c: byt, d: dbl, e: lng,
    f: flt, g: sht, h: dbl, i: ulng, j: flt
): dbl {
    @convert(dbl, a) + @convert(dbl, b) + @convert(dbl, c) + d + @convert(dbl, e) + @convert(dbl, f) + @convert(dbl, g) + h + @convert(dbl, i) + @convert(dbl, j)
}

fn main(): int {
    let ok: int = 0

    let f1: flt = 1.5
    let f2: flt = -0.25
    f1 += f2
    f1 *= 2.0
    if f1 == 2.5 && +f1 == 2.5 && -f1 == -2.5 { ok += 1 }

    let d1: dbl = 1.5e2
    d1 /= 3.0
    d1 -= 7.5
    if d1 == 42.5 { ok += 1 }

    let big_f: flt = 16777216.0
    let big_d: dbl = 16777216.0
    if big_f + 1.0 == 16777216.0 && big_d + 1.0 == 16777217.0 { ok += 1 }

    let pz: dbl = 0.0
    let nz: dbl = -0.0
    if pz == nz && !(pz != nz) && !(nz < pz) && nz <= pz { ok += 1 }

    let nan_d: dbl = 0.0 / 0.0
    if nan_d != nan_d && !(nan_d == nan_d) && !(nan_d < 0.0) && !(nan_d <= 0.0) && !(nan_d > 0.0) && !(nan_d >= 0.0) {
        ok += 1
    }
    let nan_f: flt = @convert(flt, 0.0) / @convert(flt, 0.0)
    if nan_f != nan_f && !(nan_f == nan_f) { ok += 1 }

    let inf: dbl = 1.0 / 0.0
    let ninf: dbl = -1.0 / 0.0
    if inf > 1e300 && ninf < -1e300 && inf == inf && inf != ninf { ok += 1 }

    if sum10_dbl(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0) == 55.0 { ok += 1 }
    if mix_flt_int(1, 2.5, 3, 4.5, -5, 6.0, -7, 8.0, 9, 10.0) == 32.0 { ok += 1 }

    ok
}
"
        ),
        9
    );
}

#[test]
fn char_literals_unicode_ordering_and_uint_roundtrips() {
    assert_eq!(
        compile_source_and_run(
            "prim_chr_and_unicode",
            "\
fn next_ascii(c: chr): chr {
    @convert(chr, @convert(uint, c) + 1)
}

fn main(): int {
    let ok: int = 0

    let a: chr = 'a'
    let b: chr = next_ascii(a)
    if b == 'b' && a < b && a != b && a <= 'a' && 'z' > 'a' { ok += 1 }

    if @convert(uint, '\\0') == 0 && @convert(uint, '\\n') == 10 && @convert(uint, '\\r') == 13 && @convert(uint, '\\t') == 9 { ok += 1 }
    if @convert(uint, '\\x41') == 65 && '\\x41' == 'A' && '\\u{41}' == 'A' { ok += 1 }

    let accent: chr = 'é'
    let rocket: chr = '🚀'
    if @convert(uint, accent) == 233 && @convert(uint, rocket) == 128640 && 'z' < accent && accent < rocket {
        ok += 1
    }

    let c_min: chr = @convert(chr, 0)
    let c_pre_surr: chr = @convert(chr, 55295)
    let c_post_surr: chr = @convert(chr, 57344)
    let c_max: chr = @convert(chr, 1114111)
    if @convert(uint, c_min) == 0 && @convert(uint, c_pre_surr) == 55295 && @convert(uint, c_post_surr) == 57344 && @convert(uint, c_max) == 1114111 {
        ok += 1
    }

    ok
}
"
        ),
        5
    );
}

#[test]
fn string_literals_equality_utf8_embedded_nul_mutation_and_abi() {
    assert_eq!(
        compile_source_and_run(
            "prim_str_comprehensive",
            "\
fn id_str(s: str): str {
    let copy: str = s
    s = \"mutated_param\"
    copy
}

fn pick_str(flag: bln, a: str, b: str): str {
    if flag { a } else { b }
}

fn many_str_args(a: str, b: str, c: str, d: str, e: str): bln {
    a == \"one\" && b == \"two\" && c == \"three\" && d == \"four\" && e == \"five\"
}

fn main(): int {
    let ok: int = 0

    let empty: str = \"\"
    let hello: str = \"hello\"
    let utf8: str = \"café 🚀\"
    if empty == \"\" && empty != hello && hello == \"hello\" && utf8 == \"café \\u{1F680}\" {
        ok += 1
    }

    if \"ab\" != \"abc\" && \"abc\" != \"ab\" && \"abc\" != \"abd\" && \"\" != \"a\" {
        ok += 1
    }

    let n1: str = \"a\\0b\"
    let n2: str = \"a\\0c\"
    let n3: str = \"a\\0b\"
    if n1 == n3 && n1 != n2 && n1 != \"a\" {
        ok += 1
    }

    let orig: str = \"keep\"
    let ret_val: str = id_str(orig)
    if orig == \"keep\" && ret_val == \"keep\" {
        ok += 1
    }

    let cur: str = \"first\"
    cur = pick_str(false, cur, \"second\")
    if cur == \"second\" { ok += 1 }

    let s: str = \"before\"
    let same: bln = s == {
        s = \"after\"
        \"before\"
    }
    if same && s == \"after\" { ok += 1 }

    if many_str_args(\"one\", \"two\", \"three\", \"four\", \"five\") {
        ok += 1
    }

    id_str(\"discarded\")
    ok += 1

    ok
}
"
        ),
        8
    );
}

#[test]
fn explicit_conversions_between_integers_and_floats() {
    assert_eq!(
        compile_source_and_run(
            "prim_conversions_valid",
            "\
fn main(): int {
    let ok: int = 0

    let b: byt = 200
    let s: sht = @convert(sht, b)
    let us: usht = @convert(usht, s)
    let i: int = @convert(int, us)
    let u: uint = @convert(uint, i)
    let l: lng = @convert(lng, u)
    let ul: ulng = @convert(ulng, l)
    if @convert(byt, ul) == 200 && @convert(int, @convert(int, 42)) == 42 { ok += 1 }

    let sn: sht = -32768
    let ln: lng = @convert(lng, sn)
    if ln == -32768 && @convert(sht, ln) == -32768 && @convert(int, ln) == -32768 { ok += 1 }

    let big_u: uint = 3000000000
    let big_ul: ulng = 10000000000000000000
    if @convert(dbl, big_u) == 3000000000.0 && @convert(dbl, big_ul) == 1e19 && @convert(flt, -42) == -42.0 {
        ok += 1
    }

    let f: flt = 1.5
    let d: dbl = @convert(dbl, f)
    if d == 1.5 && @convert(flt, d) == 1.5 { ok += 1 }

    if @convert(int, 3.9) == 3 && @convert(int, -3.9) == -3 && @convert(byt, 255.9) == 255 && @convert(byt, -0.5) == 0 {
        ok += 1
    }
    if @convert(sht, -32768.9) == -32768 && @convert(sht, 32767.9) == 32767 && @convert(usht, 65535.9) == 65535 && @convert(usht, -0.9) == 0 {
        ok += 1
    }
    if @convert(int, -2147483648.9) == -2147483648 && @convert(uint, 4294967295.9) == 4294967295 && @convert(uint, -0.5) == 0 {
        ok += 1
    }
    let big_pos: dbl = 10000000000000000000.0
    if @convert(ulng, big_pos) == 10000000000000000000 && @convert(ulng, -0.5) == 0 && @convert(lng, -9223372036854775808.0) == -9223372036854775808 {
        ok += 1
    }

    ok
}
"
        ),
        8
    );
}

#[cfg(unix)]
#[test]
fn checked_conversions_and_unsigned_div_zero_trap_at_runtime() {
    let cases = [
        (
            "byt_from_int_high",
            "fn main(): int { let x: int = 256\n @convert(int, @convert(byt, x)) }",
        ),
        (
            "byt_from_int_neg",
            "fn main(): int { let x: int = -1\n @convert(int, @convert(byt, x)) }",
        ),
        (
            "sht_from_int_high",
            "fn main(): int { let x: int = 32768\n @convert(int, @convert(sht, x)) }",
        ),
        (
            "sht_from_int_low",
            "fn main(): int { let x: int = -32769\n @convert(int, @convert(sht, x)) }",
        ),
        (
            "usht_from_int_neg",
            "fn main(): int { let x: int = -1\n @convert(int, @convert(usht, x)) }",
        ),
        (
            "usht_from_int_high",
            "fn main(): int { let x: int = 65536\n @convert(int, @convert(usht, x)) }",
        ),
        (
            "uint_from_int_neg",
            "fn main(): int { let x: int = -1\n @convert(int, @convert(uint, x)) }",
        ),
        (
            "int_from_uint_high",
            "fn main(): int { let x: uint = 3000000000\n @convert(int, x) }",
        ),
        (
            "int_from_lng_high",
            "fn main(): int { let x: lng = 3000000000\n @convert(int, x) }",
        ),
        (
            "lng_from_ulng_high",
            "fn main(): int { let x: ulng = 18446744073709551615\n @convert(int, @convert(lng, x)) }",
        ),
        (
            "ulng_from_lng_neg",
            "fn main(): int { let x: lng = -1\n @convert(int, @convert(ulng, x)) }",
        ),
        (
            "chr_surrogate_low",
            "fn main(): int { let x: uint = 55296\n @convert(chr, x)\n 0 }",
        ),
        (
            "chr_surrogate_high",
            "fn main(): int { let x: uint = 57343\n @convert(chr, x)\n 0 }",
        ),
        (
            "chr_above_max",
            "fn main(): int { let x: uint = 1114112\n @convert(chr, x)\n 0 }",
        ),
        (
            "flt_nan_to_int",
            "fn main(): int { let z: flt = 0.0\n @convert(int, z / z) }",
        ),
        (
            "dbl_nan_to_int",
            "fn main(): int { let z: dbl = 0.0\n @convert(int, z / z) }",
        ),
        (
            "dbl_pos_inf_to_int",
            "fn main(): int { let z: dbl = 0.0\n @convert(int, 1.0 / z) }",
        ),
        (
            "dbl_neg_inf_to_int",
            "fn main(): int { let z: dbl = 0.0\n @convert(int, -1.0 / z) }",
        ),
        (
            "dbl_to_byt_neg_one",
            "fn main(): int { let x: dbl = -1.0\n @convert(int, @convert(byt, x)) }",
        ),
        (
            "dbl_to_byt_256",
            "fn main(): int { let x: dbl = 256.0\n @convert(int, @convert(byt, x)) }",
        ),
        (
            "dbl_to_sht_low",
            "fn main(): int { let x: dbl = -32769.0\n @convert(int, @convert(sht, x)) }",
        ),
        (
            "dbl_to_sht_high",
            "fn main(): int { let x: dbl = 32768.0\n @convert(int, @convert(sht, x)) }",
        ),
        (
            "dbl_to_int_high",
            "fn main(): int { let x: dbl = 2147483648.0\n @convert(int, x) }",
        ),
        (
            "dbl_to_int_low",
            "fn main(): int { let x: dbl = -2147483649.0\n @convert(int, x) }",
        ),
        (
            "dbl_to_uint_neg_one",
            "fn main(): int { let x: dbl = -1.0\n @convert(int, @convert(uint, x)) }",
        ),
        (
            "dbl_to_uint_high",
            "fn main(): int { let x: dbl = 4294967296.0\n @convert(int, @convert(uint, x)) }",
        ),
        (
            "dbl_to_lng_high",
            "fn main(): int { let x: dbl = 9223372036854775808.0\n @convert(int, @convert(lng, x)) }",
        ),
        (
            "dbl_to_ulng_neg_one",
            "fn main(): int { let x: dbl = -1.0\n @convert(int, @convert(ulng, x)) }",
        ),
        (
            "dbl_to_ulng_high",
            "fn main(): int { let x: dbl = 18446744073709551616.0\n @convert(int, @convert(ulng, x)) }",
        ),
        (
            "byt_div_zero",
            "fn main(): int { let a: byt = 10\n let b: byt = 0\n @convert(int, a / b) }",
        ),
        (
            "ulng_rem_zero",
            "fn main(): int { let a: ulng = 10\n let b: ulng = 0\n @convert(int, a % b) }",
        ),
    ];

    for (name, src) in cases {
        let sig = compile_source_expect_signal(name, src);
        assert!(sig > 0, "case `{name}` did not trap with a positive signal");
    }
}

#[test]
fn subword_wrapping_unsigned_high_bit_div_and_range_loop_edge_cases() {
    assert_eq!(
        compile_source_and_run(
            "prim_int_subtle_edge_cases",
            "\
fn main(): int {
    let ok: int = 0

    let b1: byt = 200
    let b2: byt = 100
    if (b1 + b2) == 44 && (b1 + b2) < 100 && (b1 + b2) / 2 == 22 && (b1 * b2) == 32 && @convert(int, b1 + b2) == 44 {
        ok += 1
    }

    let s1: sht = 20000
    let smin: sht = -32768
    if (s1 + s1) < 0 && (s1 + s1) / 2 == -12768 && @convert(int, -smin) == -32768 {
        ok += 1
    }

    let us1: usht = 40000
    if (us1 + us1) == 14464 && (us1 + us1) / 2 == 7232 {
        ok += 1
    }

    let b255: byt = 255
    let us_max: usht = 65535
    let u_hi: uint = 2147483648
    let u_max: uint = 4294967295
    let ul_hi: ulng = 9223372036854775808
    let ul_max: ulng = 18446744073709551615
    if b1 / b255 == 0 && b1 % b255 == 200 && b255 / b255 == 1 { ok += 1 }
    if us1 / us_max == 0 && us1 % us_max == 40000 { ok += 1 }
    if u_hi / u_max == 0 && u_hi % u_max == u_hi && u_max / u_max == 1 { ok += 1 }
    if ul_hi / ul_max == 0 && ul_hi % ul_max == ul_hi && ul_max / ul_max == 1 && ul_max % ul_max == 0 {
        ok += 1
    }

    let lmin: lng = -9223372036854775808
    if -lmin == lmin { ok += 1 }

    let empty_count: int = 0
    for b: byt in 10..10 { empty_count += 1 }
    for b: byt in 200..100 { empty_count += 1 }
    for b: byt in 255..=0 { empty_count += 1 }
    for s: sht in 10..-10 { empty_count += 1 }
    for u: ulng in 18446744073709551615..0 { empty_count += 1 }
    for u: ulng in 18446744073709551615..=0 { empty_count += 1 }
    if empty_count == 0 { ok += 1 }

    let single_count: int = 0
    for b: byt in 0..=0 { single_count += 1 }
    for s: sht in -32768..=-32768 { single_count += 1 }
    for l: lng in -9223372036854775808..=-9223372036854775808 { single_count += 1 }
    for u: ulng in 18446744073709551615..=18446744073709551615 { single_count += 1 }
    if single_count == 4 { ok += 1 }

    let excl_count: int = 0
    for b: byt in 253..255 { excl_count += 1 }
    for u: ulng in 18446744073709551613..18446744073709551615 { excl_count += 1 }
    if excl_count == 4 { ok += 1 }

    let mut_count: int = 0
    for b: byt in 0..255 {
        mut_count += 1
        b = 255
    }
    if mut_count == 1 { ok += 1 }

    ok
}
"
        ),
        12
    );
}

#[test]
fn float_subnormals_neg_zero_sign_unsigned_max_and_exact_conversion_boundaries() {
    assert_eq!(
        compile_source_and_run(
            "prim_float_boundary_edge_cases",
            "\
fn main(): int {
    let ok: int = 0

    let pz: dbl = 0.0
    let nz: dbl = -0.0
    if 1.0 / pz > 0.0 && 1.0 / nz < 0.0 { ok += 1 }

    let pf: flt = 0.0
    let nf: flt = -0.0
    if @convert(flt, 1.0) / pf > 0.0 && @convert(flt, 1.0) / nf < 0.0 { ok += 1 }

    let sf: flt = 1e-45
    let sd: dbl = 5e-324
    if sf > 0.0 && sd > 0.0 && sf + sf > sf && sd + sd > sd { ok += 1 }

    let umax: uint = 4294967295
    let ulmax: ulng = 18446744073709551615
    if @convert(flt, umax) > 4e9 && @convert(dbl, umax) == 4294967295.0 && @convert(flt, ulmax) > 1e19 && @convert(dbl, ulmax) > 1e19 {
        ok += 1
    }

    if @convert(int, @convert(flt, -2147483648.0)) == -2147483648 && @convert(int, @convert(flt, 2147483520.0)) == 2147483520 {
        ok += 1
    }
    if @convert(uint, @convert(flt, 4294967040.0)) == 4294967040 && @convert(uint, @convert(flt, -0.5)) == 0 && @convert(byt, @convert(flt, -0.5)) == 0 && @convert(usht, @convert(flt, -0.5)) == 0 {
        ok += 1
    }
    if @convert(lng, @convert(flt, -9223372036854775808.0)) == -9223372036854775808 && @convert(lng, @convert(flt, 9223371487098961920.0)) == 9223371487098961920 {
        ok += 1
    }
    if @convert(ulng, @convert(flt, 18446742974197923840.0)) == 18446742974197923840 && @convert(ulng, @convert(flt, -0.5)) == 0 {
        ok += 1
    }
    if @convert(lng, 9223372036854774784.0) == 9223372036854774784 && @convert(ulng, 18446744073709549568.0) == 18446744073709549568 {
        ok += 1
    }

    ok
}
"
        ),
        9
    );
}

#[test]
fn ieee754_signed_zero_double_rounding_ultof_sticky_bit_and_qbe_stoui_range() {
    assert_eq!(
        compile_source_and_run(
            "prim_ieee754_and_qbe_known_edge_cases",
            "\
fn swap_str_coalesce(flag: bln): bln {
    let a: str = \"alpha\"
    let b: str = \"beta\"
    let c: str = \"gamma\"
    if flag {
        let tmp: str = a
        a = b
        b = c
        c = tmp
    }
    a == \"beta\" && b == \"gamma\" && c == \"alpha\"
}

fn main(): int {
    let ok: int = 0

    let pz: dbl = 0.0
    let nz: dbl = -0.0
    if 1.0 / (-pz) < 0.0 && 1.0 / (-nz) > 0.0 { ok += 1 }
    if 1.0 / (nz + pz) > 0.0 && 1.0 / (nz + nz) < 0.0 { ok += 1 }
    if 1.0 / (pz - pz) > 0.0 && 1.0 / (nz - pz) < 0.0 { ok += 1 }
    if 1.0 / (pz * -1.0) < 0.0 && 1.0 / (nz * -1.0) > 0.0 { ok += 1 }

    let pf: flt = 0.0
    let nf: flt = -0.0
    if @convert(flt, 1.0) / (-pf) < 0.0 && @convert(flt, 1.0) / (-nf) > 0.0 { ok += 1 }
    if @convert(flt, 1.0) / (nf + pf) > 0.0 && @convert(flt, 1.0) / (nf + nf) < 0.0 { ok += 1 }

    if @convert(int, nz) == 0 && @convert(uint, nz) == 0 && @convert(byt, nz) == 0 && @convert(ulng, nz) == 0 && @convert(int, nf) == 0 && @convert(uint, nf) == 0 {
        ok += 1
    }

    let inf: dbl = 1.0 / 0.0
    let nan1: dbl = inf - inf
    let nan2: dbl = inf * 0.0
    let nan3: dbl = nan1 + 1.0
    let nan_f: flt = @convert(flt, nan1)
    let nan_d: dbl = @convert(dbl, nan_f)
    if nan1 != nan1 && nan2 != nan2 && nan3 != nan3 && nan_f != nan_f && nan_d != nan_d {
        ok += 1
    }

    let f_max: flt = 3.4028235e38
    let d_max: dbl = 1.7976931348623157e308
    let f_inf: flt = f_max * 2.0
    let d_inf: dbl = d_max * 2.0
    if f_inf > f_max && d_inf > d_max && f_inf == f_inf && d_inf == d_inf {
        ok += 1
    }

    let direct_flt: flt = 1.000000059604644830901776231257827021181583404541015625
    let via_dbl: dbl = 1.000000059604644830901776231257827021181583404541015625
    if direct_flt > 1.0 && @convert(flt, via_dbl) == 1.0 {
        ok += 1
    }

    let ul_tie: ulng = 9223372586610589696
    let ul_above: ulng = 9223372586610589697
    if @convert(flt, ul_tie) == 9223372036854775808.0 && @convert(flt, ul_above) == 9223373136366403584.0 && @convert(flt, ul_tie) < @convert(flt, ul_above) {
        ok += 1
    }

    let d_u32_hi: dbl = 2147483648.0
    let f_u32_hi: flt = 2147483648.0
    let d_3b: dbl = 3000000000.0
    let f_3b: flt = 3000000000.0
    if @convert(uint, d_u32_hi) == 2147483648 && @convert(uint, f_u32_hi) == 2147483648 && @convert(uint, d_3b) == 3000000000 && @convert(uint, f_3b) == 3000000000 {
        ok += 1
    }

    if swap_str_coalesce(true) { ok += 1 }

    ok
}
"
        ),
        13
    );
}

#[test]
fn str_recursion_loops_diverging_if_short_circuit_and_abi_sixth_arg_spill() {
    assert_eq!(
        compile_source_and_run(
            "prim_str_advanced_edge_cases",
            "\
fn countdown_str(n: int): str {
    if n <= 0 {
        \"done\"
    } else {
        countdown_str(n - 1)
    }
}

fn spill_sixth_str(a: int, b: int, c: int, d: int, e: int, s: str, g: int): int {
    if a == 1 && b == 2 && c == 3 && d == 4 && e == 5 && s == \"sixth_arg\" && g == 7 {
        1
    } else {
        0
    }
}

fn diverging_if_str(flag: bln): int {
    let s: str = if flag {
        ret 42
    } else {
        \"kept\"
    }
    if s == \"kept\" { 1 } else { 0 }
}

fn main(): int {
    let ok: int = 0

    if countdown_str(25) == \"done\" { ok += 1 }

    let cur: str = \"init\"
    for i: int in 0..1000 {
        if i % 2 == 0 {
            cur = \"even\"
        } else {
            cur = \"odd\"
        }
    }
    if cur == \"odd\" { ok += 1 }

    ok += spill_sixth_str(1, 2, 3, 4, 5, \"sixth_arg\", 7)

    if diverging_if_str(true) == 42 && diverging_if_str(false) == 1 { ok += 1 }

    let side: int = 0
    let sc1: bln = false && ({ side += 1\n \"a\" } == \"a\")
    let sc2: bln = true || ({ side += 1\n \"a\" } == \"a\")
    if !sc1 && sc2 && side == 0 { ok += 1 }

    let bs: str = \"\\\\\"
    let end_bs: str = \"a\\\\\"
    let quoted: str = \"\\\"hi\\\"\"
    if bs != \"\" && end_bs != \"a\" && quoted == \"\\\"hi\\\"\" { ok += 1 }

    ok
}
"
        ),
        6
    );
}

#[cfg(unix)]
#[test]
fn flt_conversion_and_i64_min_div_rem_edge_case_traps() {
    let cases = [
        (
            "flt_to_int_low_trap",
            "fn main(): int { let x: flt = -2147483904.0\n @convert(int, x) }",
        ),
        (
            "flt_to_int_high_trap",
            "fn main(): int { let x: flt = 2147483648.0\n @convert(int, x) }",
        ),
        (
            "flt_to_uint_high_trap",
            "fn main(): int { let x: flt = 4294967296.0\n @convert(int, @convert(uint, x)) }",
        ),
        (
            "flt_to_lng_high_trap",
            "fn main(): int { let x: flt = 9223372036854775808.0\n @convert(int, @convert(lng, x)) }",
        ),
        (
            "flt_to_ulng_high_trap",
            "fn main(): int { let x: flt = 18446744073709551616.0\n @convert(int, @convert(ulng, x)) }",
        ),
        (
            "dbl_to_lng_low_trap",
            "fn main(): int { let x: dbl = -9223372036854777856.0\n @convert(int, @convert(lng, x)) }",
        ),
        (
            "lng_min_div_neg_one_trap",
            "fn main(): int { let a: lng = -9223372036854775808\n let b: lng = -1\n @convert(int, a / b) }",
        ),
        (
            "lng_min_rem_neg_one_trap",
            "fn main(): int { let a: lng = -9223372036854775808\n let b: lng = -1\n @convert(int, a % b) }",
        ),
    ];

    for (name, src) in cases {
        let sig = compile_source_expect_signal(name, src);
        assert!(sig > 0, "case `{name}` did not trap with a positive signal");
    }
}
