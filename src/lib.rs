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
