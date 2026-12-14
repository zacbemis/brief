use std::ffi::OsStr;
use std::fs;
use std::io::Write as _;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub const REPO_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
pub const ARENA_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/mem/arena.brf");
pub const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/collections/arr.brf");
pub const FILE_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/io/file.brf");
pub const IO_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/io/io.brf");
pub const LIBC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/sys/libc.brf");
pub const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/mem/memory.brf");
pub const NUM_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/num.brf");
pub const PROCESS_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/sys/process.brf");
pub const STR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/str.brf");
pub const VEC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../std/collections/vec.brf");
pub const VENDORED_QBE: &str = env!("BRIEF_EMBEDDED_QBE_PATH");

fn unique_temp_stem(prefix: &str, name: &str) -> String {
    let pid = std::process::id();
    let seq = TEST_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{name}_{pid}_{seq}")
}

fn compile_and_run_output(
    name: &str,
    source: &str,
    extra_sources: &[&Path],
    args: &[&OsStr],
    stdin_input: Option<&[u8]>,
) -> Output {
    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("brief_e2e", name);
    let source_path = temp_dir.join(format!("{stem}.brf"));
    let output_bin = temp_dir.join(&stem);

    fs::write(&source_path, source).expect("failed to write temporary .brf source");

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source_path)
        .args(extra_sources)
        .arg("-o")
        .arg(&output_bin)
        .output()
        .expect("failed to invoke brief compiler");

    let _ = fs::remove_file(&source_path);

    assert!(
        compile.status.success(),
        "failed to compile `{name}`:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
    );

    let run = match stdin_input {
        Some(bytes) => {
            let mut child = Command::new(&output_bin)
                .args(args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .expect("failed to spawn compiled binary");
            child
                .stdin
                .take()
                .expect("piped stdin")
                .write_all(bytes)
                .expect("failed to write stdin");
            child
                .wait_with_output()
                .expect("failed to wait for compiled binary")
        }
        None => Command::new(&output_bin)
            .args(args)
            .output()
            .expect("failed to run compiled binary"),
    };

    let _ = fs::remove_file(&output_bin);

    run
}

fn compile_and_run_status(name: &str, source: &str, extra_sources: &[&Path]) -> ExitStatus {
    compile_and_run_output(name, source, extra_sources, &[], None).status
}

pub fn compile_sources_and_output(name: &str, source: &str, extra_sources: &[&Path]) -> Output {
    compile_and_run_output(name, source, extra_sources, &[], None)
}

pub fn compile_sources_with_args(
    name: &str,
    source: &str,
    extra_sources: &[&Path],
    args: &[&OsStr],
) -> Output {
    compile_and_run_output(name, source, extra_sources, args, None)
}

pub fn compile_sources_with_stdin(
    name: &str,
    source: &str,
    extra_sources: &[&Path],
    stdin_input: &[u8],
) -> Output {
    compile_and_run_output(name, source, extra_sources, &[], Some(stdin_input))
}

pub fn compile_source_and_run(name: &str, source: &str) -> i32 {
    compile_sources_and_run(name, source, &[])
}

pub fn compile_with_str_and_run(name: &str, source: &str) -> i32 {
    compile_sources_and_run(name, source, &[Path::new(STR_SOURCE)])
}

pub fn compile_sources_and_run(name: &str, source: &str, extra_sources: &[&Path]) -> i32 {
    compile_and_run_status(name, source, extra_sources)
        .code()
        .expect("compiled binary terminated by signal")
}

#[cfg(unix)]
pub fn compile_source_expect_signal(name: &str, source: &str) -> i32 {
    compile_sources_expect_signal(name, source, &[])
}

#[cfg(unix)]
pub fn compile_sources_expect_signal(name: &str, source: &str, extra_sources: &[&Path]) -> i32 {
    let status = compile_and_run_status(name, source, extra_sources);
    status.signal().unwrap_or_else(|| {
        panic!(
            "expected `{name}` to terminate with a signal, exited with {:?}",
            status.code()
        )
    })
}

pub fn compile_source_expect_err(name: &str, source: &str) -> String {
    compile_sources_expect_err(name, source, &[])
}

pub fn compile_sources_expect_err(name: &str, source: &str, extra_sources: &[&Path]) -> String {
    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("brief_e2e_err", name);
    let source_path = temp_dir.join(format!("{stem}.brf"));
    let output_bin = temp_dir.join(&stem);

    fs::write(&source_path, source).expect("failed to write temporary .brf source");

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source_path)
        .args(extra_sources)
        .arg("-o")
        .arg(&output_bin)
        .output()
        .expect("failed to invoke brief compiler");

    let _ = fs::remove_file(&source_path);
    let produced_binary = output_bin.exists();
    let _ = fs::remove_file(&output_bin);

    assert!(
        !compile.status.success(),
        "expected `{name}` to fail compilation, but it succeeded"
    );
    assert!(
        !produced_binary,
        "expected failed compilation `{name}` not to produce an output binary"
    );

    String::from_utf8_lossy(&compile.stderr).into_owned()
}

pub fn compile_with_c_helper_and_run(name: &str, brief_source: &str, c_source: &str) -> i32 {
    compile_sources_with_c_helper_and_run(name, brief_source, &[], c_source)
}

pub fn compile_sources_with_c_helper_and_run(
    name: &str,
    brief_source: &str,
    extra_sources: &[&Path],
    c_source: &str,
) -> i32 {
    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("brief_e2e_ffi", name);
    let brf_path = temp_dir.join(format!("{stem}.brf"));
    let c_path = temp_dir.join(format!("{stem}.c"));
    let obj_path = temp_dir.join(format!("{stem}.o"));
    let asm_path = temp_dir.join(format!("{stem}.s"));
    let bin_path = temp_dir.join(&stem);

    fs::write(&brf_path, brief_source).expect("write temp .brf");
    fs::write(&c_path, c_source).expect("write temp .c");

    let cc_obj = Command::new("cc")
        .args(["-O2", "-std=c99", "-c"])
        .arg(&c_path)
        .arg("-o")
        .arg(&obj_path)
        .output()
        .expect("compile C helper");
    let _ = fs::remove_file(&c_path);
    assert!(
        cc_obj.status.success(),
        "C helper `{name}` failed to compile:\n{}",
        String::from_utf8_lossy(&cc_obj.stderr)
    );

    let emit = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&brf_path)
        .args(extra_sources)
        .arg("--emit-qbe")
        .output()
        .expect("run brief --emit-qbe");
    let _ = fs::remove_file(&brf_path);
    assert!(
        emit.status.success(),
        "brief `{name}` failed to compile:\n{}",
        String::from_utf8_lossy(&emit.stderr)
    );

    let mut qbe = Command::new(VENDORED_QBE)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn qbe");
    qbe.stdin
        .take()
        .unwrap()
        .write_all(&emit.stdout)
        .expect("write qbe stdin");
    let qbe_out = qbe.wait_with_output().expect("wait qbe");
    assert!(
        qbe_out.status.success(),
        "qbe `{name}` failed:\n{}",
        String::from_utf8_lossy(&qbe_out.stderr)
    );
    fs::write(&asm_path, &qbe_out.stdout).expect("write temp .s");

    let link = Command::new("cc")
        .arg(&asm_path)
        .arg(&obj_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("link brief + C helper");
    let _ = fs::remove_file(&asm_path);
    let _ = fs::remove_file(&obj_path);
    assert!(
        link.status.success(),
        "link `{name}` failed:\n{}",
        String::from_utf8_lossy(&link.stderr)
    );

    let run = Command::new(&bin_path).output().expect("run linked binary");
    let _ = fs::remove_file(&bin_path);
    run.status
        .code()
        .expect("linked binary terminated by signal")
}
