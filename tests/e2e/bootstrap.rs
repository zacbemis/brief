mod bitwise;
mod builtins;
mod conditional;
mod contracts;
mod driver;
mod externs;
mod functions;
mod generics;
mod indexing;
mod literals;
mod llvm;
mod loops;
mod main_args;
mod modules;
mod optimizations;
mod param_modules;
mod pipes;
mod primitives;
mod records;
mod references;
mod stage_two;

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
        let emit = assert_ok(Command::new(&stage1).arg("--emit-qbe").arg(path));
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
    // Both stages share one nesting budget and report the same diagnostic.
    let nested_diag = format!(
        "{}:1:145: error: expression or block nesting exceeds maximum depth\n",
        source.display()
    );
    let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
        .arg(&source)
        .output()
        .expect("run stage 0 with nested arithmetic input");
    assert_eq!(stage0.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&stage0.stderr), nested_diag);
    assert_failure(
        Command::new(&stage1).arg(&source),
        Some(&source),
        ":1:145: error: expression or block nesting exceeds maximum depth",
    );

    assert_failure(
        Command::new(&stage1).arg(dir.join("missing.brf")),
        None,
        "failed to read `",
    );
    #[cfg(target_os = "linux")]
    {
        assert_failure(Command::new(&stage1).arg(&dir), None, "failed to read `");
        if let Ok(full) = fs::File::options().write(true).open("/dev/full") {
            let result = Command::new(&stage1)
                .arg("--emit-qbe")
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
fn bootstrap_example_matches_stage_zero() {
    let root = Path::new(REPO_ROOT);
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_example_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create bootstrap example test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(root, &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let sample = root.join("examples/bootstrap.brf");
    for output in run_both(&dir, &stage1, &sample, &wrapper) {
        assert!(
            output.status.success(),
            "{}: {}",
            sample.display(),
            output.status
        );
        assert_eq!(output.stdout, b"42\n");
    }
    fs::remove_dir_all(&dir).expect("remove bootstrap example test directory");
}

#[test]
fn integer_arithmetic_matches_stage_zero() {
    let root = Path::new(REPO_ROOT);
    let dir =
        std::env::temp_dir().join(format!("brief_bootstrap_arithmetic_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create arithmetic test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(root, &stage1);

    let object = build_eval_wrapper(&dir);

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

#[test]
fn locals_and_returns_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_locals_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create local variables test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let object = build_eval_wrapper(&dir);
    let source = dir.join("locals.brf");

    // Cases adapted from basics::variables_scoping_shadowing_and_assignments
    // and frontend/sema/basics.rs, within stage 1's int-only subset.
    for (body, expected) in [
        ("let x: int = 10\nret x", 10),
        ("let x: int = 10\nlet y: int = x + 5\nx = y * 2\nx", 30),
        ("let x: int = 10\n-x", -10),
        (
            "let x: int = 10\nlet y: int = {\nlet x: int = x + 5\nx\n}\nx + y",
            25,
        ),
        ("let x: int = 4\n{\nlet x: int = 7\nx += 1\n}\nx", 4),
        ("let x: int = 4\n{ x = 7 }\nret x", 7),
        (
            "let x: int = 0\nx = 10\nx += 2 * 3\nx -= 1\nx *= 4\nx /= 2 + 4\nx %= 7\nx",
            3,
        ),
        ("let a: int = 3\n(a) += {\na = 100\n5\n}\na", 8),
        ("let a: int = 3\na = {\na = 100\n5\n} + a\na", 105),
        ("let a: int = 3\na + {\na = 100\n5\n}", 8),
        ("let x: int = { ret 10\n1 / 0 }\nx", 10),
        ("ret 7\nlet x: int = 1 / 0\nx", 7),
        ("1\n+2", 2),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write local variables case");
        for output in run_both(&dir, &stage1, &source, &object) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, format!("{expected}\n").as_bytes(), "{body}");
        }
    }

    for (body, diagnostic) in [
        ("x", "undefined variable `x`"),
        ("x = 1\n1", "undefined variable `x`"),
        ("let x: int = x + 1\nx", "undefined variable `x`"),
        (
            "let x: int = 1\nlet x: int = 2\nx",
            "duplicate variable `x` in the same scope",
        ),
        (
            "{\nlet inner: int = 1\ninner\n}\ninner",
            "undefined variable `inner`",
        ),
        ("ret 1\nx", "undefined variable `x`"),
        ("let x = 1\nx", "expected `:`"),
        ("let let: int = 1\n1", "expected variable name"),
        ("let x: int = 1 x", "expected newline or `}`"),
        (
            "let x: int = 1\nlet y: int = 2\nx = y = 3\nx",
            "expected newline or `}`",
        ),
        (
            "let x: int = 1\nx + = 2\nx",
            "expected an arithmetic expression",
        ),
        (
            "let x: int = 1\nx\n+= 2\nx",
            "expected an arithmetic expression",
        ),
        ("let x: int = 1\nx = {}\nx", "expected `int`, found `[]`"),
        ("let x: int = 1", "expected `int`, found `[]`"),
        ("ret\n1", "expected a return value"),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid locals case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }
    #[cfg(unix)]
    for body in [
        "let x: int = 42\nx /= x - 42\nx",
        "let x: int = -2147483648\nx %= {\nx = 5\n-1\n}\nx",
    ] {
        use std::os::unix::process::ExitStatusExt;

        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write local arithmetic trap");
        for output in run_both(&dir, &stage1, &source, &object) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove local variables test directory");
}

#[test]
fn booleans_and_short_circuiting_match_stage_zero() {
    let dir = std::env::temp_dir().join(format!("brief_bootstrap_booleans_{}", std::process::id()));
    fs::create_dir_all(&dir).expect("create boolean test directory");
    let stage1 = dir.join("brief-stage1");
    build_stage1(Path::new(REPO_ROOT), &stage1);
    let wrapper = build_eval_wrapper(&dir);
    let source = dir.join("booleans.brf");

    // Subset-compatible cases from basics::booleans_comparisons_and_short_circuit.
    // A boolean guard with a returning RHS makes the value observable without `if`.
    for (body, expected) in [
        (
            "let flag: bln = false\nflag = !flag\nflag && { ret 42 }\n0",
            42,
        ),
        ("(!true || !!false) && { ret 1 }\n42", 42),
        (
            "let min: int = -2147483648\nlet max: int = 2147483647\n(min < max && min <= min && max > min && max >= max && min != max && min == min) && { ret 42 }\n0",
            42,
        ),
        (
            "let p: bln = true == true && true != false\np && { ret 42 }\n0",
            42,
        ),
        ("(true || false && false) && { ret 42 }\n0", 42),
        ("(1 + 2 == 3 && 4 * 2 > 7 || false) && { ret 42 }\n0", 42),
        ("(false == 1 < 2) || { ret 42 }\n0", 42),
        (
            "let ticks: int = 0\nlet a: bln = false && {\nticks += 1\ntrue\n}\nlet b: bln = true || {\nticks += 10\nfalse\n}\nlet c: bln = true && {\nticks += 100\ntrue\n}\nlet d: bln = false || {\nticks += 1000\nfalse\n}\n(a || !b || !c || d) && { ret -1 }\nticks",
            1100,
        ),
        (
            "let x: int = 2\nlet eq_mut: bln = {\nx += 3\nx * 2\n} == {\nx += 1\nx * 2 - 2\n}\n(eq_mut && x == 6) && { ret 42 }\n0",
            42,
        ),
        (
            "let z: int = 0\nfalse && (1 / z == 0)\ntrue || (-2147483648 % -1 == 0)\n42",
            42,
        ),
        (
            "false && { ret 1 }\ntrue || { ret 2 }\nfalse || (true && { ret 42 })\n0",
            42,
        ),
        (
            "let outer: bln = true\nlet answer: bln = false || {\nlet outer: bln = !outer\nouter\n}\n(outer && !answer) && { ret 42 }\n0",
            42,
        ),
        ("({ ret 42 }) || (false && { ret 1 })\n0", 42),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n")).expect("write boolean case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(output.status.success(), "{body}: {}", output.status);
            assert_eq!(output.stdout, format!("{expected}\n").as_bytes(), "{body}");
        }
    }

    for (body, diagnostic) in [
        ("let x: bln = 1\n0", "expected `bln`, found `int`"),
        ("let x: int = true\n0", "expected `int`, found `bln`"),
        (
            "let flag: bln = true\nflag = 1\n0",
            "expected `bln`, found `int`",
        ),
        (
            "let flag: bln = true\nflag += 1\n0",
            "expected numeric type, found `bln`",
        ),
        ("!1\n0", "expected `bln`, found `int`"),
        ("1 && true\n0", "expected `bln`, found `int`"),
        ("true || 0\n0", "expected `bln`, found `int`"),
        ("false && {}\n0", "expected `bln`, found `[]`"),
        ("false && missing\n0", "undefined variable `missing`"),
        ("true == 1\n0", "expected `bln`, found `int`"),
        ("false < true\n0", "cannot order values of type `bln`"),
        ("ret true", "expected `int`, found `bln`"),
        ("false && { ret 42 }", "expected `int`, found `bln`"),
        ("true & & false\n0", "expected an arithmetic expression"),
    ] {
        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write invalid boolean case");
        let stage0 = Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .arg(&source)
            .output()
            .expect("run stage 0");
        assert!(!stage0.status.success(), "stage 0 accepted {body}");
        assert_failure(Command::new(&stage1).arg(&source), None, diagnostic);
    }

    #[cfg(unix)]
    for body in ["true && (1 / 0 == 0)\n0", "false || (1 % 0 == 0)\n0"] {
        use std::os::unix::process::ExitStatusExt;

        fs::write(&source, format!("fn main(): int {{\n{body}\n}}\n"))
            .expect("write boolean trap case");
        for output in run_both(&dir, &stage1, &source, &wrapper) {
            assert!(
                output.status.signal().is_some(),
                "{body}: {}",
                output.status
            );
        }
    }
    fs::remove_dir_all(&dir).expect("remove boolean test directory");
}

fn build_eval_wrapper(dir: &Path) -> std::path::PathBuf {
    // Compare the full 32-bit result, not just the eight bits of exit status.
    let wrapper = dir.join("wrapper.c");
    let object = dir.join("wrapper.o");
    fs::write(
        &wrapper,
        "#include <stdio.h>\nextern int eval(void);\nint main(void) { printf(\"%d\\n\", eval()); return 0; }\n",
    )
    .expect("write eval wrapper");
    assert_ok(
        Command::new("cc")
            .arg("-c")
            .arg(&wrapper)
            .arg("-o")
            .arg(&object),
    );
    object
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
    run_both_files(dir, stage1, &[source], wrapper)
}

fn run_both_files(dir: &Path, stage1: &Path, sources: &[&Path], wrapper: &Path) -> [Output; 2] {
    run_both_linking(dir, stage1, sources, &[wrapper])
}

fn run_both_linking(
    dir: &Path,
    stage1: &Path,
    sources: &[&Path],
    objects: &[&Path],
) -> [Output; 2] {
    let stage0_il = assert_ok(
        Command::new(env!("CARGO_BIN_EXE_brief"))
            .arg("--emit-qbe")
            .args(sources),
    );
    let stage1_il = assert_ok(Command::new(stage1).arg("--emit-qbe").args(sources));
    [stage0_il, stage1_il].map(|emit| {
        let il = dir.join("arithmetic.ssa");
        let asm = dir.join("arithmetic.s");
        let exe = dir.join("arithmetic");
        let text = String::from_utf8(emit.stdout).expect("UTF-8 QBE IL");
        let text = text.replace("$main(", "$eval(");
        fs::write(&il, text).expect("write arithmetic QBE IL");
        assert_ok(Command::new(VENDORED_QBE).arg("-o").arg(&asm).arg(&il));
        assert_ok(
            Command::new("cc")
                .arg(&asm)
                .args(objects)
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
