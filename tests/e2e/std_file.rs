use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::harness::{STR_SOURCE, compile_sources_and_run};

const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");
const FILE_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/file.brf");
const LIBC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/sys/libc.brf");
const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");
const VEC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/vec.brf");

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_dir(name: &str) -> std::path::PathBuf {
    let seq = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "brief_std_file_{name}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn opens_writes_reads_appends_and_closes_files() {
    let dir = unique_temp_dir("basic");
    let path = dir.join("sample.bin");
    let path_str = path.to_string_lossy();

    let source = format!(
        r#"
use std.Arr
use std.File
use std.Str
use std.Vec

fn main(): int {{
    let p: Str.t = "{path_str}"

    // Write bytes with `write` (sequence literal + slice + empty) and `write_str`.
    let w: File.t = File.open(p, "wb")
    if !w.is_open() {{ ret 1 }}
    let n1: ulng = w.write([65, 66, 0, 67])
    let extra: Arr(byt).t = [99, 68, 69, 99]
    let n2: ulng = w.write(extra.slice(1, 3))
    let n3: ulng = w.write(Arr(byt).empty())
    let n4: ulng = w.write_str("!!")
    let n5: ulng = w.write_str("")
    w.flush()
    w.close()
    // Double close and ops on closed file are safe no-ops.
    w.close()
    if w.is_open() {{ ret 2 }}
    if n1 != 4 || n2 != 2 || n3 != 0 || n4 != 2 || n5 != 0 {{ ret 3 }}
    if w.write([1, 2]) != 0 || w.read(extra) != 0 {{ ret 4 }}
    let empty_closed: Vec(byt).t = w.read_all()
    if !empty_closed.is_empty() || empty_closed.cap() != 0 {{ ret 5 }}

    // Append mode adds to existing bytes.
    let a: File.t = File.open(p, "ab")
    if !a.is_open() {{ ret 6 }}
    if a.write([10]) != 1 {{ ret 7 }}
    a.close()

    // Chunked `read` into Arr(byt) and slices until EOF.
    let r: File.t = File.open(p, "rb")
    if !r.is_open() {{ ret 8 }}
    let buf: Arr(byt).t = [0, 0, 0, 0, 0]
    if r.read(Arr(byt).empty()) != 0 {{ ret 9 }}
    let got1: ulng = r.read(buf.slice(0, 4))
    if got1 != 4 || buf.0 != 65 || buf.1 != 66 || buf.2 != 0 || buf.3 != 67 {{ ret 10 }}
    let got2: ulng = r.read(buf)
    if got2 != 5 || buf.0 != 68 || buf.1 != 69 || buf.2 != 33 || buf.3 != 33 || buf.4 != 10 {{ ret 11 }}
    if r.read(buf) != 0 {{ ret 12 }}
    r.close()

    // `read_all` reads entire binary file including embedded NULs.
    let r2: File.t = File.open(p, "rb")
    if !r2.is_open() {{ ret 13 }}
    let all: Vec(byt).t = r2.read_all()
    r2.close()
    if all.len() != 9 {{
        all.free()
        ret 14
    }}
    let ok: bln = all.0 == 65 && all.1 == 66 && all.2 == 0 && all.3 == 67
        && all.4 == 68 && all.5 == 69 && all.6 == 33 && all.7 == 33 && all.8 == 10
    all.free()
    if !ok {{ ret 15 }}
    0
}}
"#
    );

    // Explicitly pass all std files to verify standalone compilation of std/file.brf.
    let code = compile_sources_and_run(
        "std_file_basic",
        &source,
        &[
            Path::new(MEMORY_SOURCE),
            Path::new(ARR_SOURCE),
            Path::new(VEC_SOURCE),
            Path::new(STR_SOURCE),
            Path::new(LIBC_SOURCE),
            Path::new(FILE_SOURCE),
        ],
    );
    assert_eq!(code, 0);
    assert_eq!(fs::read(&path).expect("read written file"), b"AB\0CDE!!\n");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn read_all_handles_empty_boundary_and_large_files_with_auto_loaded_std() {
    let dir = unique_temp_dir("large");
    let empty_path = dir.join("empty.bin");
    let exact_path = dir.join("exact4096.bin");
    let large_path = dir.join("large.bin");

    let exact_bytes: Vec<u8> = (0..4096usize).map(|i| ((i * 31 + 7) % 256) as u8).collect();
    let large_bytes: Vec<u8> = (0..12345usize)
        .map(|i| ((i * 17 + 3) % 256) as u8)
        .collect();
    fs::write(&empty_path, []).expect("write empty");
    fs::write(&exact_path, &exact_bytes).expect("write exact");
    fs::write(&large_path, &large_bytes).expect("write large");

    let empty_str = empty_path.to_string_lossy();
    let exact_str = exact_path.to_string_lossy();
    let large_str = large_path.to_string_lossy();

    // No explicit std/*.brf arguments: verifies `brief` auto-loads `std.File` and its deps.
    let source = format!(
        r#"
use std.File
use std.Str
use std.Vec

fn check_pattern(ref data: Vec(byt).t, expected_len: ulng, mul: ulng, add: ulng): bln {{
    if data.len() != expected_len {{
        ret false
    }}
    for i: ulng in 0..expected_len {{
        let expected: byt = @convert(byt, (i * mul + add) % 256)
        if data.(i) != expected {{
            ret false
        }}
    }}
    true
}}

fn main(): int {{
    // Empty file: read_all frees buffer and returns empty Vec.
    let f0: File.t = File.open("{empty_str}", "rb")
    if !f0.is_open() {{ ret 1 }}
    let d0: Vec(byt).t = f0.read_all()
    f0.close()
    if !d0.is_empty() || d0.cap() != 0 {{ ret 2 }}

    // Exact 4096-byte chunk boundary.
    let f1: File.t = File.open("{exact_str}", "rb")
    if !f1.is_open() {{ ret 3 }}
    let d1: Vec(byt).t = f1.read_all()
    f1.close()
    let ok1: bln = check_pattern(d1, 4096, 31, 7)
    d1.free()
    if !ok1 {{ ret 4 }}

    // Multi-chunk (> 8192 bytes) file, also testing non-NUL-terminated Str slices for path & mode.
    let wrapped_path: Str.t = "<<<{large_str}>>>"
    let sliced_path: Str.t = wrapped_path.slice(3, wrapped_path.len() - 3)
    let wrapped_mode: Str.t = "XXrbYY"
    let sliced_mode: Str.t = wrapped_mode.slice(2, 4)

    let f2: File.t = File.open(sliced_path, sliced_mode)
    if !f2.is_open() {{ ret 5 }}
    let d2: Vec(byt).t = f2.read_all()
    f2.close()
    let ok2: bln = check_pattern(d2, 12345, 17, 3)
    d2.free()
    if !ok2 {{ ret 6 }}

    // Invalid opens: missing file, empty path/mode, and embedded NULs.
    let missing: File.t = File.open("{empty_str}.does_not_exist", "rb")
    if missing.is_open() {{ ret 7 }}
    let empty_p: File.t = File.open("", "rb")
    if empty_p.is_open() {{ ret 8 }}
    let empty_m: File.t = File.open("{empty_str}", "")
    if empty_m.is_open() {{ ret 9 }}
    let nul_p: File.t = File.open("{empty_str}\0ignored", "rb")
    if nul_p.is_open() {{ ret 10 }}
    let nul_m: File.t = File.open("{empty_str}", "rb\0x")
    if nul_m.is_open() {{ ret 11 }}

    0
}}
"#
    );

    let code = compile_sources_and_run("std_file_large_autoload", &source, &[]);
    assert_eq!(code, 0);

    let _ = fs::remove_dir_all(&dir);
}
