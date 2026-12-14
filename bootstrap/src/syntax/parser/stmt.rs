use crate::diag::{CompileError, Span};
use crate::ops::BitwiseOp;
use crate::syntax::ast::{AssignOp, Block, ExprKind, ForKind, RangeBinding, Stmt};
use crate::syntax::lexer::TokenKind;
use crate::syntax::parser::{Parser, describe_token};

impl Parser {
    pub(super) fn parse_block(&mut self) -> Result<Block, CompileError> {
        let open = self.expect(&TokenKind::LBrace, "`{`")?;
        self.enter_depth(open)?;
        let saved_paren_depth = self.paren_depth;
        self.paren_depth = 0;

        let result = self.parse_block_contents(open);
        self.paren_depth = saved_paren_depth;
        self.depth -= 1;
        result
    }

    fn parse_block_contents(&mut self, open: Span) -> Result<Block, CompileError> {
        let mut stmts = Vec::new();

        loop {
            if self.peek().kind == TokenKind::RBrace {
                let close = self.expect(&TokenKind::RBrace, "`}`")?;
                return Ok(Block {
                    stmts,
                    tail: None,
                    span: open.merge(close),
                });
            }

            match &self.peek().kind {
                TokenKind::Let | TokenKind::Ref => {
                    let stmt = self.parse_binding_stmt()?;
                    self.expect_stmt_boundary()?;
                    stmts.push(stmt);
                }
                TokenKind::Const => {
                    return Err(CompileError::new(
                        "`const` is only allowed on type fields; use `let` for local variables",
                        self.peek().span,
                    ));
                }
                TokenKind::Priv => {
                    return Err(CompileError::new(
                        "`priv` is only allowed on module items and type fields",
                        self.peek().span,
                    ));
                }
                TokenKind::For => {
                    let stmt = self.parse_for_stmt()?;
                    self.expect_stmt_boundary()?;
                    stmts.push(stmt);
                }
                TokenKind::Break => {
                    let span = self.expect(&TokenKind::Break, "`break`")?;
                    self.expect_stmt_boundary()?;
                    stmts.push(Stmt::Break { span });
                }
                TokenKind::Cont => {
                    let span = self.expect(&TokenKind::Cont, "`cont`")?;
                    self.expect_stmt_boundary()?;
                    stmts.push(Stmt::Cont { span });
                }
                TokenKind::Ret => {
                    let stmt = self.parse_ret_stmt()?;
                    stmts.push(stmt);
                }
                _ => {
                    let expr = self.parse_expr()?;
                    if !self.peek().newline_before
                        && matches!(
                            expr.kind,
                            ExprKind::Ident(_)
                                | ExprKind::Call { .. }
                                | ExprKind::MethodCall { .. }
                                | ExprKind::FieldAccess { .. }
                                | ExprKind::Index { .. }
                                | ExprKind::Grouping(_)
                        )
                        && let Some(op) = assign_op(&self.peek().kind)
                    {
                        self.pos += 1;
                        let value = self.parse_expr()?;
                        self.expect_stmt_boundary()?;
                        let span = expr.span.merge(value.span);
                        stmts.push(Stmt::Assign {
                            target: expr,
                            op,
                            value,
                            span,
                        });
                        continue;
                    }
                    if self.peek().kind == TokenKind::RBrace {
                        let close = self.expect(&TokenKind::RBrace, "`}`")?;
                        return Ok(Block {
                            stmts,
                            tail: Some(Box::new(expr)),
                            span: open.merge(close),
                        });
                    }
                    if self.is_eof() || !self.peek().newline_before {
                        self.expect(&TokenKind::RBrace, "`}`")?;
                    }
                    stmts.push(Stmt::Expr(expr));
                }
            }
        }
    }

    fn parse_binding_stmt(&mut self) -> Result<Stmt, CompileError> {
        let (is_ref, kw_span) = if self.peek().kind == TokenKind::Ref {
            (true, self.expect(&TokenKind::Ref, "`ref`")?)
        } else {
            (false, self.expect(&TokenKind::Let, "`let`")?)
        };
        let (name, name_span) = self.expect_ident("variable name")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let ty = self.parse_type_name("type")?;
        self.expect(&TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let span = kw_span.merge(value.span);

        Ok(Stmt::Let {
            is_ref,
            name,
            name_span,
            ty,
            value,
            span,
        })
    }

    fn parse_for_stmt(&mut self) -> Result<Stmt, CompileError> {
        let for_span = self.expect(&TokenKind::For, "`for`")?;

        let kind = if self.peek().kind == TokenKind::LBrace {
            ForKind::Infinite
        } else if matches!(self.peek().kind, TokenKind::Ident(_))
            && matches!(self.peek_at(1).kind, TokenKind::Colon | TokenKind::In)
        {
            let (var, var_span) = self.expect_ident("loop variable name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let ty = self.parse_type_name("loop variable type")?;
            self.expect(&TokenKind::In, "`in`")?;
            let start = self.parse_expr()?;
            let inclusive = match self.peek().kind {
                TokenKind::DotDot => {
                    self.pos += 1;
                    false
                }
                TokenKind::DotDotEq => {
                    self.pos += 1;
                    true
                }
                _ => {
                    let token = self.peek();
                    return Err(CompileError::new(
                        format!(
                            "expected `..` or `..=`, found {}",
                            describe_token(&token.kind)
                        ),
                        token.span,
                    ));
                }
            };
            let end = self.parse_expr()?;
            ForKind::Range {
                binding: Some(RangeBinding { var, var_span, ty }),
                start,
                end,
                inclusive,
            }
        } else {
            let first = self.parse_expr()?;
            if matches!(self.peek().kind, TokenKind::DotDot | TokenKind::DotDotEq) {
                let inclusive = self.peek().kind == TokenKind::DotDotEq;
                self.pos += 1;
                let end = self.parse_expr()?;
                ForKind::Range {
                    binding: None,
                    start: first,
                    end,
                    inclusive,
                }
            } else {
                ForKind::Cond(first)
            }
        };

        let body = self.parse_block()?;
        let span = for_span.merge(body.span);
        Ok(Stmt::For { kind, body, span })
    }

    fn parse_ret_stmt(&mut self) -> Result<Stmt, CompileError> {
        let ret_span = self.expect(&TokenKind::Ret, "`ret`")?;
        let next = self.peek();
        if next.kind == TokenKind::RBrace || next.kind == TokenKind::Eof || next.newline_before {
            Ok(Stmt::Ret {
                value: None,
                span: ret_span,
            })
        } else {
            let value = self.parse_expr()?;
            self.expect_stmt_boundary()?;
            let span = ret_span.merge(value.span);
            Ok(Stmt::Ret {
                value: Some(value),
                span,
            })
        }
    }

    fn expect_stmt_boundary(&self) -> Result<(), CompileError> {
        let next = self.peek();
        if next.kind == TokenKind::RBrace || next.kind == TokenKind::Eof || next.newline_before {
            Ok(())
        } else {
            Err(CompileError::new(
                format!(
                    "expected newline or `}}`, found {}",
                    describe_token(&next.kind)
                ),
                next.span,
            ))
        }
    }
}

fn assign_op(kind: &TokenKind) -> Option<AssignOp> {
    match kind {
        TokenKind::Eq => Some(AssignOp::Assign),
        TokenKind::PlusEq => Some(AssignOp::Add),
        TokenKind::MinusEq => Some(AssignOp::Sub),
        TokenKind::StarEq => Some(AssignOp::Mul),
        TokenKind::SlashEq => Some(AssignOp::Div),
        TokenKind::PercentEq => Some(AssignOp::Rem),
        TokenKind::AmpEq => Some(AssignOp::Bitwise(BitwiseOp::And)),
        TokenKind::PipeEq => Some(AssignOp::Bitwise(BitwiseOp::Or)),
        TokenKind::CaretEq => Some(AssignOp::Bitwise(BitwiseOp::Xor)),
        TokenKind::ShlEq => Some(AssignOp::Bitwise(BitwiseOp::Shl)),
        TokenKind::ShrEq => Some(AssignOp::Bitwise(BitwiseOp::Shr)),
        _ => None,
    }
}
