mod exprs;
mod items;
mod stmts;

use brief::syntax::ast::Program;
use brief::syntax::lexer::lex;
use brief::syntax::parser::parse;

fn parse_source(source: &str) -> Result<Program, String> {
    let tokens = lex(source).map_err(|err| err.format_with_source("test.brf", source))?;
    parse(tokens).map_err(|err| err.format_with_source("test.brf", source))
}
