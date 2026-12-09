use crate::diag::{CompileError, Span};
use crate::syntax::ast::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::syntax::lexer::TokenKind;
use crate::syntax::parser::{Parser, describe_token};

const PREFIX_BP: u8 = 13;

impl Parser {
    pub(super) fn parse_expr(&mut self) -> Result<Expr, CompileError> {
        self.parse_expr_bp(0)
    }

    fn parse_expr_bp(&mut self, min_bp: u8) -> Result<Expr, CompileError> {
        let start_span = self.peek().span;
        self.enter_depth(start_span)?;
        let result = self.parse_expr_bp_inner(min_bp);
        self.depth -= 1;
        result
    }

    fn parse_expr_bp_inner(&mut self, min_bp: u8) -> Result<Expr, CompileError> {
        let mut lhs = self.parse_prefix()?;

        loop {
            let next = self.peek();
            // Outside parentheses, leading `+` or `-` on a new line starts a new expression/statement.
            if self.paren_depth == 0
                && next.newline_before
                && matches!(next.kind, TokenKind::Plus | TokenKind::Minus)
            {
                break;
            }
            let Some((op, l_bp, r_bp)) = infix_binding_power(&next.kind) else {
                break;
            };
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
        if matches!(
            self.peek().kind,
            TokenKind::Minus | TokenKind::Plus | TokenKind::Bang
        ) {
            let op = match self.peek().kind {
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::Plus => UnaryOp::Pos,
                TokenKind::Bang => UnaryOp::Not,
                _ => unreachable!(),
            };
            let op_span = self.peek().span;
            self.pos += 1;
            let operand = self.parse_expr_bp(PREFIX_BP)?;
            let span = op_span.merge(operand.span);
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op,
                    operand: Box::new(operand),
                },
                span,
            });
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, CompileError> {
        let mut expr = self.parse_primary()?;
        while self.peek().kind == TokenKind::Dot {
            self.pos += 1;
            let (field, field_span) = self.expect_ident("field name")?;
            let span = expr.span.merge(field_span);
            expr = Expr {
                kind: ExprKind::FieldAccess {
                    target: Box::new(expr),
                    field,
                    field_span,
                },
                span,
            };
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, CompileError> {
        match &self.peek().kind {
            TokenKind::IntLit(value) => {
                let value = *value;
                let span = self.peek().span;
                self.pos += 1;
                Ok(Expr {
                    kind: ExprKind::IntLit(value),
                    span,
                })
            }
            TokenKind::FloatLit(_) => {
                let token = self.take_token();
                let TokenKind::FloatLit(value) = token.kind else {
                    unreachable!();
                };
                Ok(Expr {
                    kind: ExprKind::FloatLit(value),
                    span: token.span,
                })
            }
            TokenKind::CharLit(value) => {
                let value = *value;
                let span = self.peek().span;
                self.pos += 1;
                Ok(Expr {
                    kind: ExprKind::CharLit(value),
                    span,
                })
            }
            TokenKind::StrLit(_) => {
                let token = self.take_token();
                let TokenKind::StrLit(value) = token.kind else {
                    unreachable!();
                };
                Ok(Expr {
                    kind: ExprKind::StrLit(value),
                    span: token.span,
                })
            }
            TokenKind::True => {
                let span = self.peek().span;
                self.pos += 1;
                Ok(Expr {
                    kind: ExprKind::BoolLit(true),
                    span,
                })
            }
            TokenKind::False => {
                let span = self.peek().span;
                self.pos += 1;
                Ok(Expr {
                    kind: ExprKind::BoolLit(false),
                    span,
                })
            }
            TokenKind::Null => {
                let span = self.peek().span;
                self.pos += 1;
                Ok(Expr {
                    kind: ExprKind::NullLit,
                    span,
                })
            }
            TokenKind::Ident(_) => {
                let token = self.take_token();
                let TokenKind::Ident(name) = token.kind else {
                    unreachable!();
                };
                let same_line_or_grouped = self.paren_depth > 0 || !self.peek().newline_before;
                // Only treat `(` or `[` as a call or struct constructor when on the same line
                // (or inside parens), so `x\n(y + 1)` and `x\n[]` stay separate expressions.
                if self.peek().kind == TokenKind::LParen && same_line_or_grouped {
                    let (args, close) = self.parse_call_args()?;
                    Ok(Expr {
                        kind: ExprKind::Call {
                            callee: name,
                            callee_span: token.span,
                            args,
                        },
                        span: token.span.merge(close),
                    })
                } else if self.peek().kind == TokenKind::LBracket && same_line_or_grouped {
                    let (args, close) = self.parse_struct_lit_args()?;
                    Ok(Expr {
                        kind: ExprKind::StructLit {
                            name,
                            name_span: token.span,
                            args,
                        },
                        span: token.span.merge(close),
                    })
                } else {
                    Ok(Expr {
                        kind: ExprKind::Ident(name),
                        span: token.span,
                    })
                }
            }
            TokenKind::LParen => {
                let open_span = self.peek().span;
                self.pos += 1;
                self.paren_depth += 1;
                let inner = self.parse_expr()?;
                let close = self.expect(&TokenKind::RParen, "`)`")?;
                self.paren_depth -= 1;
                Ok(Expr {
                    kind: ExprKind::Grouping(Box::new(inner)),
                    span: open_span.merge(close),
                })
            }
            TokenKind::LBracket => {
                let open_span = self.peek().span;
                self.pos += 1;
                let close = self.expect(&TokenKind::RBracket, "`]`")?;
                Ok(Expr {
                    kind: ExprKind::UnitLit,
                    span: open_span.merge(close),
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
            TokenKind::If => self.parse_if_expr(),
            _ => {
                let token = self.peek();
                Err(CompileError::new(
                    format!("expected expression, found {}", describe_token(&token.kind)),
                    token.span,
                ))
            }
        }
    }

    fn parse_if_expr(&mut self) -> Result<Expr, CompileError> {
        let if_span = self.expect(&TokenKind::If, "`if`")?;
        self.enter_depth(if_span)?;
        let result = self.parse_if_expr_inner(if_span);
        self.depth -= 1;
        result
    }

    fn parse_if_expr_inner(&mut self, if_span: Span) -> Result<Expr, CompileError> {
        let condition = self.parse_expr()?;
        let then_branch = self.parse_block()?;

        let (else_branch, end_span) = if self.peek().kind == TokenKind::Else {
            self.pos += 1;
            let else_expr = if self.peek().kind == TokenKind::If {
                self.parse_if_expr()?
            } else {
                let block = self.parse_block()?;
                let span = block.span;
                Expr {
                    kind: ExprKind::Block(block),
                    span,
                }
            };
            let span = else_expr.span;
            (Some(Box::new(else_expr)), span)
        } else {
            (None, then_branch.span)
        };

        let span = if_span.merge(end_span);
        Ok(Expr {
            kind: ExprKind::If {
                condition: Box::new(condition),
                then_branch,
                else_branch,
            },
            span,
        })
    }

    fn parse_call_args(&mut self) -> Result<(Vec<Expr>, Span), CompileError> {
        self.expect(&TokenKind::LParen, "`(`")?;
        self.paren_depth += 1;

        let mut args = Vec::new();
        if self.peek().kind != TokenKind::RParen {
            loop {
                args.push(self.parse_expr()?);
                if self.peek().kind == TokenKind::Comma {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        let close = self.expect(&TokenKind::RParen, "`)`")?;
        self.paren_depth -= 1;
        Ok((args, close))
    }

    fn parse_struct_lit_args(&mut self) -> Result<(Vec<Expr>, Span), CompileError> {
        let open = self.expect(&TokenKind::LBracket, "`[`")?;
        self.enter_depth(open)?;
        let saved_paren_depth = self.paren_depth;
        self.paren_depth = 0;

        let result = self.parse_struct_lit_args_inner();
        self.paren_depth = saved_paren_depth;
        self.depth -= 1;
        result
    }

    fn parse_struct_lit_args_inner(&mut self) -> Result<(Vec<Expr>, Span), CompileError> {
        let mut args = Vec::new();
        while self.peek().kind != TokenKind::RBracket {
            args.push(self.parse_expr()?);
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
        Ok((args, close))
    }
}

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::OrOr => Some((BinaryOp::Or, 1, 2)),
        TokenKind::AndAnd => Some((BinaryOp::And, 3, 4)),
        TokenKind::EqEq => Some((BinaryOp::Eq, 5, 6)),
        TokenKind::BangEq => Some((BinaryOp::Ne, 5, 6)),
        TokenKind::Lt => Some((BinaryOp::Lt, 7, 8)),
        TokenKind::LtEq => Some((BinaryOp::Le, 7, 8)),
        TokenKind::Gt => Some((BinaryOp::Gt, 7, 8)),
        TokenKind::GtEq => Some((BinaryOp::Ge, 7, 8)),
        TokenKind::Plus => Some((BinaryOp::Add, 9, 10)),
        TokenKind::Minus => Some((BinaryOp::Sub, 9, 10)),
        TokenKind::Star => Some((BinaryOp::Mul, 11, 12)),
        TokenKind::Slash => Some((BinaryOp::Div, 11, 12)),
        TokenKind::Percent => Some((BinaryOp::Rem, 11, 12)),
        _ => None,
    }
}
