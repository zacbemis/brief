use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn compile_and_run(name: &str, relative_source: &str) -> i32 {
    let source = repo_root().join(relative_source);
    let output_bin = std::env::temp_dir().join(format!("brief_e2e_{name}_{}", std::process::id()));

    let compile = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source)
        .arg("-o")
        .arg(&output_bin)
        .output()
        .expect("failed to invoke brief compiler");

    assert!(
        compile.status.success(),
        "failed to compile {}:\nstdout: {}\nstderr: {}",
        source.display(),
        String::from_utf8_lossy(&compile.stdout),
        String::from_utf8_lossy(&compile.stderr),
    );

    let run = Command::new(&output_bin)
        .output()
        .expect("failed to run compiled binary");

    let _ = fs::remove_file(&output_bin);

    run.status
        .code()
        .expect("compiled binary terminated by signal")
}

#[test]
fn base() {
    let exit_code = compile_and_run("base", "docs/examples/base.brf");
    assert_eq!(exit_code, 1);
}
