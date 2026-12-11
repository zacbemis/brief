mod expr;
mod stmt;

pub(crate) use expr::{expr_to_path, expr_to_type_name};

use crate::diag::{CompileError, Span};
use crate::syntax::ast::{
    ContractDecl, ExternFunction, FieldDecl, Function, ModuleAliasDecl, ModuleDecl, Param,
    ParamGroup, Path, PathSegment, Program, ReturnType, TypeDecl, TypeName, TypeNameKind,
    TypeParam, UseDecl,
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

enum ParsedModuleItem {
    Decl(ModuleDecl),
    Alias(ModuleAliasDecl),
}

impl Parser {
    fn parse_program(&mut self) -> Result<Program, CompileError> {
        let mut uses = Vec::new();
        let mut module_aliases = Vec::new();
        let mut modules = Vec::new();
        let mut types = Vec::new();
        let mut extern_functions = Vec::new();
        let mut functions = Vec::new();
        while !self.is_eof() {
            match self.peek().kind {
                TokenKind::Use => uses.push(self.parse_use_decl()?),
                TokenKind::Mod => match self.parse_module_item()? {
                    ParsedModuleItem::Decl(decl) => modules.push(decl),
                    ParsedModuleItem::Alias(alias) => module_aliases.push(alias),
                },
                TokenKind::Type => types.push(self.parse_type_decl()?),
                TokenKind::Extern => extern_functions.push(self.parse_extern_function()?),
                TokenKind::Fn => functions.push(self.parse_function()?),
                TokenKind::Const => {
                    return Err(CompileError::new(
                        "`const` is only allowed on type fields",
                        self.peek().span,
                    ));
                }
                _ => {
                    let token = self.peek();
                    return Err(CompileError::new(
                        format!(
                            "expected `fn`, `extern`, `type`, `mod`, or `use`, found {}",
                            describe_token(&token.kind)
                        ),
                        token.span,
                    ));
                }
            }
        }
        Ok(Program {
            uses,
            module_aliases,
            modules,
            types,
            extern_functions,
            functions,
        })
    }

    fn parse_use_decl(&mut self) -> Result<UseDecl, CompileError> {
        let use_span = self.expect(&TokenKind::Use, "`use`")?;
        let path = self.parse_path("module path", "module name")?;
        let path_span = path.span;

        let alias = if self.peek().kind == TokenKind::As {
            self.pos += 1;
            Some(self.expect_ident("alias name")?)
        } else {
            None
        };

        let end_span = alias.as_ref().map_or(path_span, |(_, span)| *span);
        Ok(UseDecl {
            path,
            alias,
            span: use_span.merge(end_span),
        })
    }

    fn parse_module_item(&mut self) -> Result<ParsedModuleItem, CompileError> {
        let mod_span = self.expect(&TokenKind::Mod, "`mod`")?;
        let (name, name_span) = self.expect_ident("module name")?;
        if self.peek().kind == TokenKind::Eq {
            self.pos += 1;
            let path = self.parse_path("module path", "module name")?;
            let span = mod_span.merge(path.span);
            return Ok(ParsedModuleItem::Alias(ModuleAliasDecl {
                name,
                name_span,
                path,
                span,
            }));
        }
        let params = if self.peek().kind == TokenKind::LParen {
            self.parse_type_params()?
        } else {
            Vec::new()
        };
        let contracts = self.parse_module_contracts()?;
        let open = self.expect(&TokenKind::LBrace, "`{`")?;
        self.enter_depth(open)?;
        let result = self.parse_module_body(mod_span, name, name_span, params, contracts);
        self.depth -= 1;
        result.map(ParsedModuleItem::Decl)
    }

    fn parse_type_params(&mut self) -> Result<Vec<TypeParam>, CompileError> {
        self.expect(&TokenKind::LParen, "`(`")?;
        let mut params = Vec::new();
        loop {
            let (name, name_span) = self.expect_ident("type parameter name")?;
            self.expect(&TokenKind::Colon, "`:`")?;
            let kind_span = match &self.peek().kind {
                TokenKind::Ident(ident) if ident == "Any" => {
                    let span = self.peek().span;
                    self.pos += 1;
                    span
                }
                _ => {
                    let token = self.peek();
                    return Err(CompileError::new(
                        format!("expected `Any`, found {}", describe_token(&token.kind)),
                        token.span,
                    ));
                }
            };
            params.push(TypeParam {
                name,
                name_span,
                span: name_span.merge(kind_span),
            });
            if self.peek().kind == TokenKind::Comma {
                self.pos += 1;
            } else {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`")?;
        Ok(params)
    }

    fn parse_module_contracts(&mut self) -> Result<Vec<ContractDecl>, CompileError> {
        let mut contracts = Vec::new();
        if self.peek().kind != TokenKind::Colon {
            return Ok(contracts);
        }
        self.pos += 1;
        loop {
            let at = self.expect(&TokenKind::At, "`@`")?;
            let (name, name_span) = self.expect_ident("contract name")?;
            let (type_args, end) = if self.peek().kind == TokenKind::LParen {
                self.parse_type_args()?
            } else {
                (Vec::new(), name_span)
            };
            contracts.push(ContractDecl {
                name,
                name_span,
                type_args,
                span: at.merge(end),
            });
            if self.peek().kind != TokenKind::Amp {
                return Ok(contracts);
            }
            self.pos += 1;
        }
    }

    fn parse_module_body(
        &mut self,
        mod_span: Span,
        name: String,
        name_span: Span,
        params: Vec<TypeParam>,
        contracts: Vec<ContractDecl>,
    ) -> Result<ModuleDecl, CompileError> {
        let mut uses = Vec::new();
        let mut module_aliases = Vec::new();
        let mut modules = Vec::new();
        let mut types = Vec::new();
        let mut extern_functions = Vec::new();
        let mut functions = Vec::new();
        while self.peek().kind != TokenKind::RBrace {
            match self.peek().kind {
                TokenKind::Use => uses.push(self.parse_use_decl()?),
                TokenKind::Mod => match self.parse_module_item()? {
                    ParsedModuleItem::Decl(decl) => modules.push(decl),
                    ParsedModuleItem::Alias(alias) => module_aliases.push(alias),
                },
                TokenKind::Type => types.push(self.parse_type_decl()?),
                TokenKind::Extern => extern_functions.push(self.parse_extern_function()?),
                TokenKind::Fn => functions.push(self.parse_function()?),
                TokenKind::Const => {
                    return Err(CompileError::new(
                        "`const` is only allowed on type fields",
                        self.peek().span,
                    ));
                }
                _ => {
                    let token = self.peek();
                    return Err(CompileError::new(
                        format!(
                            "expected `fn`, `extern`, `type`, `mod`, `use`, or `}}`, found {}",
                            describe_token(&token.kind)
                        ),
                        token.span,
                    ));
                }
            }
        }
        let close = self.expect(&TokenKind::RBrace, "`}`")?;
        Ok(ModuleDecl {
            name,
            name_span,
            params,
            contracts,
            uses,
            module_aliases,
            modules,
            types,
            extern_functions,
            functions,
            span: mod_span.merge(close),
        })
    }

    fn parse_type_decl(&mut self) -> Result<TypeDecl, CompileError> {
        let type_span = self.expect(&TokenKind::Type, "`type`")?;
        let (name, name_span) = self.expect_ident("type name")?;
        self.expect(&TokenKind::LBracket, "`[`")?;

        let mut fields = Vec::new();
        while self.peek().kind != TokenKind::RBracket {
            let const_span = if self.peek().kind == TokenKind::Const {
                Some(self.expect(&TokenKind::Const, "`const`")?)
            } else {
                None
            };
            if const_span.is_some() && self.peek().kind == TokenKind::Const {
                return Err(CompileError::new(
                    "duplicate `const` modifier on field",
                    self.peek().span,
                ));
            }
            let ref_span = if self.peek().kind == TokenKind::Ref {
                Some(self.expect(&TokenKind::Ref, "`ref`")?)
            } else {
                None
            };
            if ref_span.is_some() && self.peek().kind == TokenKind::Const {
                return Err(CompileError::new(
                    "write `const ref` instead of `ref const`",
                    self.peek().span,
                ));
            }
            let modifier_span = const_span.or(ref_span);
            let (field_name, ty, start_span) = if matches!(self.peek().kind, TokenKind::Ident(_))
                && self.peek_at(1).kind == TokenKind::Colon
            {
                let (field_name, field_name_span) = self.expect_ident("field name")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let ty = self.parse_type_name("field type")?;
                (
                    Some((field_name, field_name_span)),
                    ty,
                    modifier_span.unwrap_or(field_name_span),
                )
            } else {
                let ty = self.parse_type_name("field name or type")?;
                let start_span = modifier_span.unwrap_or(ty.span);
                (None, ty, start_span)
            };
            let field_span = start_span.merge(ty.span);
            fields.push(FieldDecl {
                is_const: const_span.is_some(),
                is_ref: ref_span.is_some(),
                name: field_name,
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
        let (group, group_span) = self.parse_param_group()?;
        let ParamGroup::Values(params) = group else {
            return Err(CompileError::new(
                "`extern fn` cannot have type parameters",
                group_span,
            ));
        };
        if self.peek().kind == TokenKind::LParen {
            return Err(CompileError::new(
                "`extern fn` must have a single runtime parameter group",
                self.peek().span,
            ));
        }
        let return_type = self.parse_optional_return_type()?;
        if self.peek().kind == TokenKind::LBrace {
            return Err(CompileError::new(
                "extern function cannot have a body",
                self.peek().span,
            ));
        }
        let end_span = return_type.as_ref().map_or(group_span, |ret| ret.span);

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
        let at_span = if self.peek().kind == TokenKind::At {
            let span = self.peek().span;
            self.pos += 1;
            Some(span)
        } else {
            None
        };
        let expected = if at_span.is_some() {
            "contract function name"
        } else {
            "function name"
        };
        let (name, ident_span) = self.expect_ident(expected)?;
        let name_span = at_span.map_or(ident_span, |at| at.merge(ident_span));
        let mut param_groups = vec![self.parse_param_group()?.0];
        while self.peek().kind == TokenKind::LParen {
            param_groups.push(self.parse_param_group()?.0);
        }
        let return_type = self.parse_optional_return_type()?;
        let body = self.parse_block()?;

        Ok(Function {
            name,
            is_contract: at_span.is_some(),
            name_span,
            param_groups,
            return_type,
            body,
        })
    }

    fn parse_optional_return_type(&mut self) -> Result<Option<ReturnType>, CompileError> {
        if self.peek().kind != TokenKind::Colon {
            return Ok(None);
        }
        self.pos += 1;
        if self.peek().kind == TokenKind::Const {
            return Err(CompileError::new(
                "`const` is only allowed on type fields",
                self.peek().span,
            ));
        }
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

    fn parse_param_group(&mut self) -> Result<(ParamGroup, Span), CompileError> {
        let open = self.expect(&TokenKind::LParen, "`(`")?;
        let mut values = Vec::new();
        let mut types = Vec::new();

        if self.peek().kind != TokenKind::RParen {
            loop {
                if self.peek().kind == TokenKind::Const {
                    return Err(CompileError::new(
                        "`const` is only allowed on type fields",
                        self.peek().span,
                    ));
                }
                let ref_span = if self.peek().kind == TokenKind::Ref {
                    Some(self.expect(&TokenKind::Ref, "`ref`")?)
                } else {
                    None
                };
                let (name, name_span) = self.expect_ident("parameter name")?;
                self.expect(&TokenKind::Colon, "`:`")?;
                let is_type = self.peek().kind == TokenKind::Type;
                if (is_type && !values.is_empty()) || (!is_type && !types.is_empty()) {
                    return Err(CompileError::new(
                        "cannot mix compile-time and runtime parameters in the same group",
                        name_span,
                    ));
                }
                if is_type {
                    if let Some(span) = ref_span {
                        return Err(CompileError::new("type parameters cannot be `ref`", span));
                    }
                    let kind_span = self.expect(&TokenKind::Type, "`type`")?;
                    types.push(TypeParam {
                        name,
                        name_span,
                        span: name_span.merge(kind_span),
                    });
                } else {
                    let ty = self.parse_type_name("parameter type")?;
                    let span = ref_span.unwrap_or(name_span).merge(ty.span);
                    values.push(Param {
                        is_ref: ref_span.is_some(),
                        name,
                        name_span,
                        ty,
                        span,
                    });
                }

                if self.peek().kind == TokenKind::Comma {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        let close = self.expect(&TokenKind::RParen, "`)`")?;
        let group = if types.is_empty() {
            ParamGroup::Values(values)
        } else {
            ParamGroup::Types(types)
        };
        Ok((group, open.merge(close)))
    }

    pub(super) fn parse_type_name(&mut self, expected: &str) -> Result<TypeName, CompileError> {
        if self.peek().kind == TokenKind::LBracket {
            let open = self.expect(&TokenKind::LBracket, "`[`")?;
            let close = self.expect(&TokenKind::RBracket, "`]`")?;
            return Ok(TypeName {
                kind: TypeNameKind::Unit,
                span: open.merge(close),
            });
        }
        let path = self.parse_path(expected, "type or module name")?;
        let span = path.span;
        Ok(TypeName {
            kind: TypeNameKind::Path(path),
            span,
        })
    }

    fn parse_path(
        &mut self,
        first_expected: &str,
        seg_expected: &str,
    ) -> Result<Path, CompileError> {
        let first = self.parse_path_segment(first_expected)?;
        let mut segments = vec![first];
        while self.peek().kind == TokenKind::Dot {
            self.pos += 1;
            segments.push(self.parse_path_segment(seg_expected)?);
        }
        let span = segments[0].span.merge(segments.last().unwrap().span);
        Ok(Path { segments, span })
    }

    fn parse_path_segment(&mut self, expected: &str) -> Result<PathSegment, CompileError> {
        let (name, name_span) = self.expect_ident(expected)?;
        if self.peek().kind == TokenKind::LParen && !self.peek().newline_before {
            let (type_args, close) = self.parse_type_args()?;
            Ok(PathSegment {
                name,
                type_args,
                span: name_span.merge(close),
            })
        } else {
            Ok(PathSegment {
                name,
                type_args: Vec::new(),
                span: name_span,
            })
        }
    }

    fn parse_type_args(&mut self) -> Result<(Vec<TypeName>, Span), CompileError> {
        let open = self.expect(&TokenKind::LParen, "`(`")?;
        self.enter_depth(open)?;
        let result = self.parse_type_args_inner();
        self.depth -= 1;
        result
    }

    fn parse_type_args_inner(&mut self) -> Result<(Vec<TypeName>, Span), CompileError> {
        let mut args = Vec::new();
        loop {
            args.push(self.parse_type_name("type")?);
            if self.peek().kind == TokenKind::Comma {
                self.pos += 1;
            } else {
                break;
            }
        }
        let close = self.expect(&TokenKind::RParen, "`)`")?;
        Ok((args, close))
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
        TokenKind::Mod => "`mod`".to_string(),
        TokenKind::Use => "`use`".to_string(),
        TokenKind::As => "`as`".to_string(),
        TokenKind::Extern => "`extern`".to_string(),
        TokenKind::Fn => "`fn`".to_string(),
        TokenKind::Type => "`type`".to_string(),
        TokenKind::Let => "`let`".to_string(),
        TokenKind::Const => "`const`".to_string(),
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
        TokenKind::At => "`@`".to_string(),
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
        TokenKind::Amp => "`&`".to_string(),
        TokenKind::AndAnd => "`&&`".to_string(),
        TokenKind::OrOr => "`||`".to_string(),
        TokenKind::Eof => "end of file".to_string(),
    }
}
