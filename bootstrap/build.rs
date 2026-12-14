use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const QBE_HEADERS: &[&str] = &["all.h", "ops.h", "amd64/all.h", "arm64/all.h", "rv64/all.h"];

const QBE_SOURCES: &[&str] = &[
    "main.c",
    "util.c",
    "parse.c",
    "abi.c",
    "cfg.c",
    "mem.c",
    "ssa.c",
    "alias.c",
    "load.c",
    "copy.c",
    "fold.c",
    "gvn.c",
    "gcm.c",
    "simpl.c",
    "ifopt.c",
    "live.c",
    "spill.c",
    "rega.c",
    "emit.c",
    "amd64/targ.c",
    "amd64/sysv.c",
    "amd64/isel.c",
    "amd64/emit.c",
    "amd64/winabi.c",
    "arm64/targ.c",
    "arm64/abi.c",
    "arm64/isel.c",
    "arm64/emit.c",
    "rv64/targ.c",
    "rv64/abi.c",
    "rv64/isel.c",
    "rv64/emit.c",
];

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let root_dir = manifest_dir
        .parent()
        .expect("bootstrap package must be in the repository root");
    let qbe_dir = root_dir.join("vendor/qbe");

    println!("cargo:rerun-if-env-changed=CC");
    for rel in QBE_HEADERS.iter().chain(QBE_SOURCES.iter()) {
        println!("cargo:rerun-if-changed={}", qbe_dir.join(rel).display());
    }

    let config_dir = out_dir.join("qbe_config");
    fs::create_dir_all(&config_dir).expect("failed to create qbe_config directory");
    let config_h = config_dir.join("config.h");
    let deftgt = default_qbe_target();
    write_if_changed(&config_h, format!("#define Deftgt {deftgt}\n").as_bytes());

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let qbe_bin_name = if target_os == "windows" {
        "qbe.exe"
    } else {
        "qbe"
    };
    let qbe_out = out_dir.join(qbe_bin_name);

    let cc = env::var("CC")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "cc".to_string());

    let mut cmd = Command::new(&cc);
    cmd.arg("-std=c99")
        .arg("-O2")
        .arg("-I")
        .arg(&config_dir)
        .arg("-I")
        .arg(&qbe_dir);
    for src in QBE_SOURCES {
        cmd.arg(qbe_dir.join(src));
    }
    cmd.arg("-o").arg(&qbe_out);

    let output = cmd.output().unwrap_or_else(|err| {
        panic!("failed to invoke C compiler `{cc}` to build bundled QBE: {err}")
    });
    if !output.status.success() {
        panic!(
            "failed to build bundled QBE with `{cc}`:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
    }

    let bytes = fs::read(&qbe_out).expect("failed to read built QBE binary");
    let hash = fnv1a_64(&bytes);
    println!(
        "cargo:rustc-env=BRIEF_EMBEDDED_QBE_PATH={}",
        qbe_out.display()
    );
    println!("cargo:rustc-env=BRIEF_EMBEDDED_QBE_HASH={hash:016x}");
}

fn default_qbe_target() -> &'static str {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    match (target_os.as_str(), target_arch.as_str()) {
        ("macos", "aarch64") => "T_arm64_apple",
        ("macos", _) => "T_amd64_apple",
        ("windows", _) => "T_amd64_win",
        (_, "aarch64") => "T_arm64",
        (_, "riscv64") => "T_rv64",
        _ => "T_amd64_sysv",
    }
}

fn write_if_changed(path: &Path, content: &[u8]) {
    if fs::read(path).ok().as_deref() != Some(content) {
        fs::write(path, content)
            .unwrap_or_else(|err| panic!("failed to write `{}`: {err}", path.display()));
    }
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}
