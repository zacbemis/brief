use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{ErrorKind, Write as _};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

const EMBEDDED_QBE: &[u8] = include_bytes!(env!("BRIEF_EMBEDDED_QBE_PATH"));
const EMBEDDED_QBE_HASH: &str = env!("BRIEF_EMBEDDED_QBE_HASH");

static EXTRACT_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn compile_to_executable(qbe_ir: &str, output: &Path, release: bool) -> Result<(), String> {
    let qbe_bin = resolve_qbe_binary()?;
    let qbe_output = run_piped_command(
        qbe_bin.as_os_str(),
        &[],
        qbe_ir.as_bytes(),
        Some("set QBE to a valid qbe executable or ensure the cache directory is executable"),
    )?;

    let cc_bin = env::var_os("CC")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| OsStr::new("cc").to_os_string());
    let safe_output = safe_cc_output_path(output);
    let mut cc_args: Vec<&OsStr> = vec![
        OsStr::new("-x"),
        OsStr::new("assembler"),
        OsStr::new("-"),
        OsStr::new("-o"),
        safe_output.as_os_str(),
    ];
    if release {
        for arg in release_link_args() {
            cc_args.push(OsStr::new(arg));
        }
    }
    let _ = run_piped_command(
        &cc_bin,
        &cc_args,
        &qbe_output.stdout,
        Some("install a C compiler (e.g. gcc or clang) and ensure `cc` is in PATH"),
    )?;

    Ok(())
}

fn release_link_args() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["-s", "-Wl,--gc-sections,-z,noseparate-code,--build-id=none"]
    } else if cfg!(unix) {
        &["-s"]
    } else {
        &[]
    }
}

fn resolve_qbe_binary() -> Result<PathBuf, String> {
    if let Some(override_bin) = env::var_os("QBE").filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(override_bin));
    }
    extract_embedded_qbe()
}

fn extract_embedded_qbe() -> Result<PathBuf, String> {
    let mut dirs = Vec::new();
    if let Some(xdg) = env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(xdg).join("brief"));
    } else if let Some(home) = env::var_os("HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(home).join(".cache").join("brief"));
    }
    dirs.push(env::temp_dir().join("brief-cache"));

    let mut last_err = String::new();
    for dir in dirs {
        match ensure_extracted_in(&dir) {
            Ok(path) => return Ok(path),
            Err(err) => last_err = err,
        }
    }

    Err(format!("failed to prepare bundled QBE: {last_err}"))
}

fn ensure_extracted_in(dir: &Path) -> Result<PathBuf, String> {
    let file_name = if cfg!(windows) {
        format!("qbe-{EMBEDDED_QBE_HASH}.exe")
    } else {
        format!("qbe-{EMBEDDED_QBE_HASH}")
    };
    let target = dir.join(file_name);
    if is_valid_cached_qbe(&target) {
        return Ok(target);
    }

    fs::create_dir_all(dir)
        .map_err(|err| format!("failed to create `{}`: {err}", dir.display()))?;

    let seq = EXTRACT_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(
        "qbe-{EMBEDDED_QBE_HASH}.tmp.{}.{seq}",
        std::process::id()
    ));

    let write_res = (|| -> std::io::Result<()> {
        fs::write(&tmp, EMBEDDED_QBE)?;
        #[cfg(unix)]
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(format!("failed to write `{}`: {err}", tmp.display()));
    }

    if let Err(err) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        if is_valid_cached_qbe(&target) {
            return Ok(target);
        }
        return Err(format!(
            "failed to install bundled QBE at `{}`: {err}",
            target.display()
        ));
    }

    Ok(target)
}

fn is_valid_cached_qbe(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() || meta.len() != EMBEDDED_QBE.len() as u64 {
        return false;
    }
    #[cfg(unix)]
    if meta.permissions().mode() & 0o111 == 0 {
        return false;
    }
    true
}

fn safe_cc_output_path(output: &Path) -> PathBuf {
    if output.is_relative()
        && output
            .as_os_str()
            .to_str()
            .is_some_and(|s| s.starts_with('-'))
    {
        Path::new(".").join(output)
    } else {
        output.to_path_buf()
    }
}

fn run_piped_command(
    program: &OsStr,
    args: &[&OsStr],
    input: &[u8],
    not_found_hint: Option<&str>,
) -> Result<Output, String> {
    let display_program = Path::new(program).display();
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|err| {
            if err.kind() == ErrorKind::NotFound
                && let Some(hint) = not_found_hint
            {
                return format!("failed to run `{display_program}`: command not found ({hint})");
            }
            format!("failed to run `{display_program}`: {err}")
        })?;

    let mut stdin = child.stdin.take().expect("piped stdin");
    let (output, write_result) = std::thread::scope(|scope| {
        let writer = scope.spawn(move || stdin.write_all(input));
        let output = child.wait_with_output();
        let write_result = writer.join().expect("stdin writer thread panicked");
        (output, write_result)
    });

    let output = output.map_err(|err| format!("failed to wait on `{display_program}`: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`{display_program}` failed:\n{stderr}"));
    }
    if let Err(err) = write_result
        && err.kind() != ErrorKind::BrokenPipe
    {
        return Err(format!(
            "failed to write input to `{display_program}`: {err}"
        ));
    }

    Ok(output)
}
