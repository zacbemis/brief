pub mod backend;
pub mod diag;
pub mod ir;
pub mod sema;
pub mod syntax;
pub mod types;

use std::path::Path;

use crate::diag::CompileError;
use crate::sema::TypedProgram;

pub fn check_source(source: &str) -> Result<TypedProgram, CompileError> {
    let ast = syntax::parse_source(source)?;
    sema::check(&ast)
}

pub fn compile_to_qbe(path: &Path, source: &str) -> Result<String, String> {
    let path_str = path.to_string_lossy();
    let typed = check_source(source).map_err(|err| err.format_with_source(&path_str, source))?;
    let ir_program = ir::lower(typed);
    Ok(backend::qbe::emit(&ir_program))
}
