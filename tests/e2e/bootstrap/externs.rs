use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::{LIBC_SOURCE, REPO_ROOT};

use super::{
    assert_failure, assert_ok, build_eval_wrapper, build_stage1, run_both_files, run_both_linking,
};

#[test]
fn extern_calls_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_externs_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create extern test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let helper = dir.join("helper.c");
    let object = dir.join("helper.o");
    // Same C ABI cases as the Rust compiler's extern tests: dirty upper
    // return bits, register/stack arguments, padded references and nulls.
    fs::write(
        &helper,
        r#"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
uint8_t abi_u8(uint32_t a, uint32_t b) { return (uint8_t)(a + b); }
int16_t abi_i16(int32_t a, int32_t b) { return (int16_t)(a + b); }
uint16_t abi_u16(uint32_t a, uint32_t b) { return (uint16_t)(a + b); }
bool abi_bool(int32_t a, int32_t b) { return a > b; }
int64_t abi_gp(uint8_t a, bool b, int16_t c, uint16_t d, int32_t e, uint32_t f,
               int64_t g, uint64_t h, uint32_t ch, int32_t *out) {
    int64_t total = a + b + c + d + (int64_t)e + f + g + (int64_t)h + ch;
    *out = (int32_t)total;
    return total;
}
double abi_fp(float a, double b, float c, double d, float e,
              double f, float g, double h, float i, double j) {
    return a + b + c + d + e + f + g + h + i + j;
}
float abi_mixed(int32_t a, float b, int64_t c, double d, uint8_t e, float f) {
    return (float)(a + b + (double)c + d + e + f);
}
struct Padded { uint8_t tag; int32_t val; bool flag; int64_t big; };
int32_t abi_mutate(struct Padded *p) {
    if (sizeof(*p) != 24 || offsetof(struct Padded, val) != 4 || offsetof(struct Padded, big) != 16
        || p->tag != 7 || p->val != -123 || !p->flag || p->big != INT64_C(9000000000)) return 1;
    p->tag = 250;
    p->val = 42;
    p->flag = false;
    p->big = -INT64_C(8000000000);
    return 0;
}
static int32_t saved = 10;
int32_t *abi_slot(void) { return &saved; }
int32_t *abi_null(void) { return NULL; }
uint32_t abi_next_chr(uint32_t c) { return c + 1; }
"#,
    )
    .expect("write C ABI helper");
    assert_ok(
        Command::new("cc")
            .args(["-O2", "-c"])
            .arg(&helper)
            .arg("-o")
            .arg(&object),
    );

    let declarations = dir.join("ffi.brf");
    let source = dir.join("main.brf");
    fs::write(
        &declarations,
        r#"
mod C {
    pub type Padded[pub tag: byt, pub val: int, pub flag: bln, pub big: lng]
    pub extern fn abi_u8(a: uint, b: uint): byt
    pub extern fn abi_i16(a: int, b: int): sht
    pub extern fn abi_u16(a: uint, b: uint): usht
    pub extern fn abi_bool(a: int, b: int): bln
    pub extern fn abi_gp(a: byt, b: bln, c: sht, d: usht, e: int, f: uint, g: lng, h: ulng, ch: chr, ref out: int): lng
    pub extern fn abi_fp(a: flt, b: dbl, c: flt, d: dbl, e: flt, f: dbl, g: flt, h: dbl, i: flt, j: dbl): dbl
    pub extern fn abi_mixed(a: int, b: flt, c: lng, d: dbl, e: byt, f: flt): flt
    pub extern fn abi_mutate(ref p: Padded): int
    pub extern fn abi_slot(): ref int
    pub extern fn abi_null(): ref int
    pub extern fn abi_next_chr(c: chr): chr
    pub extern fn abs(x: int): int
    pub extern fn malloc(count: ulng): ref byt
    pub extern fn free(ref p: byt)
    pub extern fn unused_missing_c_symbol(): int
}
"#,
    )
    .unwrap();
    fs::write(
        &source,
        r#"
mod Other { pub extern fn abs(n: int): int }
fn abs(n: int): int { n + 1 }
fn early(): int { C.abs({ ret 42 }) }
fn main(): int {
    if C.abi_u8(305419776, 5) != 5 || C.abi_u8(255, 1) != 0 { ret 1 }
    if C.abi_i16(305397760, -5) != -5 || C.abi_u16(305397760, 50000) != 50000 { ret 2 }
    if C.abi_bool(10, 2) != true || C.abi_bool(2, 10) != false { ret 3 }
    let out: int = 0
    if C.abi_gp(1, true, -3, 4, 5, 6, 7, 8, 'A', out) != 94 || out != 94 { ret 4 }
    if C.abi_fp(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0) != 55.0 { ret 5 }
    if C.abi_mixed(1, 2.5, 3, 4.5, 5, 6.0) != 22.0 { ret 6 }
    let padded: C.Padded = C.Padded[7, -123, true, 9000000000]
    if C.abi_mutate(padded) != 0 || padded.tag != 250 || padded.val != 42 || padded.flag || padded.big != -8000000000 { ret 7 }
    C.abi_slot() = 20
    C.abi_slot() += 22
    if C.abi_slot() != 42 || C.abi_slot().adr == null { ret 8 }
    C.abi_null()
    { C.abi_null() }
    if C.abi_null().adr != null || C.abi_next_chr('A') != 'B' { ret 9 }
    if abs(-2) != -1 || C.abs(-42) != 42 || Other.abs(-42) != 42 { ret 10 }
    ref byte: byt = C.malloc(1)
    if byte.adr == null { ret 11 }
    byte = 42
    let result: int = @convert(int, byte)
    C.free(byte)
    C.free(null)
    if early() != 42 { ret 12 }
    result
}
"#,
    )
    .unwrap();
    for result in run_both_linking(
        &dir,
        &stage1,
        &[&source, &declarations],
        &[&wrapper, &object],
    ) {
        assert!(result.status.success(), "{}", result.status);
        assert_eq!(result.stdout, b"42\n");
    }

    // An explicitly supplied standard module now works without building a
    // local imitation of its declarations or teaching stage 1 to load std.
    fs::write(
        &source,
        r#"
use std.Sys.LibC
fn main(): int {
    ref bytes: byt = @stack(byt, 3)
    ref second: byt = bytes.adr + 1
    ref zero: byt = bytes.adr + 2
    bytes = 52
    second = 50
    zero = 0
    @convert(int, LibC.strtod(bytes, null))
}
"#,
    )
    .unwrap();
    for result in run_both_files(&dir, &stage1, &[&source, Path::new(LIBC_SOURCE)], &wrapper) {
        assert!(result.status.success(), "{}", result.status);
        assert_eq!(result.stdout, b"42\n");
    }

    for (input, diagnostic) in [
        ("extern fn main(): int", "cannot declare `main` as `extern`"),
        (
            "extern fn __brief_f0()\nfn main(): int { 0 }",
            "reserved `__brief_` prefix",
        ),
        (
            "extern fn c() {}\nfn main(): int { 0 }",
            "extern function cannot have a body",
        ),
        (
            "extern fn c(T: type)\nfn main(): int { 0 }",
            "`extern fn` cannot have type parameters",
        ),
        (
            "extern fn c(a: int)(b: int)\nfn main(): int { 0 }",
            "`extern fn` must have a single runtime parameter group",
        ),
        (
            "extern fn c(a: [], b: int)\nfn main(): int { 0 }",
            "zero-sized type `[]` is not allowed as an `extern` parameter",
        ),
        (
            "type Empty[]\nextern fn c(): Empty\nfn main(): int { 0 }",
            "zero-sized type `Empty` is not allowed in `extern` function signatures",
        ),
        (
            "type R[int]\nextern fn c(a: R)\nfn main(): int { 0 }",
            "record type `R` cannot be passed by value",
        ),
        (
            "type R[int]\nextern fn c(): R\nfn main(): int { 0 }",
            "record type `R` cannot be returned by value",
        ),
        (
            "extern fn c(a: int, a: int)\nfn main(): int { 0 }",
            "duplicate parameter `a`",
        ),
        (
            "mod A { pub extern fn c(x: int): int }\nmod B { pub extern fn c(x: lng): int }\nfn main(): int { 0 }",
            "conflicting `extern` declaration for `c`",
        ),
        (
            "mod A { pub extern fn c(x: int): int }\nmod B { pub extern fn c(x: int): lng }\nfn main(): int { 0 }",
            "conflicting `extern` declaration for `c`",
        ),
        (
            "extern fn c(x: int): int\nfn main(): int { c(true) }",
            "expected `int`, found `bln`",
        ),
        (
            "extern fn c(x: int): int\nfn main(): int { c() }",
            "wrong number of arguments to function `c`",
        ),
    ] {
        fs::write(&source, input).expect("write invalid extern case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {input}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }
    fs::remove_dir_all(&dir).expect("remove extern test directory");
}
