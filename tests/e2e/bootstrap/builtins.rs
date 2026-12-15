use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::REPO_ROOT;

use super::{assert_failure, build_eval_wrapper, build_stage1, run_both};

#[test]
fn scalar_builtins_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_builtins_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create builtin test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("builtins.brf");

    // Adapted from tests/e2e/{builtins,primitives}.rs within the stage-1 subset.
    for body in [
        r#"
    let x: byt = @convert(byt, (254 + 1))
    let y: sht = @convert(sht, x)
    let z: usht = @convert(usht, y)
    let n: int = @convert(int, z)
    let u: uint = @convert(uint, n)
    let l: lng = @convert(lng, u)
    let ul: ulng = @convert(ulng, l)
    if @convert(byt, ul) != x { ret 1 }
    let negative: sht = @min(sht)
    let wide: lng = @convert(lng, negative)
    if wide != -32768 || @convert(sht, wide) != negative || @convert(int, wide) != -32768 { ret 2 }
    if @convert(lng, @max(uint)) != 4294967295 || @convert(ulng, 1 << 63) != 9223372036854775808 { ret 3 }
    if @convert(byt, 255 + 1) != 0 || @convert(byt, if true { 255 } else { 0 }) != 255 { ret 4 }
    let b: bln = @convert(bln, true)
    @convert([], { [] })
    if b { 42 } else { @trap() }
"#,
        r#"
    let f: flt = @convert(flt, 1.0 + 0.5)
    let d: dbl = @convert(dbl, f)
    if d != 1.5 || @convert(flt, d) != f || @convert(flt, -42) != -42.0 { ret 1 }
    if @convert(dbl, @max(uint)) != 4294967295.0 || @convert(dbl, @max(ulng)) != 18446744073709551616.0 { ret 2 }
    if @convert(flt, @min(sht)) != -32768.0 || @convert(dbl, @min(lng)) != -9223372036854775808.0 { ret 3 }
    if @convert(int, -3.9) != -3 || @convert(byt, 255.9) != 255 || @convert(byt, -0.5) != 0 { ret 4 }
    if @convert(sht, -32768.9) != -32768 || @convert(usht, 65535.9) != 65535 { ret 5 }
    if @convert(int, -2147483648.9) != -2147483648 || @convert(uint, 4294967295.9) != 4294967295 { ret 6 }
    if @convert(int, @convert(flt, -2147483648.0)) != @min(int) { ret 7 }
    if @convert(uint, @convert(flt, 4294967040.0)) != 4294967040 { ret 8 }
    if @convert(lng, -9223372036854775808.0) != @min(lng) || @convert(lng, @convert(flt, -9223372036854775808.0)) != @min(lng) { ret 9 }
    if @convert(ulng, 1e19) != 10000000000000000000 || @convert(ulng, @convert(flt, 18446742974197923840.0)) != 18446742974197923840 { ret 10 }
    if @convert(int, -0.0) != 0 || @convert(uint, @convert(flt, -0.5)) != 0 { ret 11 }
    let rounded: ulng = 9223372586610589697
    if @convert(flt, rounded) <= @convert(flt, @convert(dbl, rounded)) { ret 12 }
    if @convert(flt, { 1e40 }) <= @max(flt) { ret 13 }
    42
"#,
        r#"
    if @convert(chr, 0) != '\0' || @convert(chr, 65) != 'A' { ret 1 }
    if @convert(uint, '🚀') != 128640 || @convert(chr, 55295) != '\u{D7FF}' { ret 2 }
    if @convert(chr, 57344) != '\u{E000}' || @convert(chr, 1114111) != '\u{10FFFF}' { ret 3 }
    if @hash(0) != 0 || @hash(1) != 12994781566227106604 || @hash(true) != @hash(1) { ret 4 }
    if @hash(-1) != 7256831767414464289 || @hash(@convert(lng, -1)) != @hash(@max(ulng)) { ret 5 }
    if @hash(@max(byt)) != 1297215527019907880 || @hash('A') != @hash(@convert(uint, 65)) { ret 6 }
    if @hash(@convert(sht, -1)) != @hash(@max(uint)) || @hash(@max(usht)) != @hash(65535) { ret 7 }
    42
"#,
        r#"
    if @min(byt) != 0 || @max(byt) != 255 || @min(sht) != -32768 || @max(sht) != 32767 { ret 1 }
    if @min(usht) != 0 || @max(usht) != 65535 || @min(int) != -2147483648 || @max(int) != 2147483647 { ret 2 }
    if @min(uint) != 0 || @max(uint) != 4294967295 || @min(lng) != -9223372036854775808 || @max(lng) != 9223372036854775807 { ret 3 }
    if @min(ulng) != 0 || @max(ulng) != 18446744073709551615 { ret 4 }
    if @min(flt) != -3.4028234663852886e38 || @max(flt) != 3.4028234663852886e38 { ret 5 }
    if @min(dbl) != -1.7976931348623157e308 || @max(dbl) != 1.7976931348623157e308 { ret 6 }
    if @size(byt) != 1 || @size(bln) != 1 || @size(sht) != 2 || @size(usht) != 2 { ret 7 }
    if @align(int) != 4 || @align(uint) != 4 || @align(chr) != 4 || @align(flt) != 4 { ret 8 }
    if @size(lng) != 8 || @size(ulng) != 8 || @align(dbl) != 8 || @size([]) != 0 || @align([]) != 1 { ret 9 }
    let int: lng = 42
    if @size(int) != 8 || @max(int) != 2147483647 || @convert(int, int) != 42 { ret 10 }
    if @size(1 + 2) != 4 || @align(1.5) != 8 || @size(@align([])) != 8 { ret 11 }
    42
"#,
        r#"
    let hits: int = 0
    let size: ulng = @size({
        let temporary: dbl = 1.25
        hits += 1
        if true { @convert(byt, 4294967295.0 / 0.0) }
        if @align(temporary) != 8 { @trap() }
        @size(bomb())
    })
    let temporary: int = 42
    if hits != 0 || size != 8 || @align(temporary) != 4 { ret 1 }
    false && @trap()
    if false { @trap() }
    for {
        @size({ if true { break }
            1
        })
        ret temporary
    }
"#,
        r#"
    @convert(int, { ret 42 })
"#,
        r#"
    @hash({ ret 42 })
"#,
        r#"
    let n: int = 40
    let x: int = @convert(int, { n += 1
        @convert(dbl, n) + 1.9
    })
    if n == 41 { x } else { @trap() }
"#,
    ] {
        fs::write(
            &source,
            format!("fn main(): int {{\n{body}\n}}\nfn bomb(): int {{ @trap() }}\n"),
        )
        .expect("write builtin case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, b"42\n", "{body}");
        }
    }

    for (body, diagnostic) in [
        ("@convert(int)", "expects 2 arguments"),
        ("@trap(1)", "expects 0 arguments"),
        ("@size(int, lng)\n0", "expects 1 argument"),
        ("@hash()\n0", "expects 1 argument"),
        ("@missing()", "unknown compiler builtin"),
        ("@convert(7, 0)", "expected type"),
        ("@convert(Missing, 0)", "unknown type `Missing`"),
        ("@convert(int, true)", "cannot convert `bln` to `int`"),
        ("@convert(bln, 1)\n0", "cannot convert `int` to `bln`"),
        ("@convert(int, 'A')", "cannot convert `chr` to `int`"),
        (
            "let x: int = 65\n@convert(chr, x)\n0",
            "cannot convert `int` to `chr`",
        ),
        (
            "@convert(chr, -1)\n0",
            "cannot apply unary `-` to unsigned type `uint`",
        ),
        (
            "@convert(byt, 256)\n0",
            "integer literal does not fit in `byt`",
        ),
        (
            "@convert(flt, 1e40)\n0",
            "float literal does not fit in `flt`",
        ),
        ("@max([])\n0", "requires a primitive numeric type"),
        ("@hash(1.0)\n0", "cannot hash `dbl`"),
        ("@hash([])\n0", "cannot hash values of type `[]`"),
        ("@size(missing)\n0", "undefined variable or type `missing`"),
        ("@size(1 + false)\n0", "expected numeric type"),
        (
            "@align(@trap())\n0",
            "cannot get alignment of diverging expression",
        ),
        (
            "@size({ ret 1 })\n0",
            "cannot get size of diverging expression",
        ),
        ("@size({ let t: int = 1\nt })\nt", "undefined variable `t`"),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid builtin case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    #[cfg(unix)]
    for body in [
        "@trap()",
        "@convert(int, @trap())",
        "@hash(@trap())\n0",
        "let x: int = 256\n@convert(byt, x)\n0",
        "@convert(byt, { 255 + 1 })\n0",
        "let x: int = -1\n@convert(uint, x)\n0",
        "@convert(int, @max(uint))",
        "@convert(sht, @min(lng))\n0",
        "@convert(lng, @max(ulng))\n0",
        "@convert(ulng, @min(lng))\n0",
        "@convert(chr, 55296)\n0",
        "@convert(chr, 57343)\n0",
        "@convert(chr, 1114112)\n0",
        "let z: dbl = 0.0\n@convert(int, z / z)",
        "let z: flt = 0.0\n@convert(int, z / z)",
        "@convert(int, 1.0 / 0.0)",
        "@convert(int, -1.0 / 0.0)",
        "@convert(byt, -1.0)\n0",
        "@convert(sht, -32769.0)\n0",
        "@convert(usht, 65536.0)\n0",
        "@convert(int, @convert(flt, -2147483904.0))",
        "@convert(int, -2147483649.0)",
        "@convert(uint, 4294967296.0)\n0",
        "@convert(lng, 9223372036854775808.0)\n0",
        "@convert(ulng, 18446744073709551616.0)\n0",
    ] {
        use std::os::unix::process::ExitStatusExt;
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n")).expect("write trap case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove builtin test directory");
}
