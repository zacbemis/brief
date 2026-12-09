pub mod backend;
pub mod common;
pub mod frontend;
pub mod ir;

use std::path::Path;

pub fn compile_to_qbe(path: &Path, source: &str) -> Result<String, String> {
    let path_str = path.to_string_lossy();
    let typed =
        frontend::compile(source).map_err(|err| err.format_with_source(&path_str, source))?;
    let ir_program = ir::lower(typed);
    Ok(backend::qbe::emit(&ir_program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_int_literal_to_qbe() {
        let qbe = compile_to_qbe(Path::new("base.brf"), "fn main: int {\n    1\n}\n").unwrap();
        assert_eq!(qbe, "export function w $main() {\n@start\n    ret 1\n}\n");
    }

    #[test]
    fn compiles_basic_arithmetic_to_qbe() {
        let add = compile_to_qbe(Path::new("add.brf"), "fn main: int { 1 + 1 }").unwrap();
        assert_eq!(
            add,
            "export function w $main() {\n@start\n    %t0 =w add 1, 1\n    ret %t0\n}\n"
        );

        let sub = compile_to_qbe(Path::new("sub.brf"), "fn main: int { 1 - 1 }").unwrap();
        assert_eq!(
            sub,
            "export function w $main() {\n@start\n    %t0 =w sub 1, 1\n    ret %t0\n}\n"
        );

        let mul = compile_to_qbe(Path::new("mul.brf"), "fn main: int { 1 * 1 }").unwrap();
        assert_eq!(
            mul,
            "export function w $main() {\n@start\n    %t0 =w mul 1, 1\n    ret %t0\n}\n"
        );

        let div = compile_to_qbe(Path::new("div.brf"), "fn main: int { 1 / 1 }").unwrap();
        assert_eq!(
            div,
            "export function w $main() {\n@start\n    %t0 =w div 1, 1\n    ret %t0\n}\n"
        );

        let rem = compile_to_qbe(Path::new("rem.brf"), "fn main: int { 7 % 4 }").unwrap();
        assert_eq!(
            rem,
            "export function w $main() {\n@start\n    %t0 =w rem 7, 4\n    ret %t0\n}\n"
        );
    }

    #[test]
    fn respects_precedence_and_grouping() {
        let qbe = compile_to_qbe(Path::new("prec.brf"), "fn main: int { 1 + 2 * 3 }").unwrap();
        assert_eq!(
            qbe,
            "export function w $main() {\n@start\n    %t0 =w mul 2, 3\n    %t1 =w add 1, %t0\n    ret %t1\n}\n"
        );

        let grouped =
            compile_to_qbe(Path::new("group.brf"), "fn main: int { (1 + 2) * 3 }").unwrap();
        assert_eq!(
            grouped,
            "export function w $main() {\n@start\n    %t0 =w add 1, 2\n    %t1 =w mul %t0, 3\n    ret %t1\n}\n"
        );
    }

    #[test]
    fn compiles_unary_and_i32_min() {
        let neg = compile_to_qbe(Path::new("neg.brf"), "fn main: int { -(1 + 2) }").unwrap();
        assert_eq!(
            neg,
            "export function w $main() {\n@start\n    %t0 =w add 1, 2\n    %t1 =w neg %t0\n    ret %t1\n}\n"
        );

        let min = compile_to_qbe(Path::new("min.brf"), "fn main: int { -2147483648 }").unwrap();
        assert_eq!(
            min,
            "export function w $main() {\n@start\n    ret -2147483648\n}\n"
        );
    }

    #[test]
    fn rejects_unknown_return_type() {
        let err = compile_to_qbe(Path::new("test.brf"), "fn main: foo { 1 }").unwrap_err();
        assert!(err.contains("unknown type `foo`"), "got: {err}");
    }

    #[test]
    fn rejects_missing_main() {
        let err = compile_to_qbe(Path::new("test.brf"), "fn other: int { 1 }").unwrap_err();
        assert!(err.contains("missing `main` function"), "got: {err}");
    }

    #[test]
    fn rejects_duplicate_function() {
        let err = compile_to_qbe(
            Path::new("test.brf"),
            "fn main: int { 1 }\nfn main: int { 2 }",
        )
        .unwrap_err();
        assert!(err.contains("duplicate function `main`"), "got: {err}");
    }

    #[test]
    fn rejects_overflowing_int_literal() {
        let err =
            compile_to_qbe(Path::new("test.brf"), "fn main: int { 999999999999 }").unwrap_err();
        assert!(err.contains("out of range"), "got: {err}");
    }
}
