use crate::diag::{CompileError, Span};
use crate::sema::place::{PlaceOrTemp, place_to_expr};
use crate::sema::scope::FunctionScope;
use crate::sema::typed::{
    TypedBinaryOp, TypedExpr, TypedExprKind, TypedLogicalOp, TypedPlaceKind, TypedPtrOp,
    TypedUnaryOp,
};
use crate::sema::{Checker, DeclItem, FuncSig, FunctionItem, ModuleId};
use crate::syntax::ast::{
    ArgGroup, BinaryOp, Block, Expr, ExprKind, FieldKey, Path, PathSegment, UnaryOp,
};
use crate::syntax::parser::expr_to_path;
use crate::types::{Callee, Type, TypeId};

impl Checker<'_> {
    pub(super) fn check_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        if let Some(expected_ref) = expected
            && self.types.as_ref(expected_ref).is_some()
        {
            return self.check_ref_expr(fn_scope, expr, expected_ref, reachable);
        }

        match &expr.kind {
            ExprKind::IntLit(value) => self.check_int_literal(*value, false, expected, expr.span),
            ExprKind::FloatLit(text) => self.check_float_literal(text, false, expected, expr.span),
            ExprKind::CharLit(value) => Ok(TypedExpr {
                kind: TypedExprKind::CharLit(*value as u32),
                ty: TypeId::CHR,
            }),
            ExprKind::StrLit(value) => {
                let target_ty = expected.ok_or_else(|| {
                    CompileError::new("cannot infer type for string literal", expr.span)
                })?;
                let from_callee = self
                    .type_contracts
                    .get(&target_ty)
                    .and_then(|c| c.str_literal)
                    .ok_or_else(|| {
                        CompileError::new(
                            format!(
                                "type `{}` cannot be constructed from a string literal",
                                self.types.display(target_ty)
                            ),
                            expr.span,
                        )
                    })?;
                Ok(TypedExpr {
                    kind: TypedExprKind::StrLit {
                        value: value.clone(),
                        from_callee,
                    },
                    ty: target_ty,
                })
            }
            ExprKind::BoolLit(value) => Ok(TypedExpr {
                kind: TypedExprKind::BoolLit(*value),
                ty: TypeId::BLN,
            }),
            ExprKind::UnitLit => {
                if let Some(ty) = expected
                    && ty != TypeId::UNIT
                    && let Some((elem_ty, from_callee)) =
                        self.type_contracts.get(&ty).and_then(|c| c.sequence)
                {
                    return Ok(TypedExpr {
                        kind: TypedExprKind::ListLit {
                            elem_ty,
                            elements: Vec::new(),
                            from_callee,
                        },
                        ty,
                    });
                }
                Ok(TypedExpr {
                    kind: TypedExprKind::UnitLit,
                    ty: TypeId::UNIT,
                })
            }
            ExprKind::ListLit(elements) => {
                let target_ty = expected.ok_or_else(|| {
                    CompileError::new("cannot infer type for list literal", expr.span)
                })?;
                self.check_list_literal(fn_scope, target_ty, elements, expr.span, reachable)
            }
            ExprKind::NullLit => match expected {
                Some(adr_ty) if self.types.as_adr(adr_ty).is_some() => Ok(TypedExpr {
                    kind: TypedExprKind::NullLit,
                    ty: adr_ty,
                }),
                Some(other) => Err(CompileError::new(
                    format!("expected `{}`, found `null`", self.types.display(other)),
                    expr.span,
                )),
                None => Err(CompileError::new("cannot infer type of `null`", expr.span)),
            },
            ExprKind::Ident(name) => {
                let (id, ty) = self.resolve_local_or_module_err(fn_scope, name, expr.span)?;
                let local_expr = TypedExpr {
                    kind: TypedExprKind::Local(id),
                    ty,
                };
                if let Some(inner) = self.types.as_ref(ty) {
                    Ok(TypedExpr {
                        kind: TypedExprKind::Deref(Box::new(local_expr)),
                        ty: inner,
                    })
                } else {
                    Ok(local_expr)
                }
            }
            ExprKind::Builtin {
                name,
                name_span,
                args,
            } => self.check_builtin_expr(fn_scope, name, *name_span, args, expr.span, reachable),
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => {
                let call_expr = self.check_invocation(fn_scope, expr, reachable)?;
                if let Some(inner) = self.types.as_ref(call_expr.ty) {
                    Ok(TypedExpr {
                        kind: TypedExprKind::Deref(Box::new(call_expr)),
                        ty: inner,
                    })
                } else {
                    Ok(call_expr)
                }
            }
            ExprKind::StructLit { path, args } => {
                self.check_struct_lit_expr(fn_scope, path, args, expr.span, reachable)
            }
            ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => Ok(self
                .check_place_or_temp(fn_scope, expr, reachable)?
                .into_expr()),
            ExprKind::Unary { op, operand } => {
                self.check_unary_expr(fn_scope, *op, operand, expr.span, expected, reachable)
            }
            ExprKind::Binary { op, lhs, rhs } => {
                self.check_binary_expr(fn_scope, *op, lhs, rhs, expected, reachable)
            }
            ExprKind::Grouping(inner) => self.check_expr(fn_scope, inner, expected, reachable),
            ExprKind::Block(block) => {
                let typed_block = self.check_block(fn_scope, block, expected, reachable)?;
                let ty = typed_block.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Block(typed_block),
                    ty,
                })
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => self.check_if_expr(
                fn_scope,
                condition,
                then_branch,
                else_branch.as_deref(),
                expected,
                reachable,
            ),
        }
    }

    fn owned_function(&self, ty: TypeId, name: &str) -> Option<(ModuleId, FunctionItem)> {
        let &module = self.type_owner.get(&ty)?;
        match self.modules[module.index()].items.get(name) {
            Some(&DeclItem::Func(callee)) => Some((module, callee)),
            _ => None,
        }
    }

    fn check_list_literal(
        &mut self,
        fn_scope: &mut FunctionScope,
        target_ty: TypeId,
        elements: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let (elem_ty, from_callee) = self
            .type_contracts
            .get(&target_ty)
            .and_then(|c| c.sequence)
            .ok_or_else(|| {
                CompileError::new(
                    format!(
                        "type `{}` cannot be constructed from a list literal",
                        self.types.display(target_ty)
                    ),
                    span,
                )
            })?;
        let mut typed_elements = Vec::with_capacity(elements.len());
        let diverges = self.check_value_args_into(
            fn_scope,
            elements,
            |_, _| elem_ty,
            reachable,
            &mut typed_elements,
        )?;
        Ok(TypedExpr {
            kind: TypedExprKind::ListLit {
                elem_ty,
                elements: typed_elements,
                from_callee,
            },
            ty: if diverges { TypeId::NEVER } else { target_ty },
        })
    }

    fn check_struct_lit_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        path: &Path,
        args: &[Expr],
        expr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let first = &path.segments[0];
        if fn_scope.lookup_local(&first.name).is_some() {
            return if path.segments.len() == 1 {
                Err(CompileError::new(
                    format!(
                        "cannot construct local variable `{}` with `[...]`",
                        first.name
                    ),
                    first.span,
                ))
            } else {
                Err(CompileError::new(
                    format!("`{}` is a local variable, not a module", first.name),
                    first.span,
                ))
            };
        }

        if path.segments.len() == 1 && self.types.lookup_primitive(&first.name).is_some() {
            return Err(CompileError::new(
                format!(
                    "cannot construct primitive type `{}` with `[...]`",
                    first.name
                ),
                first.span,
            ));
        }
        let item = self.resolve_type_path_item(fn_scope.scope, path)?;
        let cannot_construct = |kind: &str| {
            CompileError::new(
                format!(
                    "cannot construct {kind} `{}` with `[...]`",
                    path.display_name()
                ),
                path.span,
            )
        };
        let struct_ty = match item {
            DeclItem::Type(id) => id,
            DeclItem::Module(module) => self
                .module_type(fn_scope.scope, module, path.span)?
                .ok_or_else(|| cannot_construct("module"))?,
            DeclItem::ParamModule(_) => return Err(cannot_construct("module")),
            DeclItem::Func(_) => return Err(cannot_construct("function")),
        };

        let Some(st) = self.types.get(struct_ty).as_struct() else {
            return Err(CompileError::new(
                format!(
                    "cannot construct primitive type `{}` with `[...]`",
                    self.types.display(struct_ty)
                ),
                path.span,
            ));
        };
        self.check_construction_access(fn_scope.scope, struct_ty, st, path.span)?;
        let field_count = st.fields.len();

        if args.len() != field_count {
            return Err(CompileError::new(
                format!(
                    "type `{}` expects {} field(s), got {}",
                    self.types.display(struct_ty),
                    field_count,
                    args.len()
                ),
                expr_span,
            ));
        }

        let mut typed_fields = Vec::with_capacity(args.len());
        let mut arg_diverges = false;
        for (idx, arg) in args.iter().enumerate() {
            let expected_ty = self
                .types
                .get(struct_ty)
                .as_struct()
                .expect("registered struct type")
                .fields[idx]
                .ty;
            let typed_arg =
                self.check_expr(fn_scope, arg, Some(expected_ty), reachable && !arg_diverges)?;
            self.expect_type(typed_arg.ty, expected_ty, arg.span)?;
            if typed_arg.ty == TypeId::NEVER {
                arg_diverges = true;
            }
            typed_fields.push(typed_arg);
        }

        let ty = if arg_diverges {
            TypeId::NEVER
        } else {
            struct_ty
        };
        Ok(TypedExpr {
            kind: TypedExprKind::StructLit {
                ty: struct_ty,
                fields: typed_fields,
            },
            ty,
        })
    }

    pub(super) fn expect_integer(&self, ty: TypeId, span: Span) -> Result<(), CompileError> {
        if ty == TypeId::NEVER || self.types.get(ty).is_int() {
            Ok(())
        } else {
            Err(CompileError::new(
                format!("expected integer type, found `{}`", self.types.display(ty)),
                span,
            ))
        }
    }

    fn check_unary_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        op: UnaryOp,
        operand: &Expr,
        expr_span: Span,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match op {
            UnaryOp::Neg => {
                if let ExprKind::IntLit(value) = operand.kind {
                    return self.check_int_literal(value, true, expected, expr_span);
                }
                if let ExprKind::FloatLit(ref text) = operand.kind {
                    return self.check_float_literal(text, true, expected, expr_span);
                }
                let typed_operand = self.check_expr(fn_scope, operand, expected, reachable)?;
                if typed_operand.ty == TypeId::NEVER {
                    return Ok(typed_operand);
                }
                let op_ty = self.types.get(typed_operand.ty);
                if op_ty.is_unsigned_int() {
                    return Err(CompileError::new(
                        format!(
                            "cannot apply unary `-` to unsigned type `{}`",
                            self.types.display(typed_operand.ty)
                        ),
                        expr_span,
                    ));
                }
                if !op_ty.is_signed_int() && !op_ty.is_float() {
                    return Err(CompileError::new(
                        format!(
                            "expected signed numeric type, found `{}`",
                            self.types.display(typed_operand.ty)
                        ),
                        operand.span,
                    ));
                }
                let ty = typed_operand.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Unary {
                        op: TypedUnaryOp::Neg,
                        operand: Box::new(typed_operand),
                    },
                    ty,
                })
            }
            UnaryOp::Pos => {
                let typed_operand = self.check_expr(fn_scope, operand, expected, reachable)?;
                if typed_operand.ty == TypeId::NEVER {
                    return Ok(typed_operand);
                }
                let op_ty = self.types.get(typed_operand.ty);
                if !op_ty.is_numeric() {
                    return Err(CompileError::new(
                        format!(
                            "expected numeric type, found `{}`",
                            self.types.display(typed_operand.ty)
                        ),
                        operand.span,
                    ));
                }
                Ok(typed_operand)
            }
            UnaryOp::BitNot => {
                let hint = expected.filter(|id| self.types.get(*id).is_int());
                let typed_operand = self.check_expr(fn_scope, operand, hint, reachable)?;
                let ty = typed_operand.ty;
                self.expect_integer(ty, operand.span)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Unary {
                        op: TypedUnaryOp::BitNot,
                        operand: Box::new(typed_operand),
                    },
                    ty,
                })
            }
            UnaryOp::Not => {
                let typed_operand =
                    self.check_expr(fn_scope, operand, Some(TypeId::BLN), reachable)?;
                self.expect_type(typed_operand.ty, TypeId::BLN, operand.span)?;
                let ty = if typed_operand.ty == TypeId::NEVER {
                    TypeId::NEVER
                } else {
                    TypeId::BLN
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Unary {
                        op: TypedUnaryOp::Not,
                        operand: Box::new(typed_operand),
                    },
                    ty,
                })
            }
        }
    }

    fn check_binary_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        op: BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match op {
            BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem => {
                let numeric_hint = expected.filter(|id| self.types.get(*id).is_numeric());
                if matches!(op, BinaryOp::Add | BinaryOp::Sub) && !fn_scope.is_untyped_numeric(lhs)
                {
                    let typed_lhs = self.check_expr(fn_scope, lhs, numeric_hint, reachable)?;
                    if let Some(inner) = self.types.as_adr(typed_lhs.ty) {
                        let typed_rhs =
                            self.check_expr(fn_scope, rhs, Some(TypeId::LNG), reachable)?;
                        let diverges = typed_rhs.ty == TypeId::NEVER;
                        if !diverges && !self.types.get(typed_rhs.ty).is_int() {
                            return Err(CompileError::new(
                                format!(
                                    "address arithmetic requires integer offset, found `{}`",
                                    self.types.display(typed_rhs.ty)
                                ),
                                rhs.span,
                            ));
                        }
                        let elem_size = self.types.get(inner).size();
                        let ptr_op = if op == BinaryOp::Add {
                            TypedPtrOp::Add
                        } else {
                            TypedPtrOp::Sub
                        };
                        let ty = if diverges {
                            TypeId::NEVER
                        } else {
                            typed_lhs.ty
                        };
                        return Ok(TypedExpr {
                            kind: TypedExprKind::PtrArith {
                                op: ptr_op,
                                base: Box::new(typed_lhs),
                                offset: Box::new(typed_rhs),
                                elem_size,
                            },
                            ty,
                        });
                    }
                    let lhs_hint = if typed_lhs.ty != TypeId::NEVER {
                        Some(typed_lhs.ty)
                    } else {
                        numeric_hint
                    };
                    let typed_rhs = self.check_expr(
                        fn_scope,
                        rhs,
                        lhs_hint,
                        reachable && typed_lhs.ty != TypeId::NEVER,
                    )?;
                    return self.finish_arith_binary(op, lhs.span, rhs.span, typed_lhs, typed_rhs);
                }
                let (typed_lhs, typed_rhs) =
                    self.check_binary_pair(fn_scope, lhs, rhs, numeric_hint, reachable)?;
                self.finish_arith_binary(op, lhs.span, rhs.span, typed_lhs, typed_rhs)
            }
            BinaryOp::Bitwise(bitwise) => {
                let hint = expected.filter(|id| self.types.get(*id).is_int());
                let (left, right) = if bitwise.is_shift() {
                    // The width comes only from the left operand. The count has
                    // its own integer type, without coercion to that width.
                    let left = self.check_expr(fn_scope, lhs, hint, reachable)?;
                    let right = self.check_expr(
                        fn_scope,
                        rhs,
                        None,
                        reachable && left.ty != TypeId::NEVER,
                    )?;
                    (left, right)
                } else {
                    self.check_binary_pair(fn_scope, lhs, rhs, hint, reachable)?
                };
                self.expect_integer(left.ty, lhs.span)?;
                self.expect_integer(right.ty, rhs.span)?;
                let ty = if left.ty == TypeId::NEVER || right.ty == TypeId::NEVER {
                    TypeId::NEVER
                } else {
                    if !bitwise.is_shift() {
                        self.expect_type(right.ty, left.ty, rhs.span)?;
                    }
                    left.ty
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Binary {
                        op: TypedBinaryOp::Bitwise(bitwise),
                        lhs: Box::new(left),
                        rhs: Box::new(right),
                    },
                    ty,
                })
            }
            BinaryOp::Eq
            | BinaryOp::Ne
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge => self.check_comparison(fn_scope, op, lhs, rhs, reachable),
            BinaryOp::And | BinaryOp::Or => {
                let typed_lhs = self.check_expr(fn_scope, lhs, Some(TypeId::BLN), reachable)?;
                let lhs_diverges = typed_lhs.ty == TypeId::NEVER;
                let typed_rhs =
                    self.check_expr(fn_scope, rhs, Some(TypeId::BLN), reachable && !lhs_diverges)?;
                self.expect_type(typed_lhs.ty, TypeId::BLN, lhs.span)?;
                self.expect_type(typed_rhs.ty, TypeId::BLN, rhs.span)?;
                let typed_op = match op {
                    BinaryOp::And => TypedLogicalOp::And,
                    BinaryOp::Or => TypedLogicalOp::Or,
                    _ => unreachable!(),
                };
                let ty = if lhs_diverges {
                    TypeId::NEVER
                } else {
                    TypeId::BLN
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::Logical {
                        op: typed_op,
                        lhs: Box::new(typed_lhs),
                        rhs: Box::new(typed_rhs),
                    },
                    ty,
                })
            }
        }
    }

    fn check_comparison(
        &mut self,
        fn_scope: &mut FunctionScope,
        op: BinaryOp,
        lhs: &Expr,
        rhs: &Expr,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let (typed_lhs, typed_rhs) =
            if is_contextual_literal(fn_scope, lhs) && !is_contextual_literal(fn_scope, rhs) {
                self.check_pair_rhs_first(fn_scope, lhs, rhs, reachable, |_| true)?
            } else {
                let left = self.check_expr(fn_scope, lhs, None, reachable)?;
                let hint = (left.ty != TypeId::NEVER).then_some(left.ty);
                let right = self.check_expr(fn_scope, rhs, hint, reachable && hint.is_some())?;
                (left, right)
            };

        let equality = matches!(op, BinaryOp::Eq | BinaryOp::Ne);
        let contract_for = |ty| {
            self.type_contracts
                .get(&ty)
                .and_then(|c| if equality { c.eq } else { c.ord })
        };
        let check_operand = |ty, span| {
            let kind = self.types.get(ty);
            let builtin = if equality {
                !matches!(kind, Type::Unit | Type::Struct(_))
            } else {
                kind.is_numeric() || ty == TypeId::CHR || self.types.as_adr(ty).is_some()
            };
            if ty == TypeId::NEVER || builtin || contract_for(ty).is_some() {
                Ok(())
            } else {
                let verb = if equality { "compare" } else { "order" };
                Err(CompileError::new(
                    format!("cannot {verb} values of type `{}`", self.types.display(ty)),
                    span,
                ))
            }
        };
        check_operand(typed_lhs.ty, lhs.span)?;
        if equality || typed_lhs.ty == TypeId::NEVER {
            check_operand(typed_rhs.ty, rhs.span)?;
        }

        let diverges = typed_lhs.ty == TypeId::NEVER || typed_rhs.ty == TypeId::NEVER;
        if !diverges {
            self.expect_type(typed_rhs.ty, typed_lhs.ty, rhs.span)?;
        }
        let ty = if diverges { TypeId::NEVER } else { TypeId::BLN };
        let operand_ty = if typed_lhs.ty == TypeId::NEVER {
            typed_rhs.ty
        } else {
            typed_lhs.ty
        };
        let (left, right) = if let Some(callee) = contract_for(operand_ty) {
            let call = TypedExpr {
                kind: TypedExprKind::Call {
                    callee,
                    args: vec![typed_lhs, typed_rhs],
                },
                ty: if diverges {
                    TypeId::NEVER
                } else {
                    self.callee_sig(callee).return_type
                },
            };
            match op {
                BinaryOp::Eq => return Ok(call),
                BinaryOp::Ne => {
                    return Ok(TypedExpr {
                        kind: TypedExprKind::Unary {
                            op: TypedUnaryOp::Not,
                            operand: Box::new(call),
                        },
                        ty,
                    });
                }
                _ => (
                    call,
                    TypedExpr {
                        kind: TypedExprKind::IntLit(0),
                        ty: TypeId::INT,
                    },
                ),
            }
        } else {
            (typed_lhs, typed_rhs)
        };
        let op = match op {
            BinaryOp::Eq => TypedBinaryOp::Eq,
            BinaryOp::Ne => TypedBinaryOp::Ne,
            BinaryOp::Lt => TypedBinaryOp::Lt,
            BinaryOp::Le => TypedBinaryOp::Le,
            BinaryOp::Gt => TypedBinaryOp::Gt,
            BinaryOp::Ge => TypedBinaryOp::Ge,
            _ => unreachable!("not a comparison"),
        };
        Ok(TypedExpr {
            kind: TypedExprKind::Binary {
                op,
                lhs: Box::new(left),
                rhs: Box::new(right),
            },
            ty,
        })
    }

    fn check_if_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        condition: &Expr,
        then_branch: &Block,
        else_branch: Option<&Expr>,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let typed_cond = self.check_expr(fn_scope, condition, Some(TypeId::BLN), reachable)?;
        self.expect_type(typed_cond.ty, TypeId::BLN, condition.span)?;
        let cond_diverges = typed_cond.ty == TypeId::NEVER;
        let branch_reachable = reachable && !cond_diverges;
        match else_branch {
            Some(else_expr) if if_chain_has_no_final_else(else_expr) => {
                let typed_then =
                    self.check_discarded_block(fn_scope, then_branch, branch_reachable)?;
                let typed_else =
                    self.check_discarded_expr(fn_scope, else_expr, branch_reachable)?;
                let ty = if cond_diverges {
                    TypeId::NEVER
                } else {
                    TypeId::UNIT
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::If {
                        condition: Box::new(typed_cond),
                        then_branch: typed_then,
                        else_branch: Some(Box::new(typed_else)),
                    },
                    ty,
                })
            }
            Some(else_expr) => {
                let (typed_then, typed_else) = if expected.is_some() {
                    let t = self.check_block(fn_scope, then_branch, expected, branch_reachable)?;
                    let e = self.check_expr(fn_scope, else_expr, expected, branch_reachable)?;
                    (t, e)
                } else if (fn_scope.block_tail_is_untyped_numeric(then_branch)
                    && !fn_scope.is_untyped_numeric(else_expr))
                    || (block_tail_is_null(then_branch) && !is_null_expr(else_expr))
                {
                    let e = self.check_expr(fn_scope, else_expr, None, branch_reachable)?;
                    let hint = (e.ty != TypeId::NEVER).then_some(e.ty);
                    let t = self.check_block(fn_scope, then_branch, hint, branch_reachable)?;
                    (t, e)
                } else {
                    let t = self.check_block(fn_scope, then_branch, None, branch_reachable)?;
                    let hint = (t.ty != TypeId::NEVER).then_some(t.ty);
                    let e = self.check_expr(fn_scope, else_expr, hint, branch_reachable)?;
                    (t, e)
                };
                let ty = if typed_then.ty == TypeId::NEVER {
                    typed_else.ty
                } else if typed_else.ty == TypeId::NEVER {
                    typed_then.ty
                } else {
                    self.expect_type(typed_else.ty, typed_then.ty, else_expr.span)?;
                    typed_then.ty
                };
                let ty = if cond_diverges { TypeId::NEVER } else { ty };
                Ok(TypedExpr {
                    kind: TypedExprKind::If {
                        condition: Box::new(typed_cond),
                        then_branch: typed_then,
                        else_branch: Some(Box::new(typed_else)),
                    },
                    ty,
                })
            }
            None => {
                let typed_then =
                    self.check_discarded_block(fn_scope, then_branch, branch_reachable)?;
                let ty = if cond_diverges {
                    TypeId::NEVER
                } else {
                    TypeId::UNIT
                };
                Ok(TypedExpr {
                    kind: TypedExprKind::If {
                        condition: Box::new(typed_cond),
                        then_branch: typed_then,
                        else_branch: None,
                    },
                    ty,
                })
            }
        }
    }

    fn check_binary_pair(
        &mut self,
        fn_scope: &mut FunctionScope,
        lhs: &Expr,
        rhs: &Expr,
        hint: Option<TypeId>,
        reachable: bool,
    ) -> Result<(TypedExpr, TypedExpr), CompileError> {
        if hint.is_none() && fn_scope.is_untyped_numeric(lhs) && !fn_scope.is_untyped_numeric(rhs) {
            self.check_pair_rhs_first(fn_scope, lhs, rhs, reachable, |_| true)
        } else {
            let typed_lhs = self.check_expr(fn_scope, lhs, hint, reachable)?;
            let lhs_hint = if typed_lhs.ty != TypeId::NEVER {
                Some(typed_lhs.ty)
            } else {
                hint
            };
            let typed_rhs = self.check_expr(
                fn_scope,
                rhs,
                lhs_hint,
                reachable && typed_lhs.ty != TypeId::NEVER,
            )?;
            Ok((typed_lhs, typed_rhs))
        }
    }

    pub(super) fn check_pair_rhs_first(
        &mut self,
        fn_scope: &mut FunctionScope,
        lhs: &Expr,
        rhs: &Expr,
        reachable: bool,
        use_hint: impl FnOnce(&Type) -> bool,
    ) -> Result<(TypedExpr, TypedExpr), CompileError> {
        // The RHS can supply a type hint, but it runs only if the LHS completes.
        // Isolate its contribution to the enclosing loop's reachable breaks.
        let broke_before = fn_scope.loop_breaks.last().copied();
        let right = self.check_expr(fn_scope, rhs, None, reachable);
        let broke_on_right = fn_scope.loop_breaks.last().copied();
        if let Some((broke, before)) = fn_scope.loop_breaks.last_mut().zip(broke_before) {
            *broke = before;
        }
        let right = right?;
        let hint =
            (right.ty != TypeId::NEVER && use_hint(self.types.get(right.ty))).then_some(right.ty);
        let left = self.check_expr(fn_scope, lhs, hint, reachable)?;
        if left.ty != TypeId::NEVER
            && let Some((broke, right_broke)) = fn_scope.loop_breaks.last_mut().zip(broke_on_right)
        {
            *broke |= right_broke;
        }
        Ok((left, right))
    }

    fn check_int_literal(
        &self,
        value: u64,
        negated: bool,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<TypedExpr, CompileError> {
        let target_ty = match expected {
            Some(id) if self.types.get(id).is_int() => id,
            _ => TypeId::INT,
        };
        let target_type = self.types.get(target_ty);
        if negated && target_type.is_unsigned_int() {
            return Err(CompileError::new(
                format!("cannot apply unary `-` to unsigned type `{target_type}`"),
                span,
            ));
        }
        let signed_val: i128 = if negated {
            -i128::from(value)
        } else {
            i128::from(value)
        };
        let (min, max) = target_type.int_bounds().expect("integer type has bounds");
        if signed_val < min || signed_val > max {
            return Err(CompileError::new(
                format!("integer literal `{signed_val}` out of range for `{target_type}`"),
                span,
            ));
        }
        Ok(TypedExpr {
            kind: TypedExprKind::IntLit(signed_val),
            ty: target_ty,
        })
    }

    fn check_float_literal(
        &self,
        text: &str,
        negated: bool,
        expected: Option<TypeId>,
        span: Span,
    ) -> Result<TypedExpr, CompileError> {
        let target_ty = match expected {
            Some(id) if self.types.get(id).is_float() => id,
            _ => TypeId::DBL,
        };
        let target_type = self.types.get(target_ty);
        let full = if negated {
            format!("-{text}")
        } else {
            text.to_string()
        };
        let bits = match target_ty {
            TypeId::FLT => {
                let v = full.parse::<f32>().map_err(|_| {
                    CompileError::new(
                        format!("invalid float literal `{full}` for `{target_type}`"),
                        span,
                    )
                })?;
                if !v.is_finite() {
                    return Err(CompileError::new(
                        format!("float literal `{full}` out of range for `{target_type}`"),
                        span,
                    ));
                }
                u64::from(v.to_bits())
            }
            TypeId::DBL => {
                let v = full.parse::<f64>().map_err(|_| {
                    CompileError::new(
                        format!("invalid float literal `{full}` for `{target_type}`"),
                        span,
                    )
                })?;
                if !v.is_finite() {
                    return Err(CompileError::new(
                        format!("float literal `{full}` out of range for `{target_type}`"),
                        span,
                    ));
                }
                v.to_bits()
            }
            _ => unreachable!(),
        };
        Ok(TypedExpr {
            kind: TypedExprKind::FloatLit(bits),
            ty: target_ty,
        })
    }

    fn finish_arith_binary(
        &self,
        op: BinaryOp,
        lhs_span: Span,
        rhs_span: Span,
        typed_lhs: TypedExpr,
        typed_rhs: TypedExpr,
    ) -> Result<TypedExpr, CompileError> {
        let ty = if typed_lhs.ty != TypeId::NEVER && typed_rhs.ty != TypeId::NEVER {
            let lhs_type = self.types.get(typed_lhs.ty);
            if op == BinaryOp::Rem {
                if !lhs_type.is_int() {
                    return Err(CompileError::new(
                        format!(
                            "operator `%` requires integer type, found `{}`",
                            self.types.display(typed_lhs.ty)
                        ),
                        lhs_span,
                    ));
                }
            } else if !lhs_type.is_numeric() {
                return Err(CompileError::new(
                    format!(
                        "expected numeric type, found `{}`",
                        self.types.display(typed_lhs.ty)
                    ),
                    lhs_span,
                ));
            }
            self.expect_type(typed_rhs.ty, typed_lhs.ty, rhs_span)?;
            typed_lhs.ty
        } else {
            for (side_ty, side_span) in [(typed_lhs.ty, lhs_span), (typed_rhs.ty, rhs_span)] {
                if side_ty != TypeId::NEVER {
                    let side_type = self.types.get(side_ty);
                    if op == BinaryOp::Rem {
                        if !side_type.is_int() {
                            return Err(CompileError::new(
                                format!(
                                    "operator `%` requires integer type, found `{}`",
                                    self.types.display(side_ty)
                                ),
                                side_span,
                            ));
                        }
                    } else if !side_type.is_numeric() {
                        return Err(CompileError::new(
                            format!(
                                "expected numeric type, found `{}`",
                                self.types.display(side_ty)
                            ),
                            side_span,
                        ));
                    }
                }
            }
            TypeId::NEVER
        };
        let typed_op = match op {
            BinaryOp::Add => TypedBinaryOp::Add,
            BinaryOp::Sub => TypedBinaryOp::Sub,
            BinaryOp::Mul => TypedBinaryOp::Mul,
            BinaryOp::Div => TypedBinaryOp::Div,
            BinaryOp::Rem => TypedBinaryOp::Rem,
            _ => unreachable!(),
        };
        Ok(TypedExpr {
            kind: TypedExprKind::Binary {
                op: typed_op,
                lhs: Box::new(typed_lhs),
                rhs: Box::new(typed_rhs),
            },
            ty,
        })
    }

    pub(super) fn check_invocation(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let (receiver, method, method_span, groups) = match &expr.kind {
            ExprKind::Call { callee, groups } => {
                return self.check_call_raw(fn_scope, callee, groups, reachable);
            }
            ExprKind::MethodCall {
                receiver,
                method,
                method_span,
                groups,
            } => (receiver, method, *method_span, groups),
            _ => unreachable!("not an invocation"),
        };

        if self.is_namespace_expr(fn_scope, receiver)? {
            let callee = dotted_callee_path(receiver, method, method_span)?;
            return self.check_call_raw(fn_scope, &callee, groups, reachable);
        }

        let typed_recv = self.check_place_or_temp(fn_scope, receiver, reachable)?;
        let recv_ty = match typed_recv {
            PlaceOrTemp::Place(ref checked) => checked.place.ty,
            PlaceOrTemp::Temp(value) if value.ty == TypeId::NEVER => return Ok(value),
            PlaceOrTemp::Temp(ref value) => value.ty,
        };
        let owned = self.owned_function(recv_ty, method);
        if let Some((module, _)) = owned {
            self.check_item_access(fn_scope.scope, module, method, method_span)?;
        }
        let callee = owned
            .map(|(_, callee)| callee)
            .or_else(|| match self.lookup_unqualified(fn_scope.scope, method) {
                Some(DeclItem::Func(callee)) => Some(callee),
                _ => None,
            })
            .ok_or_else(|| {
                CompileError::new(
                    format!(
                        "no method `{method}` for type `{}`",
                        self.types.display(recv_ty)
                    ),
                    method_span,
                )
            })?;
        self.check_grouped_call(
            fn_scope,
            callee,
            || method.to_string(),
            groups,
            Some((typed_recv, receiver.span)),
            reachable,
        )
    }

    pub(super) fn is_namespace_expr(
        &mut self,
        fn_scope: &FunctionScope,
        expr: &Expr,
    ) -> Result<bool, CompileError> {
        if !self.has_namespace_root(fn_scope, expr) {
            return Ok(false);
        }
        self.namespace_prefix_continues(fn_scope, expr)
    }

    fn namespace_prefix_continues(
        &mut self,
        fn_scope: &FunctionScope,
        expr: &Expr,
    ) -> Result<bool, CompileError> {
        match &expr.kind {
            ExprKind::Ident(_) => Ok(true),
            ExprKind::Call { callee, .. } => {
                let name = &callee.segments[0].name;
                Ok(matches!(
                    self.lookup_unqualified(fn_scope.scope, name),
                    Some(DeclItem::Module(_) | DeclItem::ParamModule(_))
                ))
            }
            ExprKind::FieldAccess {
                target,
                field: FieldKey::Named(_),
                ..
            } => self.namespace_prefix_continues(fn_scope, target),
            ExprKind::MethodCall {
                receiver,
                method,
                method_span,
                ..
            } => {
                if !self.namespace_prefix_continues(fn_scope, receiver)? {
                    return Ok(false);
                }
                let callee = dotted_callee_path(receiver, method, *method_span)?;
                Ok(!matches!(
                    self.resolve_qualified_path(fn_scope.scope, &callee)?,
                    DeclItem::Func(_)
                ))
            }
            _ => Ok(false),
        }
    }

    fn has_namespace_root(&self, fn_scope: &FunctionScope, mut expr: &Expr) -> bool {
        let name = loop {
            match &expr.kind {
                ExprKind::Ident(name) => break name,
                ExprKind::Call { callee, .. } => break &callee.segments[0].name,
                ExprKind::FieldAccess {
                    target,
                    field: FieldKey::Named(_),
                    ..
                }
                | ExprKind::MethodCall {
                    receiver: target, ..
                } => expr = target,
                _ => return false,
            }
        };
        fn_scope.lookup_local(name).is_none()
            && !matches!(
                self.lookup_unqualified(fn_scope.scope, name),
                Some(DeclItem::Func(_))
            )
    }

    pub(super) fn coerce_receiver(
        &mut self,
        receiver: PlaceOrTemp,
        expected: TypeId,
        span: Span,
    ) -> Result<TypedExpr, CompileError> {
        let typed = if self.types.as_ref(expected).is_some() {
            match receiver {
                PlaceOrTemp::Place(checked)
                    if matches!(checked.place.kind, TypedPlaceKind::Deref(_)) =>
                {
                    let TypedPlaceKind::Deref(value) = checked.place.kind else {
                        unreachable!()
                    };
                    *value
                }
                PlaceOrTemp::Place(checked) => {
                    if let Some(origin) = checked.const_origin {
                        return Err(CompileError::new(
                            format!(
                                "cannot create reference to `const` field `{}` of `{}`",
                                origin.field, origin.struct_name
                            ),
                            span,
                        ));
                    }
                    self.require_ref_pointee(checked.place.ty, span)?;
                    TypedExpr {
                        ty: self.types.ref_of(checked.place.ty),
                        kind: TypedExprKind::AddrOf(Box::new(checked.place)),
                    }
                }
                PlaceOrTemp::Temp(value) => {
                    let inner = self.types.as_adr(value.ty).ok_or_else(|| {
                        CompileError::new("cannot create reference to temporary value", span)
                    })?;
                    TypedExpr {
                        ty: self.types.ref_of(inner),
                        kind: TypedExprKind::CastPtr(Box::new(value)),
                    }
                }
            }
        } else {
            match receiver {
                PlaceOrTemp::Place(checked) => place_to_expr(checked.place),
                PlaceOrTemp::Temp(value) => value,
            }
        };
        self.expect_type(typed.ty, expected, span)?;
        Ok(typed)
    }

    fn check_call_raw(
        &mut self,
        fn_scope: &mut FunctionScope,
        callee: &Path,
        groups: &[ArgGroup],
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let first = &callee.segments[0];
        if fn_scope.lookup_local(&first.name).is_some() {
            return if callee.segments.len() == 1 {
                Err(CompileError::new(
                    format!("cannot call local variable `{}` as a function", first.name),
                    first.span,
                ))
            } else {
                Err(CompileError::new(
                    format!("`{}` is a local variable, not a module", first.name),
                    first.span,
                ))
            };
        }

        let callee_ref = if callee.segments.len() == 1 {
            if self.types.lookup_primitive(&first.name).is_some() {
                return Err(CompileError::new(
                    format!("cannot call type `{}` as a function", first.name),
                    first.span,
                ));
            }

            match self.lookup_unqualified(fn_scope.scope, &first.name) {
                Some(DeclItem::Func(callee_ref)) => callee_ref,
                Some(DeclItem::Type(ty)) => {
                    if self.types.get(ty).as_struct().is_some() {
                        return Err(CompileError::new(
                            format!(
                                "cannot call type `{}` as a function; use `{}[...]` to construct it",
                                first.name, first.name
                            ),
                            first.span,
                        ));
                    }
                    return Err(CompileError::new(
                        format!("cannot call type `{}` as a function", first.name),
                        first.span,
                    ));
                }
                Some(DeclItem::Module(_) | DeclItem::ParamModule(_)) => {
                    return Err(CompileError::new(
                        format!("cannot call module `{}` as a function", first.name),
                        first.span,
                    ));
                }
                None => {
                    return Err(CompileError::new(
                        format!("undefined function `{}`", first.name),
                        first.span,
                    ));
                }
            }
        } else {
            match self.resolve_qualified_path(fn_scope.scope, callee)? {
                DeclItem::Func(callee_ref) => callee_ref,
                DeclItem::Type(ty) => {
                    let display = callee.display_name();
                    if self.types.get(ty).as_struct().is_some() {
                        return Err(CompileError::new(
                            format!(
                                "cannot call type `{display}` as a function; use `{display}[...]` to construct it",
                            ),
                            callee.span,
                        ));
                    }
                    return Err(CompileError::new(
                        format!("cannot call type `{display}` as a function"),
                        callee.span,
                    ));
                }
                DeclItem::Module(_) | DeclItem::ParamModule(_) => {
                    return Err(CompileError::new(
                        format!(
                            "cannot call module `{}` as a function",
                            callee.display_name()
                        ),
                        callee.span,
                    ));
                }
            }
        };

        self.check_grouped_call(
            fn_scope,
            callee_ref,
            || callee.display_name(),
            groups,
            None,
            reachable,
        )
    }

    pub(super) fn callee_sig(&self, callee: Callee) -> &FuncSig {
        match callee {
            Callee::Defined(id) => &self.functions[id.index()],
            Callee::Extern(id) => &self.extern_functions[id.index()],
        }
    }

    pub(super) fn check_call_args<'expr>(
        &mut self,
        fn_scope: &mut FunctionScope,
        callee: Callee,
        receiver: Option<TypedExpr>,
        args: impl IntoIterator<Item = &'expr Expr>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let offset = usize::from(receiver.is_some());
        let mut typed_args = Vec::with_capacity(self.callee_sig(callee).params.len());
        typed_args.extend(receiver);
        let arg_diverges = self.check_value_args_into(
            fn_scope,
            args,
            |checker, idx| checker.callee_sig(callee).params[offset + idx].1,
            reachable,
            &mut typed_args,
        )?;
        Ok(TypedExpr {
            kind: TypedExprKind::Call {
                callee,
                args: typed_args,
            },
            ty: if arg_diverges {
                TypeId::NEVER
            } else {
                self.callee_sig(callee).return_type
            },
        })
    }

    fn check_value_args_into<'expr>(
        &mut self,
        fn_scope: &mut FunctionScope,
        args: impl IntoIterator<Item = &'expr Expr>,
        param_ty: impl Fn(&Self, usize) -> TypeId,
        reachable: bool,
        typed_args: &mut Vec<TypedExpr>,
    ) -> Result<bool, CompileError> {
        let mut arg_diverges = false;
        for (idx, arg) in args.into_iter().enumerate() {
            let expected_ty = param_ty(self, idx);
            let typed_arg =
                self.check_expr(fn_scope, arg, Some(expected_ty), reachable && !arg_diverges)?;
            self.expect_type(typed_arg.ty, expected_ty, arg.span)?;
            if typed_arg.ty == TypeId::NEVER {
                arg_diverges = true;
            }
            typed_args.push(typed_arg);
        }

        Ok(arg_diverges)
    }
}

fn if_chain_has_no_final_else(else_expr: &Expr) -> bool {
    match &else_expr.kind {
        ExprKind::If {
            else_branch: None, ..
        } => true,
        ExprKind::If {
            else_branch: Some(next),
            ..
        } => if_chain_has_no_final_else(next),
        _ => false,
    }
}

fn is_contextual_literal(fn_scope: &mut FunctionScope, expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::StrLit(_) | ExprKind::ListLit(_) | ExprKind::UnitLit | ExprKind::NullLit => true,
        ExprKind::Grouping(inner) => is_contextual_literal(fn_scope, inner),
        ExprKind::Block(block) => block
            .tail
            .as_deref()
            .is_some_and(|tail| is_contextual_literal(fn_scope, tail)),
        _ => fn_scope.is_untyped_numeric(expr),
    }
}

pub(super) fn dotted_callee_path(
    receiver: &Expr,
    method: &str,
    method_span: Span,
) -> Result<Path, CompileError> {
    let mut path = expr_to_path(receiver)?;
    path.segments.push(PathSegment {
        name: method.to_string(),
        type_args: Vec::new(),
        span: method_span,
    });
    path.span = path.span.merge(method_span);
    Ok(path)
}

pub(super) fn is_null_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::NullLit => true,
        ExprKind::Grouping(inner) => is_null_expr(inner),
        _ => false,
    }
}

pub(super) fn is_pure_null_expr(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::NullLit => true,
        ExprKind::Grouping(inner) => is_pure_null_expr(inner),
        ExprKind::Block(block) => block.tail.as_deref().is_some_and(is_pure_null_expr),
        ExprKind::If {
            then_branch,
            else_branch: Some(else_expr),
            ..
        } => {
            then_branch.tail.as_deref().is_some_and(is_pure_null_expr)
                && is_pure_null_expr(else_expr)
        }
        _ => false,
    }
}

pub(super) fn block_tail_is_null(block: &Block) -> bool {
    block.tail.as_deref().is_some_and(is_null_expr)
}
