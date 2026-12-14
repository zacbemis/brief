pub mod backend;
pub mod diag;
pub mod ir;
pub mod ops;
pub mod sema;
mod std_lib;
pub mod syntax;
pub mod types;

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::diag::{CompileError, FileId, SourceMap};
use crate::sema::TypedProgram;

pub fn check_source(source: &str) -> Result<TypedProgram, CompileError> {
    let ast = syntax::parse_source(source)?;
    sema::check(&ast)
}

pub fn check_sources(sources: &SourceMap) -> Result<TypedProgram, CompileError> {
    let mut programs = Vec::with_capacity(sources.files().len());
    for (idx, file) in sources.files().iter().enumerate() {
        let file_id = FileId::new(idx as u32);
        programs.push(syntax::parse_file(file_id, &file.source)?);
    }
    sema::check_programs(&programs)
}

pub fn load_sources(paths: &[PathBuf]) -> Result<SourceMap, String> {
    let mut sources = SourceMap::new();
    let mut seen = HashSet::new();
    for path in paths {
        let source = fs::read_to_string(path)
            .map_err(|err| format!("failed to read `{}`: {err}", path.display()))?;
        if source.len() > u32::MAX as usize {
            return Err(format!(
                "input file `{}` exceeds maximum supported size",
                path.display()
            ));
        }
        let key = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if !seen.insert(key) {
            return Err(format!("duplicate input file `{}`", path.display()));
        }
        sources.add_file(path.to_string_lossy(), source);
    }
    Ok(sources)
}

pub fn compile_sources_to_qbe(sources: &SourceMap) -> Result<String, String> {
    let typed = check_sources(sources).map_err(|err| sources.format_error(&err))?;
    let ir_program = ir::lower(typed);
    Ok(backend::qbe::emit(&ir_program))
}

pub fn compile_sources_with_std_to_qbe(sources: &mut SourceMap) -> Result<String, String> {
    let mut programs = Vec::with_capacity(sources.files().len());
    for (idx, file) in sources.files().iter().enumerate() {
        let file_id = FileId::new(idx as u32);
        programs.push(
            syntax::parse_file(file_id, &file.source).map_err(|err| sources.format_error(&err))?,
        );
    }

    for selection in std_lib::resolve_needed_std(&programs) {
        let file_id = sources.add_file(selection.virtual_path, selection.source);
        let mut program = syntax::parse_file(file_id, selection.source)
            .map_err(|err| sources.format_error(&err))?;
        selection.retain_selected_modules(&mut program);
        programs.push(program);
    }

    let typed = sema::check_programs(&programs).map_err(|err| sources.format_error(&err))?;
    let ir_program = ir::lower(typed);
    Ok(backend::qbe::emit(&ir_program))
}

pub fn compile_to_qbe(path: &Path, source: &str) -> Result<String, String> {
    let path_str = path.to_string_lossy();
    let typed = check_source(source).map_err(|err| err.format_with_source(&path_str, source))?;
    let ir_program = ir::lower(typed);
    Ok(backend::qbe::emit(&ir_program))
}
