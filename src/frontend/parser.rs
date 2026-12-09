use crate::common::{CompileError, Span};
use crate::frontend::ast::{BinaryOp, Block, Expr, ExprKind, Function, Program, TypeName, UnaryOp};
use crate::frontend::lexer::{Token, TokenKind};

const PREFIX_BP: u8 = 5;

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
        self.expect(&TokenKind::LParen, "`(`")?;
        self.expect(&TokenKind::RParen, "`)`")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let (type_name, type_span) = self.expect_ident("return type")?;
        let body = self.parse_block()?;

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

    fn parse_block(&mut self) -> Result<Block, CompileError> {
        let open = self.expect(&TokenKind::LBrace, "`{`")?;
        let tail = self.parse_expr()?;
        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(Block {
            tail: Box::new(tail),
            span: open.merge(close),
        })
    }

    fn parse_expr(&mut self) -> Result<Expr, CompileError> {
        self.parse_expr_bp(0)
    }

    fn parse_expr_bp(&mut self, min_bp: u8) -> Result<Expr, CompileError> {
        let mut lhs = self.parse_prefix()?;

        while let Some((op, l_bp, r_bp)) = infix_binding_power(&self.peek().kind) {
            if l_bp < min_bp {
                break;
            }
            self.pos += 1;
            let rhs = self.parse_expr_bp(r_bp)?;
            let span = lhs.span.merge(rhs.span);
            lhs = Expr {
                kind: ExprKind::Binary {
                    op,
                    lhs: Box::new(lhs),
                    rhs: Box::new(rhs),
                },
                span,
            };
        }

        Ok(lhs)
    }

    fn parse_prefix(&mut self) -> Result<Expr, CompileError> {
        let token = self.peek().clone();
        match token.kind {
            TokenKind::IntLit(value) => {
                self.pos += 1;
                Ok(Expr {
                    kind: ExprKind::IntLit(value),
                    span: token.span,
                })
            }
            TokenKind::Minus | TokenKind::Plus => {
                self.pos += 1;
                let op = if token.kind == TokenKind::Minus {
                    UnaryOp::Neg
                } else {
                    UnaryOp::Pos
                };
                let operand = self.parse_expr_bp(PREFIX_BP)?;
                let span = token.span.merge(operand.span);
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op,
                        operand: Box::new(operand),
                    },
                    span,
                })
            }
            TokenKind::LParen => {
                self.pos += 1;
                let inner = self.parse_expr()?;
                let close = self.expect(&TokenKind::RParen, "`)`")?;
                Ok(Expr {
                    kind: ExprKind::Grouping(Box::new(inner)),
                    span: token.span.merge(close),
                })
            }
            TokenKind::LBrace => {
                let block = self.parse_block()?;
                let span = block.span;
                Ok(Expr {
                    kind: ExprKind::Block(block),
                    span,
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

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::Plus => Some((BinaryOp::Add, 1, 2)),
        TokenKind::Minus => Some((BinaryOp::Sub, 1, 2)),
        TokenKind::Star => Some((BinaryOp::Mul, 3, 4)),
        TokenKind::Slash => Some((BinaryOp::Div, 3, 4)),
        TokenKind::Percent => Some((BinaryOp::Rem, 3, 4)),
        _ => None,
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
        TokenKind::LParen => "`(`".to_string(),
        TokenKind::RParen => "`)`".to_string(),
        TokenKind::Plus => "`+`".to_string(),
        TokenKind::Minus => "`-`".to_string(),
        TokenKind::Star => "`*`".to_string(),
        TokenKind::Slash => "`/`".to_string(),
        TokenKind::Percent => "`%`".to_string(),
        TokenKind::Eof => "end of file".to_string(),
    }
}
