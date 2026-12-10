pub mod ast;
pub mod lexer;
pub mod parser;

use crate::diag::{CompileError, FileId};
use crate::syntax::ast::Program;

pub fn parse_source(source: &str) -> Result<Program, CompileError> {
    parse_file(FileId::ROOT, source)
}

pub fn parse_file(file: FileId, source: &str) -> Result<Program, CompileError> {
    let tokens = lexer::lex_file(file, source)?;
    parser::parse(tokens)
}
