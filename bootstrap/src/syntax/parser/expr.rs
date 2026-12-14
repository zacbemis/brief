use crate::diag::{CompileError, Span};
use crate::ops::BitwiseOp;
use crate::syntax::ast::{
    ArgGroup, BinaryOp, BuiltinArg, Expr, ExprKind, FieldKey, Path, PathSegment, TypeName,
    TypeNameKind, UnaryOp,
};
use crate::syntax::lexer::TokenKind;
use crate::syntax::parser::{Parser, describe_token};

const PREFIX_BP: u8 = 21;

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
            TokenKind::Minus | TokenKind::Plus | TokenKind::Bang | TokenKind::Tilde
        ) {
            let op = match self.peek().kind {
                TokenKind::Minus => UnaryOp::Neg,
                TokenKind::Plus => UnaryOp::Pos,
                TokenKind::Bang => UnaryOp::Not,
                TokenKind::Tilde => UnaryOp::BitNot,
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
        loop {
            // A constructor path may end in a type argument group, as in `Box(int)[1]`.
            if self.peek().kind == TokenKind::LBracket
                && (self.paren_depth > 0 || !self.peek().newline_before)
                && matches!(
                    expr.kind,
                    ExprKind::Ident(_)
                        | ExprKind::Call { .. }
                        | ExprKind::MethodCall { .. }
                        | ExprKind::FieldAccess {
                            field: FieldKey::Named(_),
                            ..
                        }
                )
            {
                let path = expr_to_path(&expr)?;
                let (args, close) = self.parse_struct_lit_args()?;
                expr = Expr {
                    span: path.span.merge(close),
                    kind: ExprKind::StructLit { path, args },
                };
            }
            if self.peek().kind != TokenKind::Dot {
                break;
            }
            self.pos += 1;
            match &self.peek().kind {
                TokenKind::LParen => {
                    self.pos += 1;
                    self.paren_depth += 1;
                    let index = self.parse_expr();
                    self.paren_depth -= 1;
                    let index = index?;
                    let close = self.expect(&TokenKind::RParen, "`)`")?;
                    expr = Expr {
                        span: expr.span.merge(close),
                        kind: ExprKind::Index {
                            target: Box::new(expr),
                            index: Box::new(index),
                        },
                    };
                }
                TokenKind::Ident(_) => {
                    let token = self.take_token();
                    let TokenKind::Ident(field) = token.kind else {
                        unreachable!();
                    };
                    let span = expr.span.merge(token.span);
                    let same_line_or_grouped = self.paren_depth > 0 || !self.peek().newline_before;
                    if same_line_or_grouped && self.peek().kind == TokenKind::LParen {
                        let (groups, end) = self.parse_arg_groups()?;
                        expr = Expr {
                            kind: ExprKind::MethodCall {
                                receiver: Box::new(expr),
                                method: field,
                                method_span: token.span,
                                groups,
                            },
                            span: span.merge(end),
                        };
                        continue;
                    }
                    expr = Expr {
                        kind: ExprKind::FieldAccess {
                            target: Box::new(expr),
                            field: FieldKey::Named(field),
                            field_span: token.span,
                        },
                        span,
                    };
                }
                TokenKind::IntLit(index) => {
                    let index = *index;
                    let field_span = self.peek().span;
                    self.pos += 1;
                    let span = expr.span.merge(field_span);
                    expr = Expr {
                        kind: ExprKind::FieldAccess {
                            target: Box::new(expr),
                            field: FieldKey::Index(index),
                            field_span,
                        },
                        span,
                    };
                }
                // Chained positional accesses like `p.0.1` lex `0.1` as a `FloatLit`.
                // Split plain `<digits>.<digits>` tokens into two consecutive index accesses.
                TokenKind::FloatLit(text) if is_chained_field_indices(text) => {
                    let token = self.take_token();
                    let TokenKind::FloatLit(text) = token.kind else {
                        unreachable!();
                    };
                    let (first_str, second_str) = text.split_once('.').unwrap();
                    let start = token.span.start as usize;
                    let end = token.span.end as usize;
                    let first_span = Span::in_file(token.span.file, start, start + first_str.len());
                    let second_span =
                        Span::in_file(token.span.file, start + first_str.len() + 1, end);
                    let first_idx = first_str.parse::<u64>().map_err(|_| {
                        CompileError::new(
                            format!("field index `{first_str}` out of range"),
                            first_span,
                        )
                    })?;
                    let second_idx = second_str.parse::<u64>().map_err(|_| {
                        CompileError::new(
                            format!("field index `{second_str}` out of range"),
                            second_span,
                        )
                    })?;

                    let span1 = expr.span.merge(first_span);
                    expr = Expr {
                        kind: ExprKind::FieldAccess {
                            target: Box::new(expr),
                            field: FieldKey::Index(first_idx),
                            field_span: first_span,
                        },
                        span: span1,
                    };
                    let span2 = expr.span.merge(second_span);
                    expr = Expr {
                        kind: ExprKind::FieldAccess {
                            target: Box::new(expr),
                            field: FieldKey::Index(second_idx),
                            field_span: second_span,
                        },
                        span: span2,
                    };
                }
                _ => {
                    let token = self.peek();
                    return Err(CompileError::new(
                        format!(
                            "expected field name or index, found {}",
                            describe_token(&token.kind)
                        ),
                        token.span,
                    ));
                }
            }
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
            TokenKind::At => {
                let at_span = self.peek().span;
                self.pos += 1;
                let (name, name_span) = self.expect_ident("builtin name")?;
                let (args, close) = self.parse_builtin_args()?;
                Ok(Expr {
                    kind: ExprKind::Builtin {
                        name,
                        name_span,
                        args,
                    },
                    span: at_span.merge(close),
                })
            }
            TokenKind::Ident(_) => {
                let token = self.take_token();
                let TokenKind::Ident(name) = token.kind else {
                    unreachable!();
                };
                let span = token.span;
                let same_line_or_grouped = self.paren_depth > 0 || !self.peek().newline_before;
                if !same_line_or_grouped || self.peek().kind != TokenKind::LParen {
                    return Ok(Expr {
                        kind: ExprKind::Ident(name),
                        span,
                    });
                }
                let path = Path {
                    segments: vec![PathSegment {
                        name,
                        type_args: Vec::new(),
                        span,
                    }],
                    span,
                };
                let (groups, end) = self.parse_arg_groups()?;
                Ok(Expr {
                    kind: ExprKind::Call {
                        callee: path,
                        groups,
                    },
                    span: span.merge(end),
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
            TokenKind::LBracket => self.parse_list_lit(),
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

    fn parse_list_lit(&mut self) -> Result<Expr, CompileError> {
        let open = self.expect(&TokenKind::LBracket, "`[`")?;
        self.paren_depth += 1;
        let result = self.parse_list_lit_elements();
        self.paren_depth -= 1;
        let (elements, close) = result?;
        Ok(Expr {
            kind: if elements.is_empty() {
                ExprKind::UnitLit
            } else {
                ExprKind::ListLit(elements)
            },
            span: open.merge(close),
        })
    }

    fn parse_list_lit_elements(&mut self) -> Result<(Vec<Expr>, Span), CompileError> {
        let mut elements = Vec::new();
        while self.peek().kind != TokenKind::RBracket {
            elements.push(self.parse_expr()?);
            if self.peek().kind != TokenKind::Comma {
                break;
            }
            self.pos += 1;
        }
        let close = self.expect(&TokenKind::RBracket, "`]`")?;
        Ok((elements, close))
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

    fn parse_builtin_args(&mut self) -> Result<(Vec<BuiltinArg>, Span), CompileError> {
        let open = self.expect(&TokenKind::LParen, "`(`")?;
        self.enter_depth(open)?;
        self.paren_depth += 1;
        let result = self.parse_builtin_args_inner();
        self.paren_depth -= 1;
        self.depth -= 1;
        result
    }

    fn parse_builtin_args_inner(&mut self) -> Result<(Vec<BuiltinArg>, Span), CompileError> {
        let mut args = Vec::new();
        if self.peek().kind != TokenKind::RParen {
            loop {
                if self.peek().kind == TokenKind::Ref {
                    let ref_span = self.expect(&TokenKind::Ref, "`ref`")?;
                    let ty = self.parse_type_name("type")?;
                    let span = ref_span.merge(ty.span);
                    args.push(BuiltinArg::RefType { ty, span });
                } else {
                    args.push(BuiltinArg::Expr(self.parse_expr()?));
                }
                if self.peek().kind == TokenKind::Comma {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        let close = self.expect(&TokenKind::RParen, "`)`")?;
        Ok((args, close))
    }

    fn parse_arg_groups(&mut self) -> Result<(Vec<ArgGroup>, Span), CompileError> {
        let mut groups = vec![self.parse_arg_group()?];
        while self.peek().kind == TokenKind::LParen
            && (self.paren_depth > 0 || !self.peek().newline_before)
        {
            groups.push(self.parse_arg_group()?);
        }
        let end = groups.last().unwrap().span;
        Ok((groups, end))
    }

    fn parse_arg_group(&mut self) -> Result<ArgGroup, CompileError> {
        let open = self.expect(&TokenKind::LParen, "`(`")?;
        self.enter_depth(open)?;
        self.paren_depth += 1;
        let result = self.parse_call_args_inner();
        self.paren_depth -= 1;
        self.depth -= 1;
        let (args, close) = result?;
        Ok(ArgGroup {
            args,
            span: open.merge(close),
        })
    }

    fn parse_call_args_inner(&mut self) -> Result<(Vec<Expr>, Span), CompileError> {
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

pub(crate) fn expr_to_path(expr: &Expr) -> Result<Path, CompileError> {
    let mut segments = Vec::new();
    collect_path_segments(expr, &mut segments)?;
    let span = segments
        .first()
        .unwrap()
        .span
        .merge(segments.last().unwrap().span);
    Ok(Path { segments, span })
}

fn collect_path_segments(expr: &Expr, out: &mut Vec<PathSegment>) -> Result<(), CompileError> {
    match &expr.kind {
        ExprKind::Ident(name) => {
            out.push(PathSegment {
                name: name.clone(),
                type_args: Vec::new(),
                span: expr.span,
            });
            Ok(())
        }
        ExprKind::FieldAccess {
            target,
            field: FieldKey::Named(name),
            field_span,
        } => {
            collect_path_segments(target, out)?;
            out.push(PathSegment {
                name: name.clone(),
                type_args: Vec::new(),
                span: *field_span,
            });
            Ok(())
        }
        ExprKind::Call { callee, groups } => {
            let mut segs = callee.segments.clone();
            let last = segs.last_mut().expect("non-empty call path");
            if !last.type_args.is_empty() {
                return Err(CompileError::new("duplicate type argument list", expr.span));
            }
            last.type_args = group_to_type_args(groups, expr.span)?;
            last.span = last.span.merge(expr.span);
            out.extend(segs);
            Ok(())
        }
        ExprKind::MethodCall {
            receiver,
            method,
            method_span,
            groups,
        } => {
            collect_path_segments(receiver, out)?;
            out.push(PathSegment {
                name: method.clone(),
                type_args: group_to_type_args(groups, expr.span)?,
                span: Span::in_file(
                    method_span.file,
                    method_span.start as usize,
                    expr.span.end as usize,
                ),
            });
            Ok(())
        }
        _ => Err(CompileError::new("expected module or type path", expr.span)),
    }
}

fn group_to_type_args(groups: &[ArgGroup], span: Span) -> Result<Vec<TypeName>, CompileError> {
    let [group] = groups else {
        return Err(CompileError::new(
            "expected a single type argument group",
            span,
        ));
    };
    if group.args.is_empty() {
        return Err(CompileError::new(
            "expected at least one type argument",
            span,
        ));
    }
    group.args.iter().map(expr_to_type_name).collect()
}

pub(crate) fn expr_to_type_name(expr: &Expr) -> Result<TypeName, CompileError> {
    if expr.kind == ExprKind::UnitLit {
        return Ok(TypeName {
            kind: TypeNameKind::Unit,
            span: expr.span,
        });
    }
    let path = expr_to_path(expr).map_err(|err| {
        if matches!(
            expr.kind,
            ExprKind::Ident(_)
                | ExprKind::FieldAccess { .. }
                | ExprKind::Call { .. }
                | ExprKind::MethodCall { .. }
        ) {
            err
        } else {
            CompileError::new("expected type", expr.span)
        }
    })?;
    Ok(TypeName {
        kind: TypeNameKind::Path(path),
        span: expr.span,
    })
}

fn is_chained_field_indices(text: &str) -> bool {
    let Some((first, second)) = text.split_once('.') else {
        return false;
    };
    !first.is_empty()
        && !second.is_empty()
        && first.bytes().all(|b| b.is_ascii_digit())
        && second.bytes().all(|b| b.is_ascii_digit())
}

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    let (op, precedence) = match kind {
        TokenKind::OrOr => (BinaryOp::Or, 1),
        TokenKind::AndAnd => (BinaryOp::And, 3),
        TokenKind::Pipe => (BinaryOp::Bitwise(BitwiseOp::Or), 5),
        TokenKind::Caret => (BinaryOp::Bitwise(BitwiseOp::Xor), 7),
        TokenKind::Amp => (BinaryOp::Bitwise(BitwiseOp::And), 9),
        TokenKind::EqEq => (BinaryOp::Eq, 11),
        TokenKind::BangEq => (BinaryOp::Ne, 11),
        TokenKind::Lt => (BinaryOp::Lt, 13),
        TokenKind::LtEq => (BinaryOp::Le, 13),
        TokenKind::Gt => (BinaryOp::Gt, 13),
        TokenKind::GtEq => (BinaryOp::Ge, 13),
        TokenKind::Shl => (BinaryOp::Bitwise(BitwiseOp::Shl), 15),
        TokenKind::Shr => (BinaryOp::Bitwise(BitwiseOp::Shr), 15),
        TokenKind::Plus => (BinaryOp::Add, 17),
        TokenKind::Minus => (BinaryOp::Sub, 17),
        TokenKind::Star => (BinaryOp::Mul, 19),
        TokenKind::Slash => (BinaryOp::Div, 19),
        TokenKind::Percent => (BinaryOp::Rem, 19),
        _ => return None,
    };
    Some((op, precedence, precedence + 1))
}
