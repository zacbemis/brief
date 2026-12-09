use std::fs;
use std::process::Command;

fn compile_source_and_run(name: &str, source: &str) -> i32 {
    let temp_dir = std::env::temp_dir();
    let pid = std::process::id();
    let source_path = temp_dir.join(format!("brief_e2e_{name}_{pid}.brf"));
    let output_bin = temp_dir.join(format!("brief_e2e_{name}_{pid}"));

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
        .code()
        .expect("compiled binary terminated by signal")
}

#[test]
fn base_literal() {
    assert_eq!(
        compile_source_and_run("base_literal", "fn main: int {\n    1\n}\n"),
        1
    );
}

#[test]
fn base_add() {
    assert_eq!(
        compile_source_and_run("base_add", "fn main: int {\n    1 + 1\n}\n"),
        2
    );
}

#[test]
fn base_sub() {
    assert_eq!(
        compile_source_and_run("base_sub", "fn main: int {\n    1 - 1\n}\n"),
        0
    );
}

#[test]
fn base_mul() {
    assert_eq!(
        compile_source_and_run("base_mul", "fn main: int {\n    1 * 1\n}\n"),
        1
    );
}

#[test]
fn base_div() {
    assert_eq!(
        compile_source_and_run("base_div", "fn main: int {\n    1 / 1\n}\n"),
        1
    );
}

#[test]
fn arithmetic_precedence_and_grouping() {
    assert_eq!(
        compile_source_and_run("prec", "fn main: int { 1 + 2 * 3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("group", "fn main: int { (1 + 2) * 3 }"),
        9
    );
}

#[test]
fn arithmetic_associativity() {
    assert_eq!(
        compile_source_and_run("sub_assoc", "fn main: int { 20 - 7 - 3 }"),
        10
    );
    assert_eq!(
        compile_source_and_run("div_assoc", "fn main: int { 24 / 6 / 2 }"),
        2
    );
}

#[test]
fn arithmetic_remainder_unary_and_block() {
    assert_eq!(compile_source_and_run("rem", "fn main: int { 17 % 5 }"), 2);
    assert_eq!(
        compile_source_and_run("unary", "fn main: int { 10 + -3 }"),
        7
    );
    assert_eq!(
        compile_source_and_run("neg_group", "fn main: int { -(3 - 8) }"),
        5
    );
    assert_eq!(
        compile_source_and_run("block_expr", "fn main: int { { 2 + 3 } * 4 }"),
        20
    );
}
