use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use crate::harness::{REPO_ROOT, VENDORED_QBE};

#[test]
fn bootstrap_compiles_integer_addition_to_a_native_program() {
    let root = Path::new(REPO_ROOT);
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create bootstrap test directory");
    let stage1 = dir.join("brief-stage1");
    assert_ok(
        Command::new(env!("CARGO_BIN_EXE_brief"))
            .current_dir(root)
            .args(
                include_str!("../../compiler/sources.txt")
                    .lines()
                    .map(|name| root.join("compiler").join(name)),
            )
            .arg("-o")
            .arg(&stage1),
    );

    let sample = root.join("examples/add.brf");
    let source = dir.join("addition.brf");
    let il = dir.join("addition.ssa");
    let asm = dir.join("addition.s");
    let exe = dir.join("addition");
    for (input, add, expected_status) in [
        (None, "add 1, 1", 2),
        (
            Some("// sample\r\nfn main():int{19 + // rhs\n23} // eof"),
            "add 19, 23",
            42,
        ),
        (
            Some("fn main(): int { 2147483647 + 002 }"),
            "add 2147483647, 2",
            1,
        ),
    ] {
        let path = if let Some(input) = input {
            fs::write(&source, input).expect("write bootstrap input");
            &source
        } else {
            &sample
        };
        let emit = assert_ok(Command::new(&stage1).arg(path));
        assert!(emit.stderr.is_empty());
        let text = String::from_utf8(emit.stdout).expect("UTF-8 QBE IL");
        assert!(text.contains(add), "unexpected QBE IL: {text}");
        fs::write(&il, text).expect("write QBE IL");
        assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
        assert_ok(Command::new("cc").arg(&asm).arg("-o").arg(&exe));
        assert_eq!(
            Command::new(&exe)
                .status()
                .expect("run compiled program")
                .code(),
            Some(expected_status)
        );
    }

    for (input, expected) in [
        ("", ":1:1: error: expected `fn`"),
        ("fnmain(): int { 1 + 1 }", ":1:1: error: expected `fn`"),
        (
            "fn main(): int {\n    1 + }",
            ":2:9: error: expected a decimal integer",
        ),
        (
            "fn main(): int { 2147483648 + 1 }",
            ":1:18: error: integer literal does not fit in `int`",
        ),
        (
            "fn main(): int { 1 +\n    2147483648 }",
            ":2:5: error: integer literal does not fit in `int`",
        ),
        (
            "fn main(): int { 1 + 1 } garbage",
            ":1:26: error: expected end of file",
        ),
    ] {
        fs::write(&source, input).expect("write invalid bootstrap input");
        assert_failure(Command::new(&stage1).arg(&source), Some(&source), expected);
    }

    assert_failure(
        Command::new(&stage1).arg(dir.join("missing.brf")),
        None,
        "error: could not open input",
    );
    #[cfg(target_os = "linux")]
    {
        assert_failure(
            Command::new(&stage1).arg(&dir),
            Some(&dir),
            ": error: could not read input",
        );
        if let Ok(full) = fs::File::options().write(true).open("/dev/full") {
            let result = Command::new(&stage1)
                .arg(&sample)
                .stdout(full)
                .output()
                .expect("run stage 1 with full output");
            assert_eq!(result.status.code(), Some(1));
            assert_eq!(result.stderr, b"error: could not write QBE output\n");
        }
    }
    fs::remove_dir_all(&dir).expect("remove bootstrap test directory");
}

fn assert_ok(command: &mut Command) -> Output {
    let output = command.output().expect("run bootstrap command");
    assert!(
        output.status.success(),
        "{command:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn assert_failure(command: &mut Command, path: Option<&Path>, expected: &str) {
    let result = command.output().expect("run stage 1");
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty(), "failure must not emit QBE IL");
    let actual = String::from_utf8_lossy(&result.stderr);
    if let Some(path) = path {
        assert_eq!(actual, format!("{}{expected}\n", path.display()));
    } else {
        assert!(actual.contains(expected), "unexpected diagnostic: {actual}");
    }
}
