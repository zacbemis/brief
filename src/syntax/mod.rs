pub mod ast;
pub mod lexer;
pub mod parser;

use crate::diag::CompileError;
use crate::syntax::ast::Program;

pub fn parse_source(source: &str) -> Result<Program, CompileError> {
    let tokens = lexer::lex(source)?;
    parser::parse(tokens)
}
