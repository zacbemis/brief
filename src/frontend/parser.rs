use crate::common::{CompileError, Span};
use crate::frontend::ast::{
    AssignOp, BinaryOp, Block, Expr, ExprKind, ForKind, Function, Param, Program, Stmt, TypeName,
    UnaryOp,
};
use crate::frontend::lexer::{Token, TokenKind};

const PREFIX_BP: u8 = 13;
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

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    paren_depth: usize,
    depth: usize,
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
        let params = self.parse_params()?;
        let return_type = if self.peek().kind == TokenKind::Colon {
            self.pos += 1;
            Some(self.parse_type_name("return type")?)
        } else {
            None
        };
        let body = self.parse_block()?;

        Ok(Function {
            name,
            name_span,
            params,
            return_type,
            body,
        })
    }

    fn parse_params(&mut self) -> Result<Vec<Param>, CompileError> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();

        if self.peek().kind != TokenKind::RParen {
            loop {
                let (name, name_span) = self.expect_ident("parameter name")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let ty = self.parse_type_name("parameter type")?;
                let span = name_span.merge(ty.span);
                params.push(Param {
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

        self.expect(&TokenKind::RParen, "`)`")?;
        Ok(params)
    }

    fn parse_block(&mut self) -> Result<Block, CompileError> {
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
                TokenKind::Let => {
                    let stmt = self.parse_let_stmt()?;
                    self.expect_stmt_boundary()?;
                    stmts.push(stmt);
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
                TokenKind::Ident(_)
                    if !self.peek_at(1).newline_before
                        && assign_op(&self.peek_at(1).kind).is_some() =>
                {
                    let stmt = self.parse_assign_stmt()?;
                    self.expect_stmt_boundary()?;
                    stmts.push(stmt);
                }
                _ => {
                    let expr = self.parse_expr()?;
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

    fn parse_let_stmt(&mut self) -> Result<Stmt, CompileError> {
        let let_span = self.expect(&TokenKind::Let, "`let`")?;
        let (name, name_span) = self.expect_ident("variable name")?;
        self.expect(&TokenKind::Colon, "`:`")?;
        let ty = self.parse_type_name("type")?;
        self.expect(&TokenKind::Eq, "`=`")?;
        let value = self.parse_expr()?;
        let span = let_span.merge(value.span);

        Ok(Stmt::Let {
            name,
            name_span,
            ty,
            value,
            span,
        })
    }

    fn parse_assign_stmt(&mut self) -> Result<Stmt, CompileError> {
        let (name, name_span) = self.expect_ident("variable name")?;
        let op = match assign_op(&self.peek().kind) {
            Some(op) => {
                self.pos += 1;
                op
            }
            None => {
                let tok = self.peek();
                return Err(CompileError::new(
                    format!(
                        "expected assignment operator, found {}",
                        describe_token(&tok.kind)
                    ),
                    tok.span,
                ));
            }
        };
        let value = self.parse_expr()?;
        let span = name_span.merge(value.span);

        Ok(Stmt::Assign {
            name,
            name_span,
            op,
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
                var,
                var_span,
                ty,
                start,
                end,
                inclusive,
            }
        } else {
            let cond = self.parse_expr()?;
            ForKind::Cond(cond)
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

    fn parse_expr(&mut self) -> Result<Expr, CompileError> {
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
            TokenKind::Ident(_) => {
                let token = self.take_token();
                let TokenKind::Ident(name) = token.kind else {
                    unreachable!();
                };
                // Only treat `(` as a call when on the same line (or inside parens),
                // so `let y: int = x\n (y + 1)` does not parse as `x(y + 1)`.
                if self.peek().kind == TokenKind::LParen
                    && (self.paren_depth > 0 || !self.peek().newline_before)
                {
                    let (args, close) = self.parse_call_args()?;
                    Ok(Expr {
                        kind: ExprKind::Call {
                            callee: name,
                            callee_span: token.span,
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
            TokenKind::Minus | TokenKind::Plus | TokenKind::Bang => {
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
                Ok(Expr {
                    kind: ExprKind::Unary {
                        op,
                        operand: Box::new(operand),
                    },
                    span,
                })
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

    fn parse_type_name(&mut self, expected: &str) -> Result<TypeName, CompileError> {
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

    fn enter_depth(&mut self, span: Span) -> Result<(), CompileError> {
        self.depth += 1;
        if self.depth > MAX_NESTING_DEPTH {
            return Err(CompileError::new(
                "expression or block nesting exceeds maximum depth",
                span,
            ));
        }
        Ok(())
    }

    fn take_token(&mut self) -> Token {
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

    fn expect(&mut self, expected: &TokenKind, label: &str) -> Result<Span, CompileError> {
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

    fn expect_ident(&mut self, label: &str) -> Result<(String, Span), CompileError> {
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

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_at(&self, offset: usize) -> &Token {
        let idx = (self.pos + offset).min(self.tokens.len() - 1);
        &self.tokens[idx]
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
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
        _ => None,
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

fn describe_token(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Fn => "`fn`".to_string(),
        TokenKind::Let => "`let`".to_string(),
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
