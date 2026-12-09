use std::fs;
#[cfg(unix)]
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_stem(prefix: &str, name: &str) -> String {
    let pid = std::process::id();
    let seq = TEST_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{name}_{pid}_{seq}")
}

fn compile_and_run_status(name: &str, source: &str) -> ExitStatus {
    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("brief_e2e", name);
    let source_path = temp_dir.join(format!("{stem}.brf"));
    let output_bin = temp_dir.join(&stem);

    fs::write(&source_path, source).expect("failed to write temporary .brf source");

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source_path)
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

    let run = Command::new(&output_bin)
        .output()
        .expect("failed to run compiled binary");

    let _ = fs::remove_file(&output_bin);

    run.status
}

pub fn compile_source_and_run(name: &str, source: &str) -> i32 {
    compile_and_run_status(name, source)
        .code()
        .expect("compiled binary terminated by signal")
}

#[cfg(unix)]
pub fn compile_source_expect_signal(name: &str, source: &str) -> i32 {
    let status = compile_and_run_status(name, source);
    status.signal().unwrap_or_else(|| {
        panic!(
            "expected `{name}` to terminate with a signal, exited with {:?}",
            status.code()
        )
    })
}

pub fn compile_source_expect_err(name: &str, source: &str) -> String {
    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("brief_e2e_err", name);
    let source_path = temp_dir.join(format!("{stem}.brf"));
    let output_bin = temp_dir.join(&stem);

    fs::write(&source_path, source).expect("failed to write temporary .brf source");

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source_path)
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
