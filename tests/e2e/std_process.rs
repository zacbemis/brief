use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::harness::{
    STR_SOURCE, compile_sources_and_output, compile_sources_and_run, compile_with_c_helper_and_run,
};

const ARR_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/arr.brf");
const LIBC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/sys/libc.brf");
const MEMORY_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/memory.brf");
const PROCESS_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/process.brf");

static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_temp_dir(name: &str) -> std::path::PathBuf {
    let seq = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "brief_std_process_{name}_{}_{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn runs_commands_returns_exit_codes_and_handles_invalid_args() {
    let source = r#"
use std.Arr
use std.Process
use std.Str

fn main(): int {
    // Successful exit status.
    if Process.run(["true"]) != 0 { ret 1 }

    // Non-zero exit statuses.
    if Process.run(["false"]) != 1 { ret 2 }
    if Process.run(["sh", "-c", "exit 42"]) != 42 { ret 3 }

    // Missing executable reports 127.
    if Process.run(["__brief_definitely_missing_executable__"]) != 127 { ret 4 }

    // Signal termination reports 128 + signal (SIGKILL = 9 -> 137).
    if Process.run(["sh", "-c", "kill -9 $$"]) != 137 { ret 5 }

    // Invalid arguments return -1 without spawning.
    if Process.run(Arr(Str.t).empty()) != -1 { ret 6 }
    if Process.run([""]) != -1 { ret 7 }
    if Process.run(["tr\0ue"]) != -1 { ret 8 }
    if Process.run(["echo", "ok", "bad\0arg"]) != -1 { ret 9 }

    0
}
"#;

    // Explicitly pass std files to verify standalone compilation of std/process.brf.
    let code = compile_sources_and_run(
        "std_process_status_and_validation",
        source,
        &[
            Path::new(ARR_SOURCE),
            Path::new(STR_SOURCE),
            Path::new(MEMORY_SOURCE),
            Path::new(LIBC_SOURCE),
            Path::new(PROCESS_SOURCE),
        ],
    );
    assert_eq!(code, 0);
}

#[test]
fn passes_arguments_verbatim_including_slices_and_flushes_parent_stdout() {
    let output = compile_sources_and_output(
        "std_process_args_verbatim",
        r#"
use std.IO
use std.Process
use std.Str

fn main(): int {
    IO.print("before:")
    let full: Str.t = "xxsliced_argyy"
    let sliced: Str.t = full.slice(2, 12)
    let status: int = Process.run([
        "sh",
        "-c",
        "printf '%s|%s|%s|%s\n' \"$1\" \"$2\" \"$3\" \"$4\"",
        "--",
        "hello world",
        "$HOME; echo injected",
        "'single' \"double\"",
        sliced
    ])
    if status != 0 {
        ret 1
    }
    IO.print("after")
    0
}
"#,
        &[],
    );

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        String::from_utf8(output.stdout).expect("valid utf8"),
        "before:hello world|$HOME; echo injected|'single' \"double\"|sliced_arg\nafter"
    );
    assert!(output.stderr.is_empty());
}

#[test]
fn retries_waitpid_on_interrupt_but_not_other_errors() {
    let source = r#"
use std.Process
extern fn waits_seen(): int

fn main(): int {
    if Process.run(["cmd"]) != 42 || waits_seen() != 3 { ret 1 }
    if Process.run(["cmd"]) != -1 || waits_seen() != 4 { ret 2 }
    0
}
"#;
    let shim = r#"
#include <errno.h>
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>

static int calls;
int waits_seen(void) { return calls; }
pid_t fork(void) { return 1234; }

pid_t waitpid(pid_t pid, int *status, int options) {
    if (pid != 1234 || options != 0) abort();
    switch (++calls) {
    case 1:
    case 2:
        errno = EINTR;
        return -1;
    case 3:
        *status = 42 << 8;
        return pid;
    case 4:
        errno = ECHILD;
        return -1;
    default:
        abort();
    }
}
"#;
    assert_eq!(
        compile_with_c_helper_and_run("waitpid_eintr", source, shim),
        0
    );
}

#[test]
fn autoloads_process_and_io_eprintln_for_compiler_driver_workflow() {
    let dir = unique_temp_dir("driver");
    let c_path = dir.join("hello.c");
    let bin_path = dir.join("hello_bin");
    fs::write(
        &c_path,
        "#include <stdio.h>\nint main(void) { puts(\"compiled_ok\"); return 0; }\n",
    )
    .expect("write temp c file");

    let c_str = c_path.to_string_lossy();
    let bin_str = bin_path.to_string_lossy();

    let source = format!(
        r#"
use std.IO
use std.Process

fn main(): int {{
    let status: int = Process.run([
        "cc", "-o", "{bin_str}", "{c_str}"
    ])
    if status != 0 {{
        IO.eprintln("cc failed")
        ret 1
    }}

    // Statement-position discarded return value.
    Process.run(["{bin_str}"])

    let fail_status: int = Process.run(["__brief_missing_qbe_tool__"])
    if fail_status != 0 {{
        IO.eprintln("QBE failed")
        ret 1
    }}

    0
}}
"#
    );

    let output = compile_sources_and_output("std_process_driver", &source, &[]);
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        String::from_utf8(output.stdout).expect("valid utf8"),
        "compiled_ok\n"
    );
    assert_eq!(
        String::from_utf8(output.stderr).expect("valid utf8"),
        "QBE failed\n"
    );
}
