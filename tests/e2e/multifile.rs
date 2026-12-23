use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static MULTIFILE_DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempWorkspace {
    dir: PathBuf,
}

impl TempWorkspace {
    fn new(name: &str) -> Self {
        let seq = MULTIFILE_DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "brief_e2e_multi_{name}_{}_{seq}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp workspace");
        Self { dir }
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let path = self.dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&path, content).expect("write source file");
        path
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run_brief(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_brief"))
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("invoke brief compiler")
}

#[test]
fn builds_and_runs_multifile_program_with_std_layout() {
    let ws = TempWorkspace::new("std_layout");

    ws.write(
        "std/memory.brf",
        "\
mod Std {
    pub mod Memory {
        pub extern fn malloc(size: ulng): ref byt
        pub extern fn free(ref ptr: byt)
        pub extern fn memset(ref dst: byt, c: int, n: ulng): ref byt

        pub fn alloc(bytes: ulng): ref byt {
            ref p: byt = malloc(bytes)
            if p.adr == null {
                @trap()
            }
            p
        }

        pub fn zero(ref ptr: byt, bytes: ulng) {
            memset(ptr, 0, bytes)
            []
        }

        pub fn release(ref ptr: byt) {
            free(ptr)
        }
    }
}
",
    );

    ws.write(
        "std/io.brf",
        "\
mod Std {
    pub mod Io {
        pub type Buffer [
            pub ref data: byt
            pub len: ulng
        ]

        pub fn make_buffer(len: ulng): Buffer {
            ref mem: byt = Memory.alloc(len)
            Memory.zero(mem, len)
            Buffer[mem, len]
        }

        pub fn free_buffer(ref b: Buffer) {
            Memory.release(b.data)
        }

        pub fn set_byte(ref b: Buffer, idx: ulng, value: byt) {
            ref slot: byt = b.data.adr + idx
            slot = value
        }

        pub fn get_byte(ref b: Buffer, idx: ulng): byt {
            ref slot: byt = b.data.adr + idx
            slot
        }
    }
}
",
    );

    ws.write(
        "std/convert.brf",
        "\
fn to_int(x: ulng): int {
    @convert(int, x)
}

fn to_byt(x: int): byt {
    @convert(byt, x)
}
",
    );

    ws.write(
        "main.brf",
        "\
fn main(): int {
    let buf: Std.Io.Buffer = Std.Io.make_buffer(4)
    Std.Io.set_byte(buf, 0, to_byt(10))
    Std.Io.set_byte(buf, 1, to_byt(20))
    Std.Io.set_byte(buf, 2, to_byt(12))

    let sum: int = @convert(int, Std.Io.get_byte(buf, 0)) +
        @convert(int, Std.Io.get_byte(buf, 1)) +
        @convert(int, Std.Io.get_byte(buf, 2)) +
        @convert(int, Std.Io.get_byte(buf, 3))

    let buf_size: int = to_int(@size(Std.Io.Buffer))
    Std.Io.free_buffer(buf)

    if buf_size != 16 {
        ret 1
    }
    sum
}
",
    );

    // 1. `brief build main.brf std/memory.brf std/io.brf std/convert.brf` (default output `./main`).
    let build_default = run_brief(
        &ws.dir,
        &[
            "build",
            "main.brf",
            "std/memory.brf",
            "std/io.brf",
            "std/convert.brf",
        ],
    );
    assert!(
        build_default.status.success(),
        "default build failed:\n{}",
        String::from_utf8_lossy(&build_default.stderr)
    );
    let default_run = Command::new(ws.path("main"))
        .output()
        .expect("run default output binary");
    assert_eq!(default_run.status.code(), Some(42));

    // 2. Reversed input order with explicit `-o`.
    let build_rev = run_brief(
        &ws.dir,
        &[
            "build",
            "std/convert.brf",
            "std/io.brf",
            "std/memory.brf",
            "main.brf",
            "-o",
            "app_rev",
        ],
    );
    assert!(
        build_rev.status.success(),
        "reversed build failed:\n{}",
        String::from_utf8_lossy(&build_rev.stderr)
    );
    let rev_run = Command::new(ws.path("app_rev"))
        .output()
        .expect("run reversed output binary");
    assert_eq!(rev_run.status.code(), Some(42));

    // 3. Direct multi-file invocation without `build` subcommand.
    let build_direct = run_brief(
        &ws.dir,
        &[
            "main.brf",
            "std/memory.brf",
            "std/io.brf",
            "std/convert.brf",
            "-o",
            "app_direct",
        ],
    );
    assert!(
        build_direct.status.success(),
        "direct build failed:\n{}",
        String::from_utf8_lossy(&build_direct.stderr)
    );
    let direct_run = Command::new(ws.path("app_direct"))
        .output()
        .expect("run direct output binary");
    assert_eq!(direct_run.status.code(), Some(42));

    // 4. `brief build ... --emit-qbe` streams combined QBE IL to stdout.
    let emit = run_brief(
        &ws.dir,
        &[
            "build",
            "main.brf",
            "std/memory.brf",
            "std/io.brf",
            "std/convert.brf",
            "--emit-qbe",
        ],
    );
    assert!(
        emit.status.success(),
        "emit-qbe failed:\n{}",
        String::from_utf8_lossy(&emit.stderr)
    );
    let qbe = String::from_utf8_lossy(&emit.stdout);
    assert!(qbe.contains("export function w $main()"), "qbe:\n{qbe}");
    assert!(
        qbe.contains("function l $__brief_mfn_3Std_6Memory_5alloc(l %p0)"),
        "qbe:\n{qbe}"
    );
    assert!(
        qbe.contains("function w $__brief_fn_to_int(l %p0)"),
        "qbe:\n{qbe}"
    );
}

#[test]
fn handles_multifile_cli_errors_and_diagnostics() {
    let ws = TempWorkspace::new("cli_errors");
    ws.write("main.brf", "fn main(): int { helper() }\n");
    ws.write("std/helper.brf", "fn helper(): int {\n    true\n}\n");
    ws.write("ok.brf", "fn helper(): int { 0 }\n");
    ws.write("plain", "fn main(): int { helper() }\n");

    // `brief build` with no input files prints usage and exits non-zero.
    let no_files = run_brief(&ws.dir, &["build"]);
    assert!(!no_files.status.success());
    assert!(
        String::from_utf8_lossy(&no_files.stderr).contains("usage: brief [build]"),
        "got: {}",
        String::from_utf8_lossy(&no_files.stderr)
    );

    // `brief build --help` exits 0 and prints usage to stdout.
    let build_help = run_brief(&ws.dir, &["build", "--help"]);
    assert!(build_help.status.success());
    assert!(String::from_utf8_lossy(&build_help.stdout).contains("usage: brief [build]"));
    assert!(build_help.stderr.is_empty());

    // Compile error in a secondary file reports that file's path:line:col and produces no binary.
    let bad = run_brief(
        &ws.dir,
        &["build", "main.brf", "std/helper.brf", "-o", "out_bad"],
    );
    assert!(!bad.status.success());
    let bad_err = String::from_utf8_lossy(&bad.stderr);
    assert!(
        bad_err.contains(
            "std/helper.brf:1:18: error: function `helper` expects return type `int`, got `bln`"
        ),
        "got: {bad_err}"
    );
    assert!(!ws.path("out_bad").exists());

    // Duplicate input files (including `./` alias) are rejected cleanly.
    let dup = run_brief(&ws.dir, &["build", "main.brf", "ok.brf", "./ok.brf"]);
    assert!(!dup.status.success());
    let dup_err = String::from_utf8_lossy(&dup.stderr);
    assert!(
        dup_err.contains("duplicate input file `./ok.brf`"),
        "got: {dup_err}"
    );

    // Missing secondary file reports a clean read error.
    let missing = run_brief(&ws.dir, &["build", "main.brf", "std/missing.brf"]);
    assert!(!missing.status.success());
    let missing_err = String::from_utf8_lossy(&missing.stderr);
    assert!(
        missing_err.contains("failed to read `std/missing.brf`"),
        "got: {missing_err}"
    );

    // `--` disables `build` subcommand parsing so a file named `build` can be passed.
    let dash_build = run_brief(&ws.dir, &["--", "build"]);
    assert!(!dash_build.status.success());
    let dash_err = String::from_utf8_lossy(&dash_build.stderr);
    assert!(
        dash_err.contains("failed to read `build`"),
        "got: {dash_err}"
    );

    // Default output path guards against clobbering an extensionless input file.
    let guard = run_brief(&ws.dir, &["build", "plain", "ok.brf"]);
    assert!(
        guard.status.success(),
        "guard build failed:\n{}",
        String::from_utf8_lossy(&guard.stderr)
    );
    assert!(ws.path("plain.out").exists());
    assert_eq!(
        fs::read_to_string(ws.path("plain")).unwrap(),
        "fn main(): int { helper() }\n"
    );
    let guard_run = Command::new(ws.path("plain.out"))
        .output()
        .expect("run plain.out");
    assert_eq!(guard_run.status.code(), Some(0));
}

#[test]
fn builds_and_runs_multifile_program_with_use_aliases() {
    let ws = TempWorkspace::new("use_aliases");

    ws.write(
        "std/memory.brf",
        "\
mod std {
    pub mod memory {
        pub extern fn malloc(size: ulng): ref byt
        pub extern fn free(ref ptr: byt)

        pub type Block [
            pub ref ptr: byt
            pub size: ulng
        ]

        pub fn alloc(size: ulng): Block {
            ref p: byt = malloc(size)
            if p.adr == null {
                @trap()
            }
            Block[p, size]
        }

        pub fn release(ref b: Block) {
            free(b.ptr)
        }
    }
}
",
    );

    ws.write(
        "std/io.brf",
        "\
use std.memory as mem

mod std {
    pub mod io {
        pub mod helpers {
            pub fn write_pair(ref b: mem.Block, a: byt, c: byt) {
                ref p0: byt = b.ptr.adr
                ref p1: byt = b.ptr.adr + 1
                p0 = a
                p1 = c
            }

            pub fn sum_pair(ref b: mem.Block): int {
                ref p0: byt = b.ptr.adr
                ref p1: byt = b.ptr.adr + 1
                @convert(int, p0) + @convert(int, p1)
            }
        }
    }
}
",
    );

    ws.write(
        "main.brf",
        "\
use std.memory as mem
use std.io
use std.io.helpers as H

fn main(): int {
    let blk: mem.Block = mem.alloc(2)
    io.helpers.write_pair(blk, 19, 23)
    let total: int = H.sum_pair(blk)
    mem.release(blk)
    total
}
",
    );

    let build = run_brief(
        &ws.dir,
        &[
            "build",
            "main.brf",
            "std/memory.brf",
            "std/io.brf",
            "-o",
            "app",
        ],
    );
    assert!(
        build.status.success(),
        "build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(ws.path("app"))
        .output()
        .expect("run compiled binary");
    assert_eq!(run.status.code(), Some(42));
}

#[test]
fn builds_and_runs_cross_file_mutual_ref_and_matching_externs_via_use() {
    let ws = TempWorkspace::new("mutual_ref_and_externs");

    ws.write(
        "node_a.brf",
        "\
use NodeB as NB

mod NodeA {
    pub extern fn malloc(size: ulng): ref byt
    pub extern fn free(ref ptr: byt)

    pub type t [
        pub val: int
        pub ref next: NB.t
    ]

    pub fn sum(ref head: t): int {
        if head.next.adr == null {
            head.val
        } else {
            head.val + NB.sum(head.next)
        }
    }
}
",
    );

    ws.write(
        "node_b.brf",
        "\
use NodeA as NA

mod NodeB {
    // Identical `extern fn` signature in another module/file is permitted.
    pub extern fn malloc(size: ulng): ref byt
    pub extern fn free(ref ptr: byt)

    pub type t [
        pub val: int
        pub ref next: NA.t
    ]

    pub fn sum(ref head: t): int {
        if head.next.adr == null {
            head.val
        } else {
            head.val + NA.sum(head.next)
        }
    }
}
",
    );

    ws.write(
        "main.brf",
        "\
use NodeA as A
use NodeB as B

fn main(): int {
    ref raw_a: byt = A.malloc(@size(A.t))
    ref raw_b: byt = B.malloc(@size(B.t))
    if raw_a.adr == null || raw_b.adr == null {
        @trap()
    }
    ref nb: B.t = @cast(B.t, raw_b.adr)
    ref na: A.t = @cast(A.t, raw_a.adr)
    nb = B.t[17, null]
    na = A.t[25, nb]
    let total: int = A.sum(na)
    A.free(@cast(byt, na.adr))
    B.free(@cast(byt, nb.adr))
    total
}
",
    );

    let build = run_brief(
        &ws.dir,
        &["build", "main.brf", "node_a.brf", "node_b.brf", "-o", "app"],
    );
    assert!(
        build.status.success(),
        "build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(ws.path("app"))
        .output()
        .expect("run compiled binary");
    assert_eq!(run.status.code(), Some(42));
}
