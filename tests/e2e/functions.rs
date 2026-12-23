use crate::harness::{
    compile_source_and_run, compile_with_c_helper_and_run, compile_with_str_and_run,
};

#[test]
fn generic_identity_and_swap_use_concrete_value_and_reference_types() {
    let source = r#"
type Pair [first: int, second: lng]

fn identity(T: type)(value: T): T { value }

fn swap(T: type)(ref a: T, ref b: T) {
    let temp: T = a
    a = b
    b = temp
}

fn main(): int {
    let x: int = identity(int)(13)
    let y: int = identity(int)(29)
    swap(int)(x, y)
    if x != 29 || y != 13 { ret 1 }

    let first: Pair = identity(Pair)(Pair[3, 40])
    let second: Pair = identity(Pair)(Pair[7, 80])
    swap(Pair)(first, second)
    if first.first != 7 || first.second != 80 || second.first != 3 || second.second != 40 { ret 2 }

    identity([])([])
    if identity(std.Str)("brief").length != 5 { ret 3 }
    0
}
"#;
    assert_eq!(compile_source_and_run("generic_identity_swap", source), 0);
}

#[test]
fn grouped_calls_preserve_evaluation_order_and_compose_with_modules() {
    let source = r#"
mod Box(T: Any) {
    pub type Box [pub value: T]

    pub fn make(value: T)(): Box { Box[value] }

    pub fn select(U: type)(self: Box)(V: type)(fallback: U, use_fallback: V): U {
        if use_fallback { fallback } else { @convert(U, self.value) }
    }
}

fn repeat(T: type)(value: T)(count: int): T {
    if count == 0 { ret value }
    repeat(T)(value)(count - 1)
}

fn pack(a: int)(b: int): int { a * 10 + b }

fn size(T: type): ulng { @size(T) }

fn main(): int {
    let n: int = 0
    let packed: int = pack({ n += 1
        n })({ n += 2
        n })
    if packed != 13 || n != 3 { ret 1 }

    let boxed: Box(int) = Box(int).make(42)()
    if Box(int).select(int)(boxed)(bln)(0, false) != 42 { ret 2 }
    if boxed.select(int)()(bln)(31, true) != 31 { ret 3 }
    if repeat(int)(11)(5) != 11 || size(Box(int)) != 4 { ret 4 }
    0
}
"#;
    assert_eq!(compile_source_and_run("generic_grouped_calls", source), 0);
}

#[test]
fn calls_arities_abi_spilling_and_pass_by_value() {
    assert_eq!(
        compile_source_and_run(
            "fn_calls_and_abi",
            "\
fn main(): int {
    // Forward calls, omitted and explicit unit returns, and nested calls.
    noop_omitted()
    noop_explicit()
    if zero() != 10 { ret 1 }
    if multiply(add(2, 3), add(4, 5)) != 45 { ret 2 }
    if inc(double(inc(double(1)))) != 7 { ret 3 }

    // Pass-by-value isolation and caller variable protection.
    let a: int = 5
    let b: int = 7
    let r: int = bump_params(a, b)
    if r != 29 || a != 5 || b != 7 { ret 4 }

    // Left-to-right argument side effects across nested calls.
    let s: int = 1
    let packed: int = pack(
        add({ s += 1\n s }, { s *= 2\n s }),
        add({ s += 3\n s }, s)
    )
    if packed != 74 || s != 7 { ret 5 }

    // SysV ABI register + stack argument counts (7, 9, 12 ints, and mixed int/bln 10 args).
    let r7: int = sum7(id(1), id(2), id(3), id(4), id(5), id(6), id(7))
    let r9: int = sum9(id(1), id(2), id(3), id(4), id(5), id(6), id(10), id(20), id(30))
    let r12: int = sum12(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)
    if r7 != 35 || r9 != 69 || r12 != 78 { ret 6 }

    let flag: bln = true
    let flipped: bln = flip_param(flag)
    if !flag || flipped { ret 7 }
    if keep_int(1, flag, 2, flipped, 3, true, 4, false, 5, flag) != 15 { ret 8 }

    // High register pressure (16 live locals across calls that also perform div/rem).
    let v1: int = 1
    let v2: int = 2
    let v3: int = 3
    let v4: int = 4
    let v5: int = 5
    let v6: int = 6
    let v7: int = 7
    let v8: int = 8
    let v9: int = 9
    let v10: int = 10
    let v11: int = 11
    let v12: int = 12
    let c1: int = clobber(v1, v2, v3, v4, v5, v6, v7, v8)
    let c2: int = clobber(v5, v6, v7, v8, v9, v10, v11, v12)
    let live_sum: int = v1 + v2 + v3 + v4 + v5 + v6 + v7 + v8 + v9 + v10 + v11 + v12
    if live_sum != 78 || c1 != 13 || c2 != 21 { ret 9 }

    // Function name shadowed by param or inner local, then called again outside block.
    let shadowed: int = {
        let bump_self: int = bump_self(10)
        bump_self * 2
    }
    if bump_self(shadowed) != 23 { ret 10 }

    // `ident\\n(expr)` outside parens is NOT a call; inside parens it IS a call.
    let x: int = 5
    let not_call: int = {
        x
        (x + 7)
    }
    let is_call: int = (double
        (6))
    if not_call != 12 || is_call != 12 { ret 11 }

    0
}

fn noop_omitted() {
    let tmp: int = 1
}

fn noop_explicit(): [] {
    ret
}

fn zero(): int { 10 }
fn id(x: int): int { x }
fn inc(x: int): int { x + 1 }
fn double(x: int): int { x * 2 }
fn add(x: int, y: int): int { x + y }
fn multiply(x: int, y: int): int { x * y }
fn pack(a: int, b: int): int { a * 10 + b }
fn bump_self(bump_self: int): int { bump_self + 1 }

fn bump_params(x: int, y: int): int {
    x += 10
    y *= 2
    x + y
}

fn flip_param(x: bln): bln {
    x = false
    x
}

fn keep_int(
    a: int, b: bln, c: int, d: bln, e: int,
    f: bln, g: int, h: bln, i: int, j: bln
): int {
    b = false
    d = true
    a + c + e + g + i
}

fn sum7(a: int, b: int, c: int, d: int, e: int, f: int, g: int): int {
    a + b + c + d + e + f + g * 2
}

fn sum9(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int, i: int): int {
    (i - a) + (h - b) + (g - c) + d + e + f
}

fn sum12(
    a1: int, a2: int, a3: int, a4: int, a5: int, a6: int,
    a7: int, a8: int, a9: int, a10: int, a11: int, a12: int
): int {
    a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + a10 + a11 + a12
}

fn clobber(a: int, b: int, c: int, d: int, e: int, f: int, g: int, h: int): int {
    let t1: int = (a + b + c + d) / 2
    let t2: int = (e + f + g + h) % 7
    let t3: int = (a * h - b * g) / 3
    let t4: int = (c * f + d * e) % 11
    t1 + t2 + t3 + t4
}
"
        ),
        0
    );
}

#[test]
fn recursion_direct_mutual_nested_and_deep() {
    assert_eq!(
        compile_source_and_run(
            "fn_recursion",
            "\
fn fact(n: int): int {
    if n <= 1 { ret 1 }
    n * fact(n - 1)
}

fn gcd(a: int, b: int): int {
    if b == 0 { ret a }
    gcd(b, a % b)
}

fn countdown_unit(n: int) {
    if n <= 0 { ret }
    countdown_unit(n - 1)
}

fn ack(m: int, n: int): int {
    if m == 0 { ret n + 1 }
    if n == 0 { ret ack(m - 1, 1) }
    ack(m - 1, ack(m, n - 1))
}

// 3-way mutual recursion (both int and bln).
fn step_a(n: int): int {
    if n <= 0 { ret 1 }
    1 + step_b(n - 1)
}
fn step_b(n: int): int {
    if n <= 0 { ret 2 }
    2 + step_c(n - 1)
}
fn step_c(n: int): int {
    if n <= 0 { ret 3 }
    3 + step_a(n - 1)
}

fn is_mult3(n: int): bln {
    if n == 0 { ret true }
    rem2(n - 1)
}
fn rem1(n: int): bln {
    if n == 0 { ret false }
    is_mult3(n - 1)
}
fn rem2(n: int): bln {
    if n == 0 { ret false }
    rem1(n - 1)
}

// Recursion with 10-arg stack ABI and frame isolation.
fn abi_rec(
    n: int, flag: bln, u1: [],
    a: int, b: int, c: int, d: int, e: int, f: int, g: int
): int {
    let sum: int = a + b + c + d + e + f + g + n
    if n <= 0 {
        if flag { ret sum } else { ret -sum }
    }
    abi_rec(n - 1, !flag, [], b, c, d, e, f, g, a) + sum
}

// Recursion inside loops and short-circuit guards against infinite recursion.
fn partitions(n: int, max_k: int): int {
    if n == 0 { ret 1 }
    let ways: int = 0
    for k: int in 1..=max_k {
        if k > n { break }
        ways += partitions(n - k, k)
    }
    ways
}

fn infinite_bomb(n: int): bln {
    infinite_bomb(n + 1)
}

fn sum_down(n: int): int {
    if n <= 0 { ret 0 }
    n + sum_down(n - 1)
}

fn main(): int {
    if false { ret main() }
    countdown_unit(10)

    if fact(0) != 1 || fact(7) != 5040 { ret 1 }
    if gcd(1071, 462) != 21 || gcd(17, 13) != 1 { ret 2 }
    if ack(3, 3) != 61 { ret 3 }
    if step_a(4) != 9 || step_a(6) != 13 || step_b(5) != 12 { ret 4 }
    if !is_mult3(9) || is_mult3(10) || !rem1(10) || !rem2(11) { ret 5 }
    if abi_rec(4, true, [], 1, 2, 3, 4, 5, 6, 7) != 150 { ret 6 }
    if partitions(10, 10) != 42 { ret 7 }
    if (false && infinite_bomb(0)) || !(true || infinite_bomb(0)) { ret 8 }
    if sum_down(5000) != 12502500 { ret 9 }

    0
}
"
        ),
        0
    );
}

#[test]
fn symbol_isolation_from_libc_qbe_and_runtime() {
    assert_eq!(
        compile_with_str_and_run(
            "fn_symbol_isolation",
            "\
use std.Str

fn exit(x: int): int { x + 1 }
fn abs(x: int): int { -x }
fn puts(x: int): int { x * 2 }
fn malloc(x: int): int { x + 3 }
fn printf(x: int): int { x + 4 }
fn div(a: int, b: int): int { a / b }
fn rem(a: int, b: int): int { a % b }
fn jmp(x: int): int { x }
fn call(x: int): int { x }
fn start(x: int): int { x }
fn alloc4(x: int): int { x }
fn _start(x: int): int { x + 5 }
fn rax(rsp: int): int { rsp + 1 }
fn rdi(rsi: int): int { rsi + 1 }
fn loadw(int: int): int { int + 1 }
fn str0(): int { 10 }
fn __brief_str_0(): int { 20 }
fn str(): int { 12 }

fn fn_1(let_1: int, _: int): int {
    let __: int = let_1 + _
    __ + 1
}

fn main(): int {
    let s: Str = \"hello\"
    if !s.eq(\"hello\") || s.eq(\"world\") { ret 1 }
    let sum: int = exit(1) + abs(-2) + puts(3) + malloc(1) + printf(1) +
        div(10, 2) + rem(7, 4) + jmp(1) + call(1) + start(1) +
        alloc4(1) + _start(1) + rax(1) + rdi(1) + loadw(1)
    if sum != 43 { ret 2 }
    if str0() + __brief_str_0() + str() != 42 { ret 3 }
    if fn_1(10, 20) != 31 { ret 4 }
    0
}
"
        ),
        0
    );
}

#[test]
fn extern_c_ffi_interop() {
    assert_eq!(
        compile_source_and_run(
            "extern_c_ffi",
            "\
type Point [
    x: int
    y: int
]

extern fn malloc(size: ulng): ref byt
extern fn calloc(nmemb: ulng, size: ulng): ref byt
extern fn realloc(ref ptr: byt, size: ulng): ref byt
extern fn free(ref memory: byt)
extern fn memset(ref dst: byt, c: int, n: ulng): ref byt
extern fn memcpy(ref dst: Point, ref src: Point, n: ulng): ref Point
extern fn memcmp(ref a: byt, ref b: byt, n: ulng): int
extern fn memchr(ref s: byt, c: int, n: ulng): ref byt
extern fn abs(n: int): int
extern fn labs(n: lng): lng
extern fn htons(hostshort: usht): usht
extern fn ntohs(netshort: usht): usht
extern fn strtod(ref nptr: byt, ref endptr: byt): dbl
extern fn strtof(ref nptr: byt, ref endptr: byt): flt
extern fn unused_nonexistent_c_symbol(x: int): int

fn main(): int {
    // Base example: malloc, null check, write, read, and free.
    ref memory: byt = malloc(10)
    if memory.adr == null {
        ret 1
    }
    memory = 65
    if memory != 65 {
        free(memory)
        ret 2
    }

    // Discarded `ref`-returning call (`memset`), pointer arithmetic across allocated bytes, and `memchr`.
    memset(memory, 66, 10)
    memory.adr += 3
    memory = 90
    memory.adr -= 3

    ref found: byt = memchr(memory, 90, 10)
    if found.adr == null || found != 90 {
        free(memory)
        ret 3
    }
    ref missing: byt = memchr(memory, 99, 10)
    if missing.adr != null {
        free(memory)
        ret 4
    }
    // Discarding a `ref`-returning call that returns `null` must not dereference or crash.
    memchr(memory, 99, 10)

    // `calloc`, `realloc`, `memcmp`, and `free(null)`.
    ref zeroed: byt = calloc(4, 1)
    if zeroed.adr == null || zeroed != 0 {
        free(memory)
        free(zeroed)
        ret 5
    }
    ref grown: byt = realloc(zeroed, 16)
    if grown.adr == null {
        free(memory)
        free(zeroed)
        ret 6
    }
    memset(grown, 66, 3)
    if memcmp(memory, grown, 3) != 0 {
        free(memory)
        free(grown)
        ret 7
    }
    free(memory)
    free(grown)
    free(null)

    // Passing `ref Record` to C (`memcpy`).
    let src: Point = Point[11, 31]
    let dst: Point = Point[0, 0]
    ref copied: Point = memcpy(dst, src, 8)
    if copied.adr != dst.adr || dst.x != 11 || dst.y != 31 {
        ret 8
    }

    // Signed/unsigned numeric C ABI calls: `int`, `lng`, `usht`, `flt`, `dbl`.
    if abs(-42) != 42 { ret 9 }
    if labs(-10000000000) != 10000000000 { ret 10 }
    let port: usht = 4660
    if ntohs(htons(port)) != port { ret 11 }

    // Build a NUL-terminated C string `3.5` in allocated memory for `strtod` / `strtof`.
    ref buf: byt = malloc(4)
    if buf.adr == null { ret 12 }
    ref cur: byt = buf
    cur = 51 // '3'
    cur.adr += 1
    cur = 46 // '.'
    cur.adr += 1
    cur = 53 // '5'
    cur.adr += 1
    cur = 0
    let d: dbl = strtod(buf, null)
    let f: flt = strtof(buf, null)
    free(buf)
    if d != 3.5 || f != 3.5 { ret 13 }

    0
}
"
        ),
        0
    );
}

#[test]
fn extern_c_abi_edge_cases() {
    let c_helper = r#"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// Subword returns compiled with -O2 leave upper bits of %eax dirty on x86-64 SysV ABI.
uint8_t c_dirty_u8(uint32_t a, uint32_t b) { return (uint8_t)(a + b); }
int16_t c_dirty_i16(int32_t a, int32_t b) { return (int16_t)(a + b); }
uint16_t c_dirty_u16(uint32_t a, uint32_t b) { return (uint16_t)(a + b); }
bool c_dirty_bool(int32_t a, int32_t b) { return a > b; }

// 10 integer/subword/pointer args: 6 GP regs + 4 stack slots.
int64_t c_sum_10_gp(
    uint8_t a, bool b, int16_t c, uint16_t d, int32_t e, uint32_t f,
    int64_t g, uint64_t h, uint32_t ch, int32_t *out
) {
    int64_t total = (int64_t)a + (b ? 10 : 0) + (int64_t)c + (int64_t)d
        + (int64_t)e + (int64_t)f + g + (int64_t)h + (int64_t)ch;
    if (out != NULL) {
        *out = (int32_t)(total & 0x7fffffff);
    }
    return total;
}

// 10 floating-point args: 8 XMM regs + 2 stack slots.
double c_sum_10_fp(
    float a, double b, float c, double d, float e,
    double f, float g, double h, float i, double j
) {
    return (double)a + b + (double)c + d + (double)e
        + f + (double)g + h + (double)i + j;
}

// Interleaved GP and XMM args (SysV assigns GP and XMM registers independently).
float c_mixed_gp_fp(int32_t a, float b, int64_t c, double d, uint8_t e, float f) {
    return (float)a + b + (float)c + (float)d + (float)e + f;
}

// Padded struct layout verification: must match Brief's `type Padded`.
struct Padded {
    uint8_t tag;
    int32_t val;
    bool flag;
    int64_t big;
};

int32_t c_check_and_mutate_padded(struct Padded *p) {
    if (sizeof(struct Padded) != 24
        || offsetof(struct Padded, tag) != 0
        || offsetof(struct Padded, val) != 4
        || offsetof(struct Padded, flag) != 8
        || offsetof(struct Padded, big) != 16) {
        return -1;
    }
    if (p->tag != 7 || p->val != -123 || !p->flag || p->big != 9000000000LL) {
        return -2;
    }
    p->tag = 250;
    p->val = 456;
    p->flag = false;
    p->big = -8000000000LL;
    return 0;
}

// Mutates a caller's local through a pointer; tests reload after extern call.
void c_inc(int32_t *x) { *x += 5; }

// Returns a pointer to static C storage (for direct `c_slot() = ...` / `+=`).
static int32_t g_slot = 10;
int32_t *c_slot(void) { return &g_slot; }

// Always returns NULL (for discarded-call / null-check safety).
int32_t *c_null_ptr(void) { return NULL; }

// UTF-32 code point round-trip.
uint32_t c_next_chr(uint32_t c) { return c + 1; }
"#;

    let brief_src = "\
type Padded [
    tag: byt
    val: int
    flag: bln
    big: lng
]

extern fn c_dirty_u8(a: uint, b: uint): byt
extern fn c_dirty_i16(a: int, b: int): sht
extern fn c_dirty_u16(a: uint, b: uint): usht
extern fn c_dirty_bool(a: int, b: int): bln
extern fn c_sum_10_gp(
    a: byt, b: bln, c: sht, d: usht, e: int, f: uint,
    g: lng, h: ulng, ch: chr, ref out: int
): lng
extern fn c_sum_10_fp(
    a: flt, b: dbl, c: flt, d: dbl, e: flt,
    f: dbl, g: flt, h: dbl, i: flt, j: dbl
): dbl
extern fn c_mixed_gp_fp(a: int, b: flt, c: lng, d: dbl, e: byt, f: flt): flt
extern fn c_check_and_mutate_padded(ref p: Padded): int
extern fn c_inc(ref x: int)
extern fn c_slot(): ref int
extern fn c_null_ptr(): ref int
extern fn c_next_chr(c: chr): chr

fn diverge_before_extern(): int {
    c_inc({ ret 42 })
    0
}

fn main(): int {
    // 1. Subword C returns with dirty upper %eax bits must normalize cleanly.
    let u8_a: byt = c_dirty_u8(305419776, 5)
    let u8_wrap: byt = c_dirty_u8(255, 1)
    if u8_a != 5 || @convert(int, u8_a) != 5 || u8_wrap != 0 || @convert(int, u8_wrap) != 0 { ret 1 }

    let i16_neg: sht = c_dirty_i16(305397760, -5)
    if i16_neg != -5 || @convert(int, i16_neg) != -5 || !(i16_neg < 0) { ret 2 }

    let u16_hi: usht = c_dirty_u16(305397760, 50000)
    if u16_hi != 50000 || @convert(int, u16_hi) != 50000 { ret 3 }

    let b_t: bln = c_dirty_bool(10, 2)
    let b_f: bln = c_dirty_bool(2, 10)
    if !b_t || b_f || (b_t == b_f) || !(b_t == true) || !(b_f == false) { ret 4 }

    // 2. 10 GP args (register + stack), 10 FP args (XMM + stack), and interleaved GP/XMM args.
    let out_val: int = 0
    let gp_total: lng = c_sum_10_gp(200, true, -50, 60000, -100, 1000, -500, 2000, 'A', out_val)
    // 200 + 10 - 50 + 60000 - 100 + 1000 - 500 + 2000 + 65 = 62625
    if gp_total != 62625 || out_val != 62625 { ret 5 }
    if c_sum_10_gp(1, false, 2, 3, 4, 5, 6, 7, '0', null) != 76 { ret 6 }

    let fp_total: dbl = c_sum_10_fp(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.5)
    if fp_total != 55.5 { ret 7 }

    let mixed: flt = c_mixed_gp_fp(-2, 1.5, 10, 2.5, 4, 0.5)
    if mixed != 16.5 { ret 8 }

    // 3. Padded struct layout match and in-place mutation through `ref Padded`.
    let pad: Padded = Padded[7, -123, true, 9000000000]
    if c_check_and_mutate_padded(pad) != 0 { ret 9 }
    if pad.tag != 250 || pad.val != 456 || pad.flag || pad.big != -8000000000 { ret 10 }

    // 4. Non-ref local mutated by C via `ref` must reload updated value after call.
    let x: int = 10
    c_inc(x)
    c_inc(x)
    if x != 20 { ret 11 }

    // 5. Direct assignment through `extern fn` returning `ref int`, plus `null` return safety.
    if c_slot() != 10 { ret 12 }
    c_slot() = 40
    c_slot() += 2
    if c_slot() != 42 { ret 13 }

    if c_null_ptr().adr != null { ret 14 }
    ref np: int = c_null_ptr()
    if np.adr != null { ret 15 }
    // Discarded null-returning extern calls in statement, parenthesized, and `for` tail positions.
    c_null_ptr()
    (c_null_ptr())
    np
    for i: int in 0..3 {
        c_null_ptr()
    }

    // 6. UTF-32 `chr` round-trip, local shadowing an extern fn, and diverging arg.
    let smile: chr = c_next_chr('😀')
    if @convert(uint, smile) != 128513 { ret 16 }

    let shadowed: int = {
        let c_slot: int = c_slot() + 8
        c_slot
    }
    if shadowed != 50 || c_slot() != 42 { ret 17 }
    if diverge_before_extern() != 42 { ret 18 }

    0
}
";

    assert_eq!(
        compile_with_c_helper_and_run("extern_c_abi_edges", brief_src, c_helper),
        0
    );
}
