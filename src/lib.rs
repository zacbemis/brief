pub mod backend;
pub mod common;
pub mod frontend;
pub mod ir;

use std::path::Path;

pub fn compile_to_qbe(path: &Path, source: &str) -> Result<String, String> {
    let path_str = path.to_string_lossy();
    let typed =
        frontend::compile(source).map_err(|err| err.format_with_source(&path_str, source))?;
    let ir_program = ir::lower(&typed);
    Ok(backend::qbe::emit(&ir_program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiles_base_example_to_qbe() {
        let source = include_str!("../docs/examples/base.brf");
        let qbe = compile_to_qbe(Path::new("docs/examples/base.brf"), source).unwrap();
        assert_eq!(qbe, "export function w $main() {\n@start\n    ret 1\n}\n");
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
    fn rejects_overflowing_int_literal() {
        let err =
            compile_to_qbe(Path::new("test.brf"), "fn main: int { 999999999999 }").unwrap_err();
        assert!(err.contains("out of range"), "got: {err}");
    }
}
