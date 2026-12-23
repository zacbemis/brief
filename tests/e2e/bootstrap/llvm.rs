use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use crate::harness::{REPO_ROOT, VENDORED_QBE};

use super::{assert_ok, build_stage1};

fn compiler_sources(root: &Path) -> Vec<PathBuf> {
    include_str!("../../../compiler/sources.txt")
        .lines()
        .map(|name| root.join("compiler").join(name))
        .collect()
}

fn assert_no_brief_temps(dir: &Path) {
    for entry in fs::read_dir(dir).expect("read temp directory") {
        let entry = entry.expect("read temp directory entry");
        let name = entry.file_name();
        let name = name.to_string_lossy();
        assert!(!name.contains(".brief-"), "left temporary file {}", name);
    }
}

fn text_size(path: &Path) -> u64 {
    let output = Command::new("size")
        .arg("-A")
        .arg(path)
        .output()
        .expect("run size");
    assert!(
        output.status.success(),
        "size failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    let line = text
        .lines()
        .find(|line| line.split_whitespace().next() == Some(".text"))
        .expect("missing .text section");
    line.split_whitespace()
        .nth(1)
        .expect("missing .text size")
        .parse()
        .expect("parse .text size")
}

fn build_mode(stage1: &Path, source: &Path, output: &Path, mode: &str) -> Output {
    let mut command = Command::new(stage1);
    if mode == "release" {
        command.arg("--release");
    } else if mode == "small" {
        command.arg("--small");
    }
    command
        .arg(source)
        .arg("-o")
        .arg(output)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .env("CLANG", "clang")
        .output()
        .expect("run stage 1 build")
}

fn assert_native_parity(
    dir: &Path,
    stage1: &Path,
    name: &str,
    source: &str,
    args: &[&str],
    expected_code: Option<i32>,
) -> Vec<Output> {
    let source_path = dir.join(format!("{name}.brf"));
    fs::write(&source_path, source).expect("write parity source");
    let mut outputs = Vec::new();
    for mode in ["qbe", "release", "small"] {
        let exe = dir.join(format!("{name}-{mode}"));
        let build = build_mode(stage1, &source_path, &exe, mode);
        assert!(
            build.status.success(),
            "{name} {mode} build failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let temp = PathBuf::from(format!("{}.ll", exe.display()));
        if mode != "qbe" {
            assert!(
                !temp.exists(),
                "{name} {mode} left temp IR at {}",
                temp.display()
            );
        }
        let output = Command::new(&exe)
            .args(args)
            .output()
            .unwrap_or_else(|err| panic!("run {name} {mode}: {err}"));
        outputs.push(output);
    }
    let qbe = &outputs[0];
    for (idx, mode) in ["release", "small"].iter().enumerate() {
        let other = &outputs[idx + 1];
        assert_eq!(
            other.status.code(),
            qbe.status.code(),
            "{name} {mode} status differs from QBE"
        );
        assert_eq!(
            other.stdout, qbe.stdout,
            "{name} {mode} stdout differs from QBE"
        );
        assert_eq!(
            other.stderr, qbe.stderr,
            "{name} {mode} stderr differs from QBE"
        );
    }
    if let Some(code) = expected_code {
        assert_eq!(qbe.status.code(), Some(code), "{name} exit status");
    }
    outputs
}

#[test]
fn emit_llvm_writes_valid_ir_to_stdout_and_file() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_emit_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create emit-llvm test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("program.brf");
    fs::write(
        &source,
        r#"
use std.Str

type Point[x: int, y: lng]

fn make(p: Point): Point {
    p.y += 1
    p
}

fn main(): int {
    let p: Point = Point[3, 4]
    let q: Point = make(p)
    let s: Str = "a\"b\\c\né"
    if q.x != 3 || q.y != 5 { ret 1 }
    if s.len() != 8 { ret 2 }
    42
}
"#,
    )
    .expect("write emit-llvm source");
    let env_std = Path::new(REPO_ROOT).join("std");

    let emitted = assert_ok(
        Command::new(&stage1)
            .arg("--emit-llvm")
            .arg(&source)
            .env("BRIEF_STD", &env_std),
    );
    assert!(
        emitted.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&emitted.stderr)
    );
    let text = String::from_utf8(emitted.stdout.clone()).expect("UTF-8 LLVM IR");
    assert!(
        text.contains("@__brief_str_0 = private unnamed_addr constant ["),
        "{text}"
    );
    assert!(text.contains("\\22"), "quote not hex escaped:\n{text}");
    assert!(text.contains("\\5C"), "backslash not hex escaped:\n{text}");
    assert!(text.contains("\\0A"), "newline not hex escaped:\n{text}");
    assert!(
        text.contains("\\C3\\A9"),
        "non-ASCII not hex escaped:\n{text}"
    );
    assert!(text.contains("ptr readonly %in0"), "{text}");
    assert!(
        text.contains(
            "call void @llvm.memcpy.p0.p0.i64(ptr align 8 %p0, ptr %in0, i64 16, i1 false)"
        ),
        "{text}"
    );
    assert!(
        text.contains("ptr noalias sret([16 x i8]) align 8"),
        "{text}"
    );
    assert!(text.contains("getelementptr i8, ptr"), "{text}");
    assert!(
        text.contains("call void @llvm.memcpy.p0.p0.i64(ptr"),
        "{text}"
    );
    assert!(text.contains(", align 1"), "{text}");
    assert!(text.contains("nounwind null_pointer_is_valid"), "{text}");
    assert!(!text.contains("byval"), "unexpected byval:\n{text}");
    assert!(!text.contains("ptrtoint"), "unexpected ptrtoint:\n{text}");
    assert!(!text.contains("inttoptr"), "unexpected inttoptr:\n{text}");

    let ll = dir.join("program.ll");
    fs::write(&ll, &text).expect("write LLVM IR");
    let asm = dir.join("program.s");
    assert_ok(
        Command::new("clang")
            .args(["-x", "ir", "-S", "-Wno-override-module"])
            .arg(&ll)
            .arg("-o")
            .arg(&asm),
    );

    let file = dir.join("emitted.ll");
    let to_file = assert_ok(
        Command::new(&stage1)
            .args(["--emit-llvm", "-o"])
            .arg(&file)
            .arg(&source)
            .env("BRIEF_STD", &env_std),
    );
    assert!(to_file.stdout.is_empty(), "stdout should be empty with -o");
    let file_text = fs::read_to_string(&file).expect("read emitted LLVM file");
    assert_eq!(file_text, text, "--emit-llvm -o and stdout differ");

    let exe = dir.join("program");
    assert_ok(
        Command::new("clang")
            .args(["-O2", "-Wno-override-module"])
            .arg(&ll)
            .arg("-o")
            .arg(&exe),
    );
    assert_eq!(
        Command::new(&exe)
            .output()
            .expect("run program")
            .status
            .code(),
        Some(42)
    );
    fs::remove_dir_all(&dir).expect("remove emit-llvm test directory");
}

#[test]
fn conflicting_backend_flags_are_rejected() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_conflict_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create conflict test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("hello.brf");
    fs::write(&source, "fn main(): int { 0 }\n").expect("write conflict source");

    for (left, right) in [
        ("--emit-qbe", "--emit-llvm"),
        ("--release", "--small"),
        ("--emit-qbe", "--release"),
        ("--emit-qbe", "--small"),
    ] {
        let result = Command::new(&stage1)
            .arg(left)
            .arg(right)
            .arg(&source)
            .output()
            .expect("run conflicting flags");
        assert_eq!(result.status.code(), Some(1), "{left} {right}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(stderr.contains(left), "missing {left} in: {stderr}");
        assert!(stderr.contains(right), "missing {right} in: {stderr}");
        assert!(
            stderr.contains("conflicting"),
            "unexpected stderr: {stderr}"
        );
        assert!(result.stdout.is_empty(), "{left} {right} emitted stdout");
    }
    let help = assert_ok(Command::new(&stage1).arg("--help"));
    let usage = String::from_utf8_lossy(&help.stdout);
    assert!(usage.contains("[--small]"), "{usage}");
    assert!(usage.contains("[--emit-llvm]"), "{usage}");
    fs::remove_dir_all(&dir).expect("remove conflict test directory");
}

#[test]
#[cfg(unix)]
fn release_and_small_invoke_clang_once_and_report_failure() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("brief_llvm_clang_once_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create clang-once test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("hello.brf");
    fs::write(&source, "fn main(): int { 42 }\n").expect("write hello source");

    let log = dir.join("clang.log");
    let fake_clang = dir.join("fake-clang");
    fs::write(
        &fake_clang,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 1\n",
            log.display()
        ),
    )
    .expect("write fake clang");
    fs::set_permissions(&fake_clang, fs::Permissions::from_mode(0o755)).expect("chmod fake clang");

    for (mode, opt) in [("--release", "-O2"), ("--small", "-Oz")] {
        let _ = fs::remove_file(&log);
        let output = dir.join(format!("out-{}", &mode[2..]));
        let result = Command::new(&stage1)
            .arg(mode)
            .arg(&source)
            .arg("-o")
            .arg(&output)
            .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
            .env("QBE", "/nonexistent/qbe")
            .env("CLANG", &fake_clang)
            .output()
            .expect("run stage 1 with failing fake clang");
        assert_eq!(
            result.status.code(),
            Some(1),
            "{mode} stderr: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let invocations = fs::read_to_string(&log).expect("read clang log");
        let lines: Vec<&str> = invocations.lines().collect();
        assert_eq!(lines.len(), 1, "{mode} invocations:\n{invocations}");
        assert!(lines[0].contains(opt), "{mode} missing {opt}: {}", lines[0]);
        assert!(
            lines[0].contains("-Wno-override-module"),
            "{mode}: {}",
            lines[0]
        );
        assert!(lines[0].contains(" -s "), "{mode}: {}", lines[0]);
        assert!(
            lines[0].contains("-Wl,--gc-sections,-z,noseparate-code,--build-id=none"),
            "{mode}: {}",
            lines[0]
        );
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("CLANG"),
            "{mode} stderr: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_no_brief_temps(&dir);
        assert!(!output.exists(), "{mode} produced output");
    }
    fs::remove_dir_all(&dir).expect("remove clang-once test directory");
}

#[test]
fn undefined_extern_fails_for_release_and_small() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_undef_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create undefined extern test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("undefined.brf");
    fs::write(
        &source,
        "extern fn missing_link_symbol_42(): int\nfn main(): int { missing_link_symbol_42() }\n",
    )
    .expect("write undefined extern source");

    for mode in ["--release", "--small"] {
        let output = dir.join(format!("out-{}", &mode[2..]));
        let result = Command::new(&stage1)
            .arg(mode)
            .arg(&source)
            .arg("-o")
            .arg(&output)
            .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
            .env("CLANG", "clang")
            .output()
            .expect("run undefined extern build");
        assert_eq!(result.status.code(), Some(1), "{mode}");
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(
            stderr.contains("missing_link_symbol_42"),
            "{mode} stderr: {stderr}"
        );
        assert!(!output.exists(), "{mode} produced output");
        assert_no_brief_temps(&dir);
    }
    fs::remove_dir_all(&dir).expect("remove undefined extern test directory");
}

#[test]
fn records_sret_and_large_mixed_aggregates_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_records_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM records test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    assert_native_parity(
        &dir,
        &stage1,
        "records",
        r#"
type Point[x: int, y: lng]
type Mixed[a: int, f: flt, d: dbl]
type Big[tag: lng, m: Mixed, p: Point]
type Wrap[big: Big, tail: ulng]

fn make_big(tag: lng, m: Mixed, p: Point, tail: ulng): Big {
    Big[tag, m, p]
}

fn mutate_forward(m: Mixed, b: Big): int {
    m.a += 8
    m.f = 2.5
    m.d = 3.5
    b.tag += 96
    b.m.a += 73
    b.m.f = 4.5
    b.m.d = 6.5
    b.p.x += 50
    b.p.y += 2
    observe(m, b)
}

fn observe(m: Mixed, b: Big): int {
    if m.a != 9 || m.f != 2.5 || m.d != 3.5 { ret 1 }
    if b.tag != 99 || b.m.a != 77 || b.m.f != 4.5 || b.m.d != 6.5 { ret 2 }
    if b.p.x != 55 || b.p.y != 8 { ret 3 }
    42
}

fn mutate_refs(ref m: Mixed, ref b: Big): int {
    m.a = 21
    m.f = 6.5
    b.tag = 123
    b.p.y = 66
    check_refs(m, b)
}

fn check_refs(m: Mixed, b: Big): int {
    if m.a != 21 || m.f != 6.5 || m.d != 2.0 { ret 1 }
    if b.tag != 123 || b.m.a != 4 || b.p.x != 5 || b.p.y != 66 { ret 2 }
    42
}

fn nested(w: Wrap): Wrap {
    let c: Wrap = w
    if c.big.p.x != 5 || c.big.m.f != 4.0 || c.tail != 7 { ret Wrap[Big[0, Mixed[0, 0.0, 0.0], Point[0, 0]], 0] }
    Wrap[c.big, c.tail + 1]
}

fn main(): int {
    let m: Mixed = Mixed[1, 1.0, 2.0]
    let b: Big = Big[3, Mixed[4, 4.0, 5.0], Point[5, 6]]
    let w: Wrap = Wrap[b, 7]
    if mutate_forward(m, b) != 42 { ret 1 }
    if m.a != 1 || m.f != 1.0 || m.d != 2.0 { ret 2 }
    if b.tag != 3 || b.m.a != 4 || b.p.x != 5 || b.p.y != 6 { ret 3 }
    if mutate_refs(m, b) != 42 { ret 4 }
    if m.a != 21 || m.f != 6.5 || b.tag != 123 || b.p.y != 66 { ret 5 }
    let c: Wrap = nested(w)
    if c.tail != 8 || c.big.tag != 3 || c.big.p.y != 6 { ret 6 }
    let big: Big = make_big(99, m, b.p, 11)
    if big.tag != 99 || big.m.a != 21 || big.p.x != 5 { ret 7 }
    42
}
"#,
        &[],
        Some(42),
    );
    fs::remove_dir_all(&dir).expect("remove LLVM records test directory");
}

#[test]
fn aliasing_and_copy_elision_edge_cases_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_alias_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM aliasing test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    assert_native_parity(
        &dir,
        &stage1,
        "aliasing",
        r#"
type Point[x: int, y: int]
type Inner[a: int, b: int]
type Wrap[inner: Inner, tail: int]

fn mutate_ref(ref p: Point): int {
    p.x = 99
    p.y = 100
    p.x + p.y
}

fn snapshot_arg(a: Point, b: int): int {
    if a.x == 7 && a.y == 8 && b == 199 { ret 0 }
    1
}

fn take_ref(a: Point, ref b: Point): int {
    b.x = 55
    if a.x != 7 || a.y != 8 { ret 2 }
    0
}

fn bump_return(ref p: Point): Point {
    p.x += 1
    p
}

fn mutate_copy(p: Point): int {
    p.x = 123
    p.y = 456
    p.x + p.y
}

fn nested_snapshot(w: Wrap, v: Inner): int {
    if w.inner.a == 10 && w.inner.b == 20 && v.a == 50 && v.b == 20 { ret 0 }
    3
}

fn mutate_wrap(ref w: Wrap): int {
    w.inner.a = 70
    w.inner.b = 80
    0
}

fn nested_after(w: Wrap, b: Wrap): int {
    if w.inner.a == 10 && b.inner.a == 70 { ret 0 }
    4
}

fn main(): int {
    let p: Point = Point[7, 8]
    if snapshot_arg(p, mutate_ref(p)) != 0 { ret 1 }
    if p.x != 99 || p.y != 100 { ret 1 }

    let q: Point = Point[7, 8]
    if take_ref(q, q) != 0 { ret 2 }
    if q.x != 55 || q.y != 8 { ret 2 }

    let r: Point = Point[10, 20]
    r = bump_return(r)
    if r.x != 11 || r.y != 20 { ret 3 }

    let s: Point = Point[7, 8]
    if mutate_copy(s) != 579 { ret 4 }
    if s.x != 7 || s.y != 8 { ret 4 }

    let w: Wrap = Wrap[Inner[10, 20], 5]
    if nested_snapshot(w, {
        w.inner.a = 50
        w.inner
    }) != 0 { ret 5 }
    if w.inner.a != 50 || w.inner.b != 20 { ret 5 }

    let u: Wrap = Wrap[Inner[10, 20], 5]
    let v: Wrap = Wrap[Inner[1, 2], 6]
    if nested_after(u, {
        mutate_wrap(v)
        v
    }) != 0 { ret 6 }
    if v.inner.a != 70 || v.inner.b != 80 { ret 6 }

    let z: Wrap = Wrap[Inner[3, 4], 7]
    z.inner = z.inner
    z = Wrap[z.inner, z.tail]
    if z.inner.a != 3 || z.inner.b != 4 || z.tail != 7 { ret 7 }
    42
}
"#,
        &[],
        Some(42),
    );
    fs::remove_dir_all(&dir).expect("remove LLVM aliasing test directory");
}

#[test]
fn pointers_casts_and_stack_allocations_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_ptr_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM pointer test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    assert_native_parity(
        &dir,
        &stage1,
        "pointers",
        r#"
type Point[x: int, y: int]
type Triple[a: int, b: int, c: int]

fn count_calls(ref calls: int, n: ulng): ulng {
    calls += 1
    n
}

fn main(): int {
    let x: int = 10
    let y: int = 20
    ref r: int = x
    ref q: int = y
    r = 13
    if r.adr == q.adr || r.adr == null { ret 1 }
    ref casted: int = @cast(int, @cast(byt, r.adr))
    if casted != 13 { ret 2 }
    r.adr = if r == 13 { y.adr } else { null }
    if r.adr != y.adr || r != 20 { ret 3 }

    let p: Point = Point[4, 5]
    let t: Triple = Triple[6, 7, 8]
    if p.x + p.y + t.c != 17 { ret 4 }
    if @cast(byt, p.adr) == @cast(byt, t.adr) { ret 5 }

    ref buf: int = @stack(int, 3)
    ref middle: int = buf.adr + 1
    ref last: int = middle.adr + 1
    if buf.adr >= middle.adr || middle.adr >= last.adr { ret 6 }
    buf = 10
    middle = 12
    last = 20
    if buf.adr + 2 != last.adr || last.adr - 1 != middle.adr { ret 7 }

    let calls: int = 0
    ref bytes_buf: byt = @stack(byt, count_calls(calls, 5))
    if calls != 1 || bytes_buf.adr == null { ret 8 }
    ref end: byt = bytes_buf.adr + 5
    let total: int = 0
    ref cursor: byt = bytes_buf
    for cursor.adr < end.adr {
        cursor = 3
        total += 3
        cursor.adr += 1
    }
    if total != 15 || cursor.adr != end.adr { ret 9 }
    ref empty: int = @stack(int, 0)
    if empty.adr != null { ret 10 }
    ref null_ref: int = null
    if null_ref.adr != null || @cast(byt, null) != null { ret 11 }
    42
}
"#,
        &[],
        Some(42),
    );
    fs::remove_dir_all(&dir).expect("remove LLVM pointer test directory");
}

#[test]
fn float_double_arithmetic_nan_and_conversions_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_float_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM float test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    assert_native_parity(
        &dir,
        &stage1,
        "floats",
        r#"
fn main(): int {
    let a: flt = 1.5
    let b: flt = -2.25
    let c: dbl = 1.0e308
    let d: dbl = -0.0
    let e: dbl = 5.0e-324
    let f: dbl = 0.1
    if a + b != -0.75 || a * b != -3.375 || a / b != -0.6666667 { ret 1 }
    if c <= 0.0 || d != 0.0 || e <= 0.0 || f <= 0.0 { ret 2 }
    if !(a < 2.0) || !(a > b) || !(a <= 1.5) || !(a >= 1.5) { ret 3 }
    let neg_inf: dbl = 1.0 / d
    if neg_inf >= 0.0 { ret 4 }
    let nan: dbl = 0.0 / 0.0
    if nan == nan || !(nan != nan) { ret 5 }
    if nan < 1.0 || nan > 1.0 || nan <= 1.0 || nan >= 1.0 { ret 6 }
    let fnan: flt = 0.0 / 0.0
    if fnan == fnan || !(fnan != fnan) || fnan < 0.0 || fnan <= 0.0 { ret 7 }
    let i: int = -42
    let l: lng = -9000000000
    let u: ulng = 9000000000
    let by: byt = 200
    let sh: sht = -2
    if @convert(flt, i) != -42.0 || @convert(dbl, l) != -9000000000.0 { ret 8 }
    if @convert(dbl, u) != 9000000000.0 || @convert(flt, by) != 200.0 { ret 9 }
    if @convert(flt, sh) != -2.0 { ret 10 }
    if @convert(int, -42.9) != -42 || @convert(lng, 9.0e9) != 9000000000 { ret 11 }
    if @convert(uint, 4000000000.0) != @convert(uint, 4000000000) { ret 12 }
    if @convert(ulng, 9.0e9) != 9000000000 { ret 13 }
    if @convert(sht, -32768.0) != -32768 || @convert(usht, 65535.0) != 65535 { ret 14 }
    if @convert(byt, 255.0) != 255 { ret 15 }
    if @convert(chr, @convert(uint, 65)) != 'A' { ret 16 }
    if @convert(uint, @convert(chr, @convert(uint, 128512))) != 128512 { ret 17 }
    42
}
"#,
        &[],
        Some(42),
    );
    fs::remove_dir_all(&dir).expect("remove LLVM float test directory");
}

#[test]
fn subword_extern_calls_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_subword_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM subword test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("subword.brf");
    fs::write(
        &source,
        r#"
extern fn sub_u8(a: uint, b: byt): byt
extern fn sub_i16(a: int, b: sht): sht
extern fn sub_u16(a: uint, b: usht): usht
extern fn sub_bool(a: int, b: int): bln

fn main(): int {
    let b: byt = 250
    if sub_u8(305419776, 5) != 5 || sub_u8(300, 255) != 43 { ret 1 }
    if sub_u8(5, b) != 255 { ret 2 }
    let s: sht = -5
    if sub_i16(305397760, -5) != -5 || sub_i16(0, s) != -5 { ret 3 }
    let h: usht = 50000
    if sub_u16(305397760, 50000) != 50000 || sub_u16(0, h) != 50000 { ret 4 }
    if sub_bool(10, 2) != true || sub_bool(2, 10) != false { ret 5 }
    if sub_bool(3, 3) { ret 6 }
    42
}
"#,
    )
    .expect("write subword extern source");
    let c_source = dir.join("helper.c");
    let object = dir.join("helper.o");
    fs::write(
        &c_source,
        r#"
#include <stdbool.h>
#include <stdint.h>
uint8_t sub_u8(uint32_t a, uint8_t b) { return (uint8_t)(a + b); }
int16_t sub_i16(int32_t a, int16_t b) { return (int16_t)(a + b); }
uint16_t sub_u16(uint32_t a, uint16_t b) { return (uint16_t)(a + b); }
bool sub_bool(int32_t a, int32_t b) { return a > b; }
"#,
    )
    .expect("write subword C helper");
    assert_ok(
        Command::new("cc")
            .args(["-O2", "-std=c99", "-c"])
            .arg(&c_source)
            .arg("-o")
            .arg(&object),
    );

    let qbe_il = assert_ok(
        Command::new(&stage1)
            .arg("--emit-qbe")
            .arg(&source)
            .env("BRIEF_STD", Path::new(REPO_ROOT).join("std")),
    );
    let qbe_il_path = dir.join("subword.ssa");
    let asm = dir.join("subword.s");
    let exe_qbe = dir.join("subword-qbe");
    fs::write(&qbe_il_path, qbe_il.stdout).expect("write QBE IL");
    assert_ok(
        Command::new(VENDORED_QBE)
            .arg("-o")
            .arg(&asm)
            .arg(&qbe_il_path),
    );
    assert_ok(
        Command::new("cc")
            .arg(&asm)
            .arg(&object)
            .arg("-o")
            .arg(&exe_qbe),
    );
    assert_eq!(
        Command::new(&exe_qbe)
            .output()
            .expect("run QBE subword")
            .status
            .code(),
        Some(42)
    );

    let llvm_il = assert_ok(
        Command::new(&stage1)
            .arg("--emit-llvm")
            .arg(&source)
            .env("BRIEF_STD", Path::new(REPO_ROOT).join("std")),
    );
    let llvm_text = String::from_utf8(llvm_il.stdout).expect("UTF-8 LLVM IR");
    assert!(
        llvm_text.contains("declare zeroext i8 @sub_u8(i32, i8 zeroext)"),
        "{llvm_text}"
    );
    assert!(
        llvm_text.contains("declare signext i16 @sub_i16(i32, i16 signext)"),
        "{llvm_text}"
    );
    assert!(
        llvm_text.contains("declare zeroext i16 @sub_u16(i32, i16 zeroext)"),
        "{llvm_text}"
    );
    assert!(
        llvm_text.contains("declare zeroext i8 @sub_bool(i32, i32)"),
        "{llvm_text}"
    );
    let llvm_path = dir.join("subword.ll");
    fs::write(&llvm_path, llvm_text).expect("write subword LLVM IR");
    for (label, opt) in [("release", "-O2"), ("small", "-Oz")] {
        let exe = dir.join(format!("subword-{label}"));
        assert_ok(
            Command::new("clang")
                .args([opt, "-Wno-override-module"])
                .arg(&llvm_path)
                .arg(&object)
                .arg("-o")
                .arg(&exe),
        );
        assert_eq!(
            Command::new(&exe)
                .output()
                .expect("run LLVM subword")
                .status
                .code(),
            Some(42),
            "{label}"
        );
    }
    fs::remove_dir_all(&dir).expect("remove LLVM subword test directory");
}

#[test]
fn main_args_and_extern_declaration_dedup_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_args_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM args test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("args.brf");
    fs::write(
        &source,
        r#"
use std.Arr
use std.Str
use std.memory
extern fn malloc(size: ulng): ref byt
extern fn free(ref ptr: byt)

fn main(args: Arr(Str)): int {
    if args.len() != 4 { ret 1 }
    if args.(1) != "alpha beta" { ret 2 }
    if args.(2) != "\u{1F680}" { ret 3 }
    if args.(3) != "" { ret 4 }
    ref p: byt = malloc(1)
    if p.adr == null { ret 5 }
    p = 7
    let value: byt = p
    free(p)
    if value != 7 { ret 6 }
    42
}
"#,
    )
    .expect("write main-args source");

    let emitted = assert_ok(
        Command::new(&stage1)
            .arg("--emit-llvm")
            .arg(&source)
            .env("BRIEF_STD", Path::new(REPO_ROOT).join("std")),
    );
    let text = String::from_utf8(emitted.stdout).expect("UTF-8 LLVM IR");
    assert_eq!(
        text.matches("declare ptr @malloc(i64)").count(),
        1,
        "duplicate malloc declaration:\n{text}"
    );
    assert_eq!(
        text.matches("declare i64 @strlen(ptr)").count(),
        1,
        "duplicate strlen declaration:\n{text}"
    );
    assert_eq!(
        text.matches("declare void @free(ptr)").count(),
        1,
        "duplicate free declaration:\n{text}"
    );
    assert!(
        text.contains("define i32 @main(i32 %argc, ptr %argv)"),
        "{text}"
    );
    assert!(text.contains("define internal i32 @__brief_f"), "{text}");

    let outputs = assert_native_parity(
        &dir,
        &stage1,
        "args",
        &fs::read_to_string(&source).expect("read args source"),
        &["alpha beta", "\u{1F680}", ""],
        Some(42),
    );
    drop(outputs);

    // Invalid UTF-8 in argv traps in Str.from for every backend.
    #[cfg(unix)]
    {
        use std::ffi::OsString;
        use std::os::unix::ffi::OsStringExt;

        let bad = OsString::from_vec(vec![0xFF]);
        for mode in ["qbe", "release", "small"] {
            let exe = dir.join(format!("args-{mode}"));
            let output = Command::new(&exe)
                .arg(&bad)
                .output()
                .expect("run invalid UTF-8 argument");
            assert!(!output.status.success(), "{mode} accepted invalid UTF-8");
            assert!(
                output.status.code().is_none(),
                "{mode} exited instead of trapping: {:?}",
                output.status.code()
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove LLVM args test directory");
}

#[test]
fn std_vec_map_str_and_bootstrap_example_match_qbe() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_std_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM std test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    assert_native_parity(
        &dir,
        &stage1,
        "std_collections",
        r#"
use std.Arr
use std.IO
use std.Map
use std.Set
use std.Str
use std.Vec
use std.memory

fn main(): int {
    let v: Vec(int) = Vec(int).new()
    v.add(1)
    v.add(2)
    v.add(3)
    if v.len() != 3 || v.(1) != 2 { ret 1 }
    v.(1) = 20
    v.free()

    let m: Map(Str, int) = Map(Str, int).new()
    m.add("one", 1)
    m.add("two", 2)
    m.("one") += 4
    if m.len() != 2 || m.("one") != 5 || m.("two") != 2 { ret 2 }
    m.remove("two")
    if m.len() != 1 || m.has("two") { ret 3 }
    m.free()

    let seen: Set(Str) = ["a", "b", "a"]
    if seen.len() != 2 || !seen.has("b") { ret 4 }
    let s: Str = "héllo"
    if s.len() != 6 || s.(1) != 'é' || !s.starts_with("h") { ret 5 }
    let values: Arr(int) = [10, 20, 30]
    if values.(1) != 20 || values.len() != 3 { ret 6 }
    seen.free()
    IO.println("ok")
    42
}
"#,
        &[],
        Some(42),
    );

    let bootstrap = Path::new(REPO_ROOT).join("examples/bootstrap.brf");
    for mode in ["qbe", "release", "small"] {
        let exe = dir.join(format!("bootstrap-{mode}"));
        let build = build_mode(&stage1, &bootstrap, &exe, mode);
        assert!(
            build.status.success(),
            "bootstrap {mode} build failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        assert_eq!(
            Command::new(&exe)
                .output()
                .expect("run bootstrap")
                .status
                .code(),
            Some(42),
            "bootstrap {mode}"
        );
    }
    fs::remove_dir_all(&dir).expect("remove LLVM std test directory");
}

#[test]
fn small_build_produces_smaller_text_than_release() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_small_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create small-build test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = Path::new(REPO_ROOT).join("examples/tic_tac_toe.brf");
    let release = dir.join("ttt-release");
    let small = dir.join("ttt-small");
    for (mode, output) in [("release", &release), ("small", &small)] {
        let build = build_mode(&stage1, &source, output, mode);
        assert!(
            build.status.success(),
            "{mode} build failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
    }
    let release_text = text_size(&release);
    let small_text = text_size(&small);
    assert!(
        small_text * 10 < release_text * 9,
        "small .text ({small_text}) should be significantly smaller than release ({release_text})"
    );
    let release_size = fs::metadata(&release).expect("release metadata").len();
    let small_size = fs::metadata(&small).expect("small metadata").len();
    assert!(
        small_size <= release_size,
        "small binary ({small_size}) should not exceed release ({release_size})"
    );
    fs::remove_dir_all(&dir).expect("remove small-build test directory");
}

fn compile_compiler(compiler: &Path, output: &Path, mode: &str) -> Output {
    let mut command = Command::new(compiler);
    if mode == "release" {
        command.arg("--release");
    } else if mode == "small" {
        command.arg("--small");
    }
    for source in compiler_sources(Path::new(REPO_ROOT)) {
        command.arg(source);
    }
    command
        .arg("-o")
        .arg(output)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .env("CLANG", "clang")
        .output()
        .expect("compile compiler")
}

fn emit_compiler(compiler: &Path, backend: &str) -> Vec<u8> {
    let mut command = Command::new(compiler);
    if backend == "llvm" {
        command.arg("--emit-llvm");
    } else {
        command.arg("--emit-qbe");
    }
    for source in compiler_sources(Path::new(REPO_ROOT)) {
        command.arg(source);
    }
    let output = command
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .output()
        .expect("emit compiler IL");
    assert!(
        output.status.success(),
        "emit {backend} failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn stage_two_self_hosting_llvm_fixpoint_is_byte_identical() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_fixpoint_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create fixpoint test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);

    let mut stage2_qbe = Vec::new();
    let mut stage2_llvm = Vec::new();
    let mut release_size = 0u64;
    let mut small_size = 0u64;
    let mut release_text = 0u64;
    let mut small_text = 0u64;
    for mode in ["release", "small"] {
        let stage2 = dir.join(format!("brief-stage2-{mode}"));
        let build2 = compile_compiler(&stage1, &stage2, mode);
        assert!(
            build2.status.success(),
            "stage 2 {mode} build failed:\n{}",
            String::from_utf8_lossy(&build2.stderr)
        );
        assert_no_brief_temps(&dir);
        let size = fs::metadata(&stage2).expect("stage 2 metadata").len();
        let text = text_size(&stage2);
        if mode == "release" {
            release_size = size;
            release_text = text;
        } else {
            small_size = size;
            small_text = text;
        }
        let stage3 = dir.join(format!("brief-stage3-{mode}"));
        let build3 = compile_compiler(&stage2, &stage3, mode);
        assert!(
            build3.status.success(),
            "stage 3 {mode} build failed:\n{}",
            String::from_utf8_lossy(&build3.stderr)
        );
        assert_no_brief_temps(&dir);
        for (backend, ext) in [("qbe", "ssa"), ("llvm", "ll")] {
            let a = emit_compiler(&stage2, backend);
            let b = emit_compiler(&stage3, backend);
            assert_eq!(
                a.len(),
                b.len(),
                "stage2/stage3 {mode} {backend} {ext} length differs"
            );
            assert!(a == b, "stage2/stage3 {mode} {backend} {ext} differs");
            if backend == "qbe" {
                stage2_qbe.push((mode, a));
            } else {
                stage2_llvm.push((mode, a));
            }
        }
    }
    assert_eq!(
        stage2_qbe[0].1, stage2_qbe[1].1,
        "release and small stage 2 QBE IL differ"
    );
    assert_eq!(
        stage2_llvm[0].1, stage2_llvm[1].1,
        "release and small stage 2 LLVM IR differ"
    );
    assert!(
        small_text * 10 < release_text * 9,
        "small stage 2 .text ({small_text}) should be significantly smaller than release ({release_text})"
    );
    assert!(
        small_size <= release_size,
        "small stage 2 binary ({small_size}) should not exceed release ({release_size})"
    );
    fs::remove_dir_all(&dir).expect("remove fixpoint test directory");
}

#[test]
fn emit_llvm_small_and_release_attributes_match_cli_documentation() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_attrs_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create LLVM attribute test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("attrs.brf");
    fs::write(
        &source,
        "fn add(a: int, b: int): int { a + b }\nfn main(): int { add(20, 22) }\n",
    )
    .expect("write attributes source");

    for (flags, expect_small) in [
        (&["--emit-llvm"][..], false),
        (&["--emit-llvm", "--release"][..], false),
        (&["--emit-llvm", "--small"][..], true),
    ] {
        let mut command = Command::new(&stage1);
        command.args(flags).arg(&source);
        let emitted = assert_ok(&mut command);
        assert!(
            emitted.stderr.is_empty(),
            "{flags:?} stderr: {}",
            String::from_utf8_lossy(&emitted.stderr)
        );
        let text = String::from_utf8(emitted.stdout).expect("UTF-8 LLVM IR");
        let mut defines = 0;
        for line in text.lines() {
            if !line.starts_with("define ") {
                continue;
            }
            defines += 1;
            assert!(
                line.contains("nounwind null_pointer_is_valid"),
                "{flags:?} define missing attributes: {line}"
            );
            assert_eq!(
                line.contains("minsize optsize"),
                expect_small,
                "{flags:?} define size attributes mismatch: {line}"
            );
        }
        assert!(defines >= 2, "{flags:?} missing defines:\n{text}");
    }
    fs::remove_dir_all(&dir).expect("remove LLVM attribute test directory");
}

#[test]
fn builds_preserve_adjacent_outputs_and_clean_temp_files() {
    let dir = std::env::temp_dir().join(format!("brief_llvm_temp_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create temp preservation test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("prog.brf");
    fs::write(&source, "fn main(): int { 42 }\n").expect("write temp preservation source");
    let output = dir.join("prog");
    let adjacent = [
        (dir.join("prog.ll"), "user ll\n"),
        (dir.join("prog.ssa"), "user ssa\n"),
        (dir.join("prog.s"), "user s\n"),
    ];
    for (path, contents) in &adjacent {
        fs::write(path, contents).expect("write adjacent user file");
    }
    for mode in ["qbe", "release", "small"] {
        let build = build_mode(&stage1, &source, &output, mode);
        assert!(
            build.status.success(),
            "{mode} build failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        for (path, contents) in &adjacent {
            assert_eq!(
                fs::read_to_string(path).expect("read adjacent file"),
                *contents,
                "{mode} overwrote {}",
                path.display()
            );
        }
        assert_no_brief_temps(&dir);
        assert_eq!(
            Command::new(&output)
                .output()
                .expect("run preserved-output program")
                .status
                .code(),
            Some(42),
            "{mode}"
        );
    }
    let long_output = dir.join("p".repeat(245));
    let long_build = build_mode(&stage1, &source, &long_output, "release");
    assert!(
        long_build.status.success(),
        "long output build failed:\n{}",
        String::from_utf8_lossy(&long_build.stderr)
    );
    assert_no_brief_temps(&dir);
    assert_eq!(
        Command::new(&long_output)
            .output()
            .expect("run long-output program")
            .status
            .code(),
        Some(42)
    );
    fs::remove_dir_all(&dir).expect("remove temp preservation test directory");
}

#[test]
#[cfg(unix)]
fn null_dereference_traps_like_qbe() {
    use std::os::unix::process::ExitStatusExt;

    let dir = std::env::temp_dir().join(format!("brief_llvm_null_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create null dereference test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    for (name, body) in [
        ("null_store", "ref p: int = null\np = 1\n0"),
        ("null_load", "ref p: int = null\nlet x: int = p\nx"),
    ] {
        let source = dir.join(format!("{name}.brf"));
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write null dereference source");
        let mut signals = Vec::new();
        for mode in ["qbe", "release", "small"] {
            let exe = dir.join(format!("{name}-{mode}"));
            let build = build_mode(&stage1, &source, &exe, mode);
            assert!(
                build.status.success(),
                "{name} {mode} build failed:\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let output = Command::new(&exe)
                .output()
                .expect("run null dereference program");
            assert!(!output.status.success(), "{name} {mode} succeeded");
            assert!(
                output.status.code().is_none(),
                "{name} {mode} exited instead of crashing: {:?}",
                output.status.code()
            );
            signals.push(
                output
                    .status
                    .signal()
                    .unwrap_or_else(|| panic!("{name} {mode} terminated without a signal")),
            );
        }
        assert_eq!(signals[1], signals[0], "{name} release signal");
        assert_eq!(signals[2], signals[0], "{name} small signal");
    }
    fs::remove_dir_all(&dir).expect("remove null dereference test directory");
}

#[test]
#[cfg(unix)]
fn trap_parity_for_release_and_small() {
    use std::os::unix::process::ExitStatusExt;

    let dir = std::env::temp_dir().join(format!("brief_llvm_traps_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create trap parity test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let cases = [
        ("shift_width", "let n: int = 32\nlet x: int = 1 << n\nx"),
        ("shift_negative", "let n: int = -1\nlet x: int = 1 << n\nx"),
        ("div_zero", "let z: int = 0\n10 / z"),
        ("rem_zero", "let z: int = 0\n10 % z"),
        ("min_div_neg_one", "-2147483648 / -1"),
        ("float_range", "let d: dbl = 1.0e20\n@convert(int, d)"),
        ("float_nan", "let z: dbl = 0.0\n@convert(int, z / z)"),
    ];
    for (name, body) in cases {
        let source = dir.join(format!("{name}.brf"));
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write trap parity source");
        let mut signals = Vec::new();
        for mode in ["qbe", "release", "small"] {
            let exe = dir.join(format!("{name}-{mode}"));
            let build = build_mode(&stage1, &source, &exe, mode);
            assert!(
                build.status.success(),
                "{name} {mode} build failed:\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let output = Command::new(&exe)
                .output()
                .expect("run trap parity program");
            assert!(!output.status.success(), "{name} {mode} succeeded");
            assert!(
                output.status.code().is_none(),
                "{name} {mode} exited instead of trapping: {:?}",
                output.status.code()
            );
            signals.push(
                output
                    .status
                    .signal()
                    .unwrap_or_else(|| panic!("{name} {mode} terminated without a signal")),
            );
        }
        assert_eq!(signals[1], signals[0], "{name} release trap signal");
        assert_eq!(signals[2], signals[0], "{name} small trap signal");
    }
    fs::remove_dir_all(&dir).expect("remove trap parity test directory");
}

#[test]
#[cfg(target_os = "linux")]
fn emit_llvm_reports_write_failures() {
    use std::fs::OpenOptions;

    let dir = std::env::temp_dir().join(format!("brief_llvm_write_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create write failure test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("write.brf");
    fs::write(&source, "fn main(): int { 42 }\n").expect("write source");
    if let Ok(full) = OpenOptions::new().write(true).open("/dev/full") {
        let result = Command::new(&stage1)
            .arg("--emit-llvm")
            .arg(&source)
            .stdout(full)
            .output()
            .expect("run stage 1 with full output");
        assert_eq!(result.status.code(), Some(1));
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("could not write LLVM output"),
            "unexpected stderr: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    fs::remove_dir_all(&dir).expect("remove write failure test directory");
}
