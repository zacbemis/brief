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
    build_stage1(root, &stage1);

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
            ":2:9: error: expected an arithmetic expression",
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
            "fn main(): int { -(2147483648) }",
            ":1:20: error: integer literal does not fit in `int`",
        ),
        (
            "fn main(): int { -2147483649 }",
            ":1:18: error: integer literal does not fit in `int`",
        ),
        ("fn main(): int { (1 + 2 }", ":1:25: error: expected `)`"),
        ("fn main(): int { 1\n + 2 }", ":2:2: error: expected `}`"),
        (
            "fn main(): int { 1 + 1 } garbage",
            ":1:26: error: expected end of file",
        ),
    ] {
        fs::write(&source, input).expect("write invalid bootstrap input");
        assert_failure(Command::new(&stage1).arg(&source), Some(&source), expected);
    }

    let nested = format!(
        "fn main(): int {{ {}1{} }}",
        "(".repeat(128),
        ")".repeat(128)
    );
    fs::write(&source, nested).expect("write nested arithmetic input");
    assert_failure(
        Command::new(&stage1).arg(&source),
        Some(&source),
        ":1:146: error: expression nesting limit exceeded",
    );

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

#[test]
fn integer_arithmetic_matches_stage_zero() {
    let root = Path::new(REPO_ROOT);
    let dir =
        std::env::temp_dir().join(format!("brief_bootstrap_arithmetic_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create arithmetic test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(root, &stage1);

    // Call each emitted function from C to compare all 32 bits of its result,
    // instead of relying on the low eight bits exposed by the process exit status.
    let wrapper = dir.join("wrapper.c");
    let object = dir.join("wrapper.o");
    fs::write(
        &wrapper,
        "#include <stdio.h>\nextern int eval(void);\nint main(void) { printf(\"%d\\n\", eval()); return 0; }\n",
    )
    .expect("write arithmetic wrapper");
    assert_ok(
        Command::new("cc")
            .arg("-c")
            .arg(&wrapper)
            .arg("-o")
            .arg(&object),
    );

    let source = dir.join("arithmetic.brf");
    for (expression, expected) in [
        ("42", 42),
        ("1 + 2 * 3", 7),
        ("(10 + 2) * 3 - 4 / 2", 34),
        ("20 - 7 - 3", 10),
        ("24 / 6 / 2", 2),
        ("17 % 5 * 3", 6),
        ("-(3 + 2) * +4", -20),
        ("--5 + +-3 + -+7", -5),
        ("17 / -5", -3),
        ("-17 / 5", -3),
        ("-17 / -5", 3),
        ("17 % -5", 2),
        ("-17 % 5", -2),
        ("-17 % -5", -2),
        ("2147483647 + 1", i32::MIN),
        ("-2147483648 - 1", i32::MAX),
        ("2147483647 * 4", -4),
        ("-(-2147483648)", i32::MIN),
        ("-00000000002147483648 / 2", -1073741824),
        ("-2147483648 / -2147483648", 1),
        ("(1\n + 2)\n * 3 / // divisor below\n 3", 3),
    ] {
        fs::write(&source, format!("fn main(): int {{ {expression} }}\n"))
            .expect("write expression");
        for output in run_both(&dir, &stage1, &source, &object) {
            assert!(output.status.success(), "{expression}: {}", output.status);
            assert_eq!(
                output.stdout,
                format!("{expected}\n").as_bytes(),
                "{expression}"
            );
        }
    }

    let flat = format!("fn main(): int {{ 1{} }}", " + 1".repeat(511));
    fs::write(&source, flat).expect("write flat arithmetic input");
    for output in run_both(&dir, &stage1, &source, &object) {
        assert!(output.status.success());
        assert_eq!(output.stdout, b"512\n");
    }

    #[cfg(unix)]
    for expression in [
        "42 / 0",
        "42 % (5 - 5)",
        "-2147483648 / -1",
        "(2147483647 + 1) % (0 - 1)",
    ] {
        use std::os::unix::process::ExitStatusExt;

        fs::write(&source, format!("fn main(): int {{ {expression} }}\n"))
            .expect("write trap input");
        for output in run_both(&dir, &stage1, &source, &object) {
            assert!(
                output.status.signal().is_some(),
                "{expression}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove arithmetic test directory");
}

fn build_stage1(root: &Path, output: &Path) {
    assert_ok(
        Command::new(env!("CARGO_BIN_EXE_brief"))
            .current_dir(root)
            .args(
                include_str!("../../compiler/sources.txt")
                    .lines()
                    .map(|name| root.join("compiler").join(name)),
            )
            .arg("-o")
            .arg(output),
    );
}

fn run_both(dir: &Path, stage1: &Path, source: &Path, wrapper: &Path) -> [Output; 2] {
    let stage0_il = assert_ok(
        Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(source),
    );
    let stage1_il = assert_ok(Command::new(stage1).arg(source));
    [stage0_il, stage1_il].map(|emit| {
        let il = dir.join("arithmetic.ssa");
        let asm = dir.join("arithmetic.s");
        let exe = dir.join("arithmetic");
        let text = String::from_utf8(emit.stdout).expect("UTF-8 QBE IL");
        let text = text.replacen("$main(", "$eval(", 1);
        fs::write(&il, text).expect("write arithmetic QBE IL");
        assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
        assert_ok(
            Command::new("cc")
                .arg(&asm)
                .arg(wrapper)
                .arg("-o")
                .arg(&exe),
        );
        Command::new(&exe).output().expect("run arithmetic program")
    })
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
