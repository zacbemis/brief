use std::fs;
use std::path::Path;
use std::process::Command;

use crate::harness::{REPO_ROOT, VENDORED_QBE};

use super::{assert_ok, build_eval_wrapper, build_stage1, run_both};

fn run_stage1_emit(stage1: &Path, source: &Path) -> String {
    let output = Command::new(stage1)
        .arg("--emit-qbe")
        .arg(source)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .output()
        .expect("run stage 1 --emit-qbe");
    assert!(
        output.status.success(),
        "stage 1 emit failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 QBE IL")
}

#[test]
fn stage_one_prunes_unreachable_functions_and_keeps_main_args_helpers() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_dce_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create DCE test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("dce.brf");
    fs::write(
        &source,
        r#"
use std.Arr
use std.Str

fn unused(): int {
    let s: Str = "dead-string"
    @convert(int, s.len())
}

fn also_unused(): int { unused() + 1 }

fn main(args: Arr(Str)): int {
    if args.len() != 1 { ret 1 }
    let s: Str = "live-string"
    if s.len() == 11 { 0 } else { 1 }
}
"#,
    )
    .expect("write DCE source");
    let qbe = run_stage1_emit(&stage1, &source);
    assert!(!qbe.contains("dead-string"), "qbe:\n{qbe}");
    assert!(!qbe.contains("$__brief_str_0"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("data $__brief_str_1 = align 1 { b \"live-string\", b 0 }"),
        "qbe:\n{qbe}"
    );
    assert!(!qbe.contains("$__brief_str_9"), "qbe:\n{qbe}");

    let wrapper = qbe
        .split("export function w $main(w %argc, l %argv)")
        .nth(1)
        .unwrap_or_else(|| panic!("missing main args wrapper:\n{qbe}"));
    let mut helper_calls = 0;
    for line in wrapper.lines() {
        let Some(pos) = line.find("call $") else {
            continue;
        };
        let rest = &line[pos + "call $".len()..];
        let end = rest.find('(').unwrap_or(rest.len());
        let symbol = &rest[..end];
        if !symbol.starts_with("__brief_f") {
            continue;
        }
        helper_calls += 1;
        let needle = format!("${symbol}(");
        assert!(
            qbe.matches(&needle).count() >= 2,
            "wrapper callee `{symbol}` was pruned:\n{qbe}"
        );
    }
    assert!(
        helper_calls >= 3,
        "expected wrapper calls to Str.from, Arr.from, and main:\n{wrapper}"
    );
    fs::remove_dir_all(&dir).expect("remove DCE test directory");
}

#[test]
fn stage_one_elides_redundant_struct_and_parameter_copies() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_copies_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create copy test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("copies.brf");
    fs::write(
        &source,
        r#"
use std.Arr
use std.memory
use std.Vec

type Point[x: int, y: int]

fn sum(self: Point): int {
    self.x + self.y
}

fn mutate(self: Point): int {
    self.x = 99
    self.x + self.y
}

fn main(): int {
    let v: Vec(int) = Vec(int).new()
    v.add(1)
    let n: ulng = v.len()
    let x: int = v.(0)
    let p: Point = Point[10, 20]
    let s: int = sum(p) + mutate(p)
    @convert(int, n) + x + s
}
"#,
    )
    .expect("write copy source");
    let qbe = run_stage1_emit(&stage1, &source);
    let mut in_main = false;
    let mut saw_main = false;
    let mut main_blits = 0;
    for line in qbe.lines() {
        if line.starts_with("export function ") {
            in_main = line.contains("$main(");
            saw_main |= in_main;
        } else if line.starts_with("function ") {
            in_main = false;
        }
        if line.contains("blit ") {
            assert!(in_main, "unexpected blit outside main:\n{qbe}");
            main_blits += 1;
        }
    }
    assert!(saw_main, "missing main:\n{qbe}");
    // Only `let v = Vec.new()` and `let p = Point[...]` initialize locals;
    // call arguments, receivers, and indexing pass the source address directly.
    assert_eq!(main_blits, 2, "main blit count:\n{qbe}");
    fs::remove_dir_all(&dir).expect("remove copy test directory");
}

const TRICKY_ALIASING_SOURCE: &str = r#"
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
"#;

#[test]
fn aggregate_copy_elision_preserves_evaluation_order_and_aliasing() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_alias_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create aliasing test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("aliasing.brf");
    fs::write(&source, TRICKY_ALIASING_SOURCE).expect("write aliasing source");
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(
            output.status.success(),
            "aliasing program failed: {}",
            output.status
        );
        assert_eq!(output.stdout, b"42\n");
    }
    fs::remove_dir_all(&dir).expect("remove aliasing test directory");
}

#[test]
fn stage_one_release_builds_smaller_working_binaries() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_release_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create release test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("hello.brf");
    fs::write(&source, "fn main(): int { 42 }\n").expect("write release source");
    let dev = dir.join("dev");
    let release = dir.join("release");

    let build = |output: &Path, release_flag: bool| {
        let mut command = Command::new(&stage1);
        if release_flag {
            command.arg("--release");
        }
        command
            .arg(&source)
            .arg("-o")
            .arg(output)
            .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
            .env("QBE", VENDORED_QBE)
            .output()
            .expect("run stage 1 build")
    };
    let dev_build = build(&dev, false);
    assert!(
        dev_build.status.success(),
        "stage 1 dev build failed:\n{}",
        String::from_utf8_lossy(&dev_build.stderr)
    );
    let release_build = build(&release, true);
    assert!(
        release_build.status.success(),
        "stage 1 release build failed:\n{}",
        String::from_utf8_lossy(&release_build.stderr)
    );
    assert_eq!(Command::new(&dev).output().unwrap().status.code(), Some(42));
    assert_eq!(
        Command::new(&release).output().unwrap().status.code(),
        Some(42)
    );
    if cfg!(target_os = "linux") {
        let dev_size = fs::metadata(&dev).unwrap().len();
        let release_size = fs::metadata(&release).unwrap().len();
        assert!(
            release_size < dev_size,
            "release ({release_size}) should be smaller than dev ({dev_size})"
        );
    }

    let help = assert_ok(Command::new(&stage1).arg("--help"));
    assert!(
        String::from_utf8_lossy(&help.stdout).contains("[--release]"),
        "usage should advertise --release"
    );
    fs::remove_dir_all(&dir).expect("remove release test directory");
}

#[test]
#[cfg(unix)]
fn stage_one_release_invokes_cc_once_and_reports_failure() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join(format!("brief_bootstrap_cc_once_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create CC test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("hello.brf");
    fs::write(&source, "fn main(): int { 42 }\n").expect("write CC test source");

    let log = dir.join("cc.log");
    let fake_cc = dir.join("fake-cc");
    fs::write(
        &fake_cc,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 1\n",
            log.display()
        ),
    )
    .expect("write fake CC");
    fs::set_permissions(&fake_cc, fs::Permissions::from_mode(0o755)).expect("chmod fake CC");

    let output = dir.join("out");
    let result = Command::new(&stage1)
        .arg("--release")
        .arg(&source)
        .arg("-o")
        .arg(&output)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .env("CC", &fake_cc)
        .output()
        .expect("run stage 1 with failing CC");
    assert_eq!(
        result.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let invocations = fs::read_to_string(&log).expect("read CC log");
    let lines: Vec<&str> = invocations.lines().collect();
    assert_eq!(lines.len(), 1, "CC invocations:\n{invocations}");
    assert!(
        lines[0].contains("-Wl,--gc-sections,-z,noseparate-code,--build-id=none"),
        "missing release linker flags in: {}",
        lines[0]
    );
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("failed to run the C compiler"),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    fs::remove_dir_all(&dir).expect("remove CC test directory");
}

#[test]
fn release_undefined_extern_fails_in_both_stages() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_undef_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create undefined symbol test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let source = dir.join("undefined.brf");
    fs::write(
        &source,
        r#"
extern fn missing_link_symbol_42(): int

fn main(): int {
    missing_link_symbol_42()
}
"#,
    )
    .expect("write undefined symbol source");

    let stage0_out = dir.join("stage0-out");
    let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg("--release")
        .arg(&source)
        .arg("-o")
        .arg(&stage0_out)
        .output()
        .expect("run stage 0 undefined symbol link");
    let stage1_out = dir.join("stage1-out");
    let stage1_result = Command::new(&stage1)
        .arg("--release")
        .arg(&source)
        .arg("-o")
        .arg(&stage1_out)
        .env("BRIEF_STD", Path::new(REPO_ROOT).join("std"))
        .env("QBE", VENDORED_QBE)
        .output()
        .expect("run stage 1 undefined symbol link");

    assert_eq!(
        stage0.status.code(),
        Some(1),
        "stage 0 stderr:\n{}",
        String::from_utf8_lossy(&stage0.stderr)
    );
    assert_eq!(
        stage1_result.status.code(),
        stage0.status.code(),
        "stage 1 stderr:\n{}",
        String::from_utf8_lossy(&stage1_result.stderr)
    );
    assert!(
        String::from_utf8_lossy(&stage0.stderr).contains("missing_link_symbol_42"),
        "stage 0 stderr:\n{}",
        String::from_utf8_lossy(&stage0.stderr)
    );
    assert!(
        String::from_utf8_lossy(&stage1_result.stderr).contains("missing_link_symbol_42"),
        "stage 1 stderr:\n{}",
        String::from_utf8_lossy(&stage1_result.stderr)
    );
    fs::remove_dir_all(&dir).expect("remove undefined symbol test directory");
}

#[test]
fn aggregate_stack_parameters_are_mutable_and_by_value() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_stack_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create stack parameter test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("stack_params.brf");
    fs::write(
        &source,
        r#"
type Point[x: int, y: int]

fn bump_ref(ref p: Point): int {
    p.x = p.x + 100
    p.y = p.y + 10
    p.x + p.y
}

fn forward_ten(
    p0: Point, p1: Point, p2: Point, p3: Point, p4: Point,
    p5: Point, p6: Point, p7: Point, p8: Point, p9: Point
): int {
    if p0.x != 2 || p0.y != 10 { ret 1 }
    if p7.x != 9 || p8.x != 110 || p8.y != 100 || p9.x != 11 { ret 2 }
    42
}

fn mutate_ten(
    p0: Point, p1: Point, p2: Point, p3: Point, p4: Point,
    p5: Point, p6: Point, p7: Point, p8: Point, p9: Point
): int {
    p0.x += 1
    p1.x += 1
    p2.x += 1
    p3.x += 1
    p4.x += 1
    p5.x += 1
    p6.x += 1
    p7.x += 1
    p8.x += 1
    p9.x += 1
    if bump_ref(p8) != 210 { ret 3 }
    forward_ten(p0, p1, p2, p3, p4, p5, p6, p7, p8, p9)
}

fn main(): int {
    let p0: Point = Point[1, 10]
    let p1: Point = Point[2, 20]
    let p2: Point = Point[3, 30]
    let p3: Point = Point[4, 40]
    let p4: Point = Point[5, 50]
    let p5: Point = Point[6, 60]
    let p6: Point = Point[7, 70]
    let p7: Point = Point[8, 80]
    let p8: Point = Point[9, 90]
    let p9: Point = Point[10, 100]
    if mutate_ten(p0, p1, p2, p3, p4, p5, p6, p7, p8, p9) != 42 { ret 10 }
    if p0.x != 1 || p0.y != 10 || p1.x != 2 || p1.y != 20 { ret 11 }
    if p2.x != 3 || p2.y != 30 || p3.x != 4 || p3.y != 40 { ret 12 }
    if p4.x != 5 || p4.y != 50 || p5.x != 6 || p5.y != 60 { ret 13 }
    if p6.x != 7 || p6.y != 70 || p7.x != 8 || p7.y != 80 { ret 14 }
    if p8.x != 9 || p8.y != 90 || p9.x != 10 || p9.y != 100 { ret 15 }
    42
}
"#,
    )
    .expect("write stack parameter source");
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(
            output.status.success(),
            "stack parameter program failed: {}",
            output.status
        );
        assert_eq!(
            output.stdout,
            b"42\n",
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::remove_dir_all(&dir).expect("remove stack parameter test directory");
}

#[test]
fn mixed_and_large_aggregate_parameters_mutate_by_value_and_by_ref() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_mixed_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create mixed ABI test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("mixed_abi.brf");
    fs::write(
        &source,
        r#"
type Point[x: int, y: int]
type Mixed[a: int, f: flt, d: dbl]
type Big[tag: lng, m: Mixed, p: Point]

fn observe_mixed(m: Mixed, b: Big): int {
    if m.a != 9 || m.f != 2.5 || m.d != 3.5 { ret 1 }
    if b.tag != 99 || b.m.a != 77 || b.m.f != 4.5 || b.m.d != 6.5 || b.p.x != 55 || b.p.y != 6 {
        ret 2
    }
    42
}

fn mutate_forward(m: Mixed, b: Big): int {
    m.a = 9
    m.f = 2.5
    m.d = 3.5
    b.tag = 99
    b.m.a = 77
    b.m.f = 4.5
    b.m.d = 6.5
    b.p.x = 55
    observe_mixed(m, b)
}

fn observe_ref_state(m: Mixed, b: Big): int {
    if m.a != 21 || m.f != 6.5 || m.d != 2.0 { ret 1 }
    if b.tag != 123 || b.m.a != 4 || b.p.x != 5 || b.p.y != 66 { ret 2 }
    42
}

fn mutate_refs(ref m: Mixed, ref b: Big): int {
    m.a = 21
    m.f = 6.5
    b.tag = 123
    b.p.y = 66
    observe_ref_state(m, b)
}

fn main(): int {
    let m: Mixed = Mixed[1, 1.0, 2.0]
    let b: Big = Big[3, Mixed[4, 4.0, 5.0], Point[5, 6]]
    if mutate_forward(m, b) != 42 { ret 3 }
    if m.a != 1 || m.f != 1.0 || m.d != 2.0 { ret 4 }
    if b.tag != 3 || b.m.a != 4 || b.m.f != 4.0 || b.m.d != 5.0 { ret 5 }
    if b.p.x != 5 || b.p.y != 6 { ret 6 }
    if mutate_refs(m, b) != 42 { ret 7 }
    if m.a != 21 || m.f != 6.5 || m.d != 2.0 { ret 8 }
    if b.tag != 123 || b.m.a != 4 || b.p.x != 5 || b.p.y != 66 { ret 9 }
    42
}
"#,
    )
    .expect("write mixed ABI source");
    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(
            output.status.success(),
            "mixed ABI program failed: {}",
            output.status
        );
        assert_eq!(
            output.stdout,
            b"42\n",
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::remove_dir_all(&dir).expect("remove mixed ABI test directory");
}

#[test]
fn pointer_sourced_struct_argument_before_another_struct_argument_is_elided() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_ptrarg_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create pointer arg test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("pointer_arg.brf");
    fs::write(
        &source,
        r#"
type Point[x: int, y: int]

fn take(a: Point, b: Point): int {
    a.x + a.y + b.x + b.y
}

fn forward(ref rp: Point, q: Point): int {
    take(rp, q)
}

fn main(): int {
    let p: Point = Point[1, 2]
    let q: Point = Point[3, 4]
    if forward(p, q) != 10 { ret 1 }
    if p.x != 1 || p.y != 2 || q.x != 3 || q.y != 4 { ret 2 }
    42
}
"#,
    )
    .expect("write pointer arg source");

    let stage0_il = assert_ok(
        Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source),
    );
    let stage1_il = assert_ok(Command::new(&stage1).arg("--emit-qbe").arg(&source));
    let stage0_text = String::from_utf8(stage0_il.stdout).expect("UTF-8 QBE IL");
    let stage1_text = String::from_utf8(stage1_il.stdout).expect("UTF-8 QBE IL");
    assert_eq!(
        stage0_text.matches("blit ").count(),
        0,
        "stage 0 IL:\n{stage0_text}"
    );
    // Stage 1 still initializes the two local Point literals; all call
    // argument copies, including the pointer-sourced `rp` before `q`, are gone.
    assert_eq!(
        stage1_text.matches("blit ").count(),
        2,
        "stage 1 IL:\n{stage1_text}"
    );

    for output in run_both(&dir, &stage1, &source, &wrapper) {
        assert!(
            output.status.success(),
            "pointer argument program failed: {}",
            output.status
        );
        assert_eq!(
            output.stdout,
            b"42\n",
            "stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    fs::remove_dir_all(&dir).expect("remove pointer arg test directory");
}
