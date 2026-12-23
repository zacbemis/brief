use crate::harness::compile_source_and_run;
#[cfg(unix)]
use crate::harness::compile_source_expect_signal;

#[test]
fn bitwise_precedence_widths_and_shift_signedness() {
    let code = compile_source_and_run(
        "bitwise_widths",
        r#"
fn signed(value: lng, count: ulng): lng { value >> count }
fn unsigned(value: ulng, count: lng): ulng { value >> count }
fn shift_word(value: int, count: sht): int { value << count }

fn main(): int {
    if (37 & 15) != 5 || (37 | 10) != 47 || (37 ^ 7) != 34 { ret 1 }
    if (~1 + 2) != 0 || (8 >> 1 + 1) != 2 || (24 >> 1 >> 2) != 3 { ret 2 }
    if (1 << 2 | 3) != 7 || (1 | 1 ^ 1) != 1 || (1 ^ 1 & 0) != 1 { ret 3 }
    if !(1 << 2 < 5) || (shift_word(1, 31) != @min(int)) { ret 4 }

    let b: byt = 129
    let s: sht = -32768
    let h: usht = 32768
    if ~b != 126 || b << 1 != 2 || b >> 7 != 1 { ret 5 }
    if ~s != 32767 || s << 1 != 0 || s >> 15 != -1 { ret 6 }
    if ~h != 32767 || h >> 15 != 1 { ret 7 }

    let u: uint = 1 << 31
    let ul: ulng = 1 << 63
    if u >> 31 != 1 || unsigned(ul, 63) != 1 || signed(@min(lng), 63) != -1 { ret 8 }
    if u >> 0 != u || (~ul & ul) != 0 { ret 9 }
    let one: sht = 1
    if (b << 4) >> 4 != 1 || (one << 15) >> 15 != -1 { ret 10 }
    0
}
"#,
    );
    assert_eq!(code, 0);
}

#[test]
fn compound_assignments_and_contract_intersections() {
    let code = compile_source_and_run(
        "bitwise_contracts",
        r#"
mod Mask: @Eq & @Hash {
    pub type Mask [pub bits: int]
    pub fn @eq(self: Mask, other: Mask): bln { self.bits == other.bits }
    pub fn @hash(self: Mask): ulng { @hash(self.bits) }
}
mod Check(T: @Eq & @Hash) {
    pub fn same(a: T, b: T): bln { a == b && @hash(a) == @hash(b) }
}
fn main(): int {
    let x: int = 6
    x &= {
        x = 0
        3
    }
    x |= 1 << 5
    x ^= 8
    x <<= 1
    x >>= 1
    if !Check(Mask).same(Mask[x], Mask[42]) { ret 1 }

    let ticks: int = 0
    let masked: int = 0 & {
        ticks += 1
        2
    }
    if ticks != 1 || masked != 0 { ret 2 }
    if false && (1 << -1) == 0 { ret 3 }
    0
}
"#,
    );
    assert_eq!(code, 0);
    assert_eq!(
        compile_source_and_run(
            "bitwise_example",
            include_str!("../../examples/bitwise.brf")
        ),
        42,
    );
}

#[test]
fn diverging_shift_keeps_unreachable_breaks_out_of_rhs_first_inference() {
    for body in [
        "for { (1 << { ret 42 }) ^ { break } }",
        "for { (1 << { ret 42 }) == { break } }",
        "for { for (1 << { ret 42 })..{ break } {} }",
        "for { (1 << 3) ^ { break } }\n42",
        "for { for (1 << 3)..{ break } {} }\n42",
    ] {
        let source = format!("fn f(): int {{ {body} }}\nfn main(): int {{ f() }}");
        assert_eq!(
            compile_source_and_run("bitwise_rhs_first", &source),
            42,
            "{source}"
        );
    }
}

#[cfg(unix)]
#[test]
fn invalid_shift_counts_trap_before_backend_narrowing() {
    for body in [
        "1 << -1",
        "1 >> 32",
        "let x: byt = 1\n x <<= 8\n 0",
        "let x: sht = -1\n let count: sht = -1\n x >>= count\n 0",
        "let x: ulng = 1\n let count: ulng = 64\n x <<= count\n 0",
        "let count: ulng = 4294967297\n 1 << count",
        "let count: lng = -4294967295\n 1 >> count",
    ] {
        let source = format!("fn main(): int {{ {body} }}");
        assert!(
            compile_source_expect_signal("bitwise_shift_trap", &source) > 0,
            "{source}"
        );
    }
}
