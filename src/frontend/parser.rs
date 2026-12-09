use crate::common::{CompileError, Span};
use crate::frontend::ast::{Expr, Function, Program, TypeName};
use crate::frontend::lexer::{Token, TokenKind};

pub fn parse(tokens: Vec<Token>) -> Result<Program, CompileError> {
    let mut parser = Parser { tokens, pos: 0 };
    parser.parse_program()
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn parse_program(&mut self) -> Result<Program, CompileError> {
        let mut functions = Vec::new();
        while !self.is_eof() {
            functions.push(self.parse_function()?);
        }
        Ok(Program { functions })
    }

    fn parse_function(&mut self) -> Result<Function, CompileError> {
        self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.expect_ident("function name")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let (type_name, type_span) = self.expect_ident("return type")?;
        self.expect(&TokenKind::LBrace, "`{`")?;
        let body = self.parse_expr()?;
        self.expect(&TokenKind::RBrace, "`}`")?;

        Ok(Function {
            name,
            name_span,
            return_type: TypeName {
                name: type_name,
                span: type_span,
            },
            body,
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, CompileError> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::IntLit(value) => {
                self.pos += 1;
                Ok(Expr::IntLit {
                    value,
                    span: token.span,
                })
            }
            _ => Err(CompileError::new(
                format!("expected expression, found {}", describe_token(&token.kind)),
                token.span,
            )),
        }
    }

    fn expect(&mut self, expected: &TokenKind, label: &str) -> Result<Span, CompileError> {
        let token = self.peek().clone();
        if &token.kind == expected {
            self.pos += 1;
            Ok(token.span)
        } else {
            Err(CompileError::new(
                format!("expected {label}, found {}", describe_token(&token.kind)),
                token.span,
            ))
        }
    }

    fn expect_ident(&mut self, label: &str) -> Result<(String, Span), CompileError> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::Ident(name) => {
                self.pos += 1;
                Ok((name, token.span))
            }
            _ => Err(CompileError::new(
                format!("expected {label}, found {}", describe_token(&token.kind)),
                token.span,
            )),
        }
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }
}

fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Fn => "`fn`".to_string(),
        TokenKind::Ident(name) => format!("identifier `{name}`"),
        TokenKind::IntLit(value) => format!("integer `{value}`"),
        TokenKind::Colon => "`:`".to_string(),
        TokenKind::LBrace => "`{`".to_string(),
        TokenKind::RBrace => "`}`".to_string(),
        TokenKind::Eof => "end of file".to_string(),
    }
}
