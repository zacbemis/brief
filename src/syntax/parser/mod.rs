mod expr;
mod stmt;

use crate::diag::{CompileError, Span};
use crate::syntax::ast::{
    ExternFunction, FieldDecl, Function, Param, Program, ReturnType, TypeDecl, TypeName,
};
use crate::syntax::lexer::{Token, TokenKind};

const MAX_NESTING_DEPTH: usize = 128;

pub fn parse(tokens: Vec<Token>) -> Result<Program, CompileError> {
    let mut parser = Parser {
        tokens,
        pos: 0,
        paren_depth: 0,
        depth: 0,
    };
    parser.parse_program()
}

pub(super) struct Parser {
    pub(super) tokens: Vec<Token>,
    pub(super) pos: usize,
    pub(super) paren_depth: usize,
    pub(super) depth: usize,
}

impl Parser {
    fn parse_program(&mut self) -> Result<Program, CompileError> {
        let mut types = Vec::new();
        let mut extern_functions = Vec::new();
        let mut functions = Vec::new();
        while !self.is_eof() {
            match self.peek().kind {
                TokenKind::Type => types.push(self.parse_type_decl()?),
                TokenKind::Extern => extern_functions.push(self.parse_extern_function()?),
                TokenKind::Fn => functions.push(self.parse_function()?),
                _ => {
                    let token = self.peek();
                    return Err(CompileError::new(
                        format!(
                            "expected `fn`, `extern`, or `type`, found {}",
                            describe_token(&token.kind)
                        ),
                        token.span,
                    ));
                }
            }
        }
        Ok(Program {
            types,
            extern_functions,
            functions,
        })
    }

    fn parse_type_decl(&mut self) -> Result<TypeDecl, CompileError> {
        let type_span = self.expect(&TokenKind::Type, "`type`")?;
        let (name, name_span) = self.expect_ident("type name")?;
        self.expect(&TokenKind::LBracket, "`[`")?;

        let mut fields = Vec::new();
        while self.peek().kind != TokenKind::RBracket {
            let ref_span = if self.peek().kind == TokenKind::Ref {
                Some(self.expect(&TokenKind::Ref, "`ref`")?)
            } else {
                None
            };
            let (field_name, field_name_span) = self.expect_ident("field name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type_name("field type")?;
            let start_span = ref_span.unwrap_or(field_name_span);
            let field_span = start_span.merge(ty.span);
            fields.push(FieldDecl {
                is_ref: ref_span.is_some(),
                name: field_name,
                name_span: field_name_span,
                ty,
                span: field_span,
            });

            if self.peek().kind == TokenKind::Comma {
                self.pos += 1;
            } else if self.peek().kind == TokenKind::RBracket || self.peek().newline_before {
                continue;
            } else {
                let token = self.peek();
                return Err(CompileError::new(
                    format!(
                        "expected `,`, newline, or `]`, found {}",
                        describe_token(&token.kind)
                    ),
                    token.span,
                ));
            }
        }

        let close = self.expect(&TokenKind::RBracket, "`]`")?;
        Ok(TypeDecl {
            name,
            name_span,
            fields,
            span: type_span.merge(close),
        })
    }

    fn parse_extern_function(&mut self) -> Result<ExternFunction, CompileError> {
        let extern_span = self.expect(&TokenKind::Extern, "`extern`")?;
        self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.expect_ident("function name")?;
        let (params, params_end) = self.parse_params()?;
        let return_type = self.parse_optional_return_type()?;
        if self.peek().kind == TokenKind::LBrace {
            return Err(CompileError::new(
                "extern function cannot have a body",
                self.peek().span,
            ));
        }
        let end_span = return_type.as_ref().map_or(params_end, |ret| ret.span);

        Ok(ExternFunction {
            name,
            name_span,
            params,
            return_type,
            span: extern_span.merge(end_span),
        })
    }

    fn parse_function(&mut self) -> Result<Function, CompileError> {
        self.expect(&TokenKind::Fn, "`fn`")?;
        let (name, name_span) = self.expect_ident("function name")?;
        let (params, _) = self.parse_params()?;
        let return_type = self.parse_optional_return_type()?;
        let body = self.parse_block()?;

        Ok(Function {
            name,
            name_span,
            params,
            return_type,
            body,
        })
    }

    fn parse_optional_return_type(&mut self) -> Result<Option<ReturnType>, CompileError> {
        if self.peek().kind != TokenKind::Colon {
            return Ok(None);
        }
        self.pos += 1;
        let ref_span = if self.peek().kind == TokenKind::Ref {
            Some(self.expect(&TokenKind::Ref, "`ref`")?)
        } else {
            None
        };
        let ty = self.parse_type_name("return type")?;
        let span = ref_span.map_or(ty.span, |rs| rs.merge(ty.span));
        Ok(Some(ReturnType {
            is_ref: ref_span.is_some(),
            ty,
            span,
        }))
    }

    fn parse_params(&mut self) -> Result<(Vec<Param>, Span), CompileError> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();

        if self.peek().kind != TokenKind::RParen {
            loop {
                let ref_span = if self.peek().kind == TokenKind::Ref {
                    Some(self.expect(&TokenKind::Ref, "`ref`")?)
                } else {
                    None
                };
                let (name, name_span) = self.expect_ident("parameter name")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let ty = self.parse_type_name("parameter type")?;
                let span = ref_span.unwrap_or(name_span).merge(ty.span);
                params.push(Param {
                    is_ref: ref_span.is_some(),
                    name,
                    name_span,
                    ty,
                    span,
                });

                if self.peek().kind == TokenKind::Comma {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        let close = self.expect(&TokenKind::RParen, "`)`")?;
        Ok((params, close))
    }

    pub(super) fn parse_type_name(&mut self, expected: &str) -> Result<TypeName, CompileError> {
        if self.peek().kind == TokenKind::LBracket {
            let open = self.expect(&TokenKind::LBracket, "`[`")?;
            let close = self.expect(&TokenKind::RBracket, "`]`")?;
            return Ok(TypeName {
                name: "[]".to_string(),
                span: open.merge(close),
            });
        }
        let (name, span) = self.expect_ident(expected)?;
        Ok(TypeName { name, span })
    }

    pub(super) fn enter_depth(&mut self, span: Span) -> Result<(), CompileError> {
        self.depth += 1;
        if self.depth > MAX_NESTING_DEPTH {
            return Err(CompileError::new(
                "expression or block nesting exceeds maximum depth",
                span,
            ));
        }
        Ok(())
    }

    pub(super) fn take_token(&mut self) -> Token {
        let token = &mut self.tokens[self.pos];
        let kind = std::mem::replace(&mut token.kind, TokenKind::Eof);
        let span = token.span;
        let newline_before = token.newline_before;
        self.pos += 1;
        Token {
            kind,
            span,
            newline_before,
        }
    }

    pub(super) fn expect(
        &mut self,
        expected: &TokenKind,
        label: &str,
    ) -> Result<Span, CompileError> {
        if &self.peek().kind == expected {
            let span = self.peek().span;
            self.pos += 1;
            Ok(span)
        } else {
            let token = self.peek();
            Err(CompileError::new(
                format!("expected {label}, found {}", describe_token(&token.kind)),
                token.span,
            ))
        }
    }

    pub(super) fn expect_ident(&mut self, label: &str) -> Result<(String, Span), CompileError> {
        if matches!(self.peek().kind, TokenKind::Ident(_)) {
            let token = self.take_token();
            let TokenKind::Ident(name) = token.kind else {
                unreachable!();
            };
            Ok((name, token.span))
        } else {
            let token = self.peek();
            Err(CompileError::new(
                format!("expected {label}, found {}", describe_token(&token.kind)),
                token.span,
            ))
        }
    }

    pub(super) fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    pub(super) fn peek_at(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    pub(super) fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }
}

pub(super) fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Extern => "`extern`".to_string(),
        TokenKind::Fn => "`fn`".to_string(),
        TokenKind::Type => "`type`".to_string(),
        TokenKind::Let => "`let`".to_string(),
        TokenKind::Ref => "`ref`".to_string(),
        TokenKind::Null => "`null`".to_string(),
        TokenKind::If => "`if`".to_string(),
        TokenKind::Else => "`else`".to_string(),
        TokenKind::For => "`for`".to_string(),
        TokenKind::In => "`in`".to_string(),
        TokenKind::Break => "`break`".to_string(),
        TokenKind::Cont => "`cont`".to_string(),
        TokenKind::Ret => "`ret`".to_string(),
        TokenKind::True => "`true`".to_string(),
        TokenKind::False => "`false`".to_string(),
        TokenKind::Ident(name) => format!("identifier `{name}`"),
        TokenKind::IntLit(value) => format!("integer `{value}`"),
        TokenKind::FloatLit(value) => format!("float `{value}`"),
        TokenKind::CharLit(value) => format!("character `{value:?}`"),
        TokenKind::StrLit(value) => format!("string `{value:?}`"),
        TokenKind::Colon => "`:`".to_string(),
        TokenKind::Comma => "`,`".to_string(),
        TokenKind::Dot => "`.`".to_string(),
        TokenKind::Eq => "`=`".to_string(),
        TokenKind::DotDot => "`..`".to_string(),
        TokenKind::DotDotEq => "`..=`".to_string(),
        TokenKind::LBrace => "`{`".to_string(),
        TokenKind::RBrace => "`}`".to_string(),
        TokenKind::LParen => "`(`".to_string(),
        TokenKind::RParen => "`)`".to_string(),
        TokenKind::LBracket => "`[`".to_string(),
        TokenKind::RBracket => "`]`".to_string(),
        TokenKind::Plus => "`+`".to_string(),
        TokenKind::Minus => "`-`".to_string(),
        TokenKind::Star => "`*`".to_string(),
        TokenKind::Slash => "`/`".to_string(),
        TokenKind::Percent => "`%`".to_string(),
        TokenKind::PlusEq => "`+=`".to_string(),
        TokenKind::MinusEq => "`-=`".to_string(),
        TokenKind::StarEq => "`*=`".to_string(),
        TokenKind::SlashEq => "`/=`".to_string(),
        TokenKind::PercentEq => "`%=`".to_string(),
        TokenKind::Bang => "`!`".to_string(),
        TokenKind::EqEq => "`==`".to_string(),
        TokenKind::BangEq => "`!=`".to_string(),
        TokenKind::Lt => "`<`".to_string(),
        TokenKind::LtEq => "`<=`".to_string(),
        TokenKind::Gt => "`>`".to_string(),
        TokenKind::GtEq => "`>=`".to_string(),
        TokenKind::AndAnd => "`&&`".to_string(),
        TokenKind::OrOr => "`||`".to_string(),
        TokenKind::Eof => "end of file".to_string(),
    }
}
