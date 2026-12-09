pub mod ast;
pub mod lexer;
pub mod parser;
pub mod sema;

use crate::common::CompileError;
use crate::frontend::sema::TypedProgram;

pub fn compile(source: &str) -> Result<TypedProgram, CompileError> {
    let tokens = lexer::lex(source)?;
    let ast = parser::parse(tokens)?;
    sema::check(&ast)
}
