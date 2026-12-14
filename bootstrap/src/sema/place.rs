use crate::diag::{CompileError, Span};
use crate::sema::Checker;
use crate::sema::scope::FunctionScope;
use crate::sema::typed::{TypedExpr, TypedExprKind, TypedPlace, TypedPlaceKind};
use crate::syntax::ast::{BinaryOp, Expr, ExprKind, FieldKey};
use crate::types::{Callee, TypeId};

#[derive(Debug, Clone)]
pub(super) struct ConstFieldOrigin {
    pub(super) struct_name: String,
    pub(super) field: FieldKey,
}

pub(super) struct CheckedPlace {
    pub(super) place: TypedPlace,
    pub(super) const_origin: Option<ConstFieldOrigin>,
}

pub(super) enum PlaceOrTemp {
    Place(CheckedPlace),
    Temp(TypedExpr),
}

impl PlaceOrTemp {
    fn ty(&self) -> TypeId {
        match self {
            Self::Place(checked) => checked.place.ty,
            Self::Temp(value) => value.ty,
        }
    }

    pub(super) fn into_expr(self) -> TypedExpr {
        match self {
            Self::Place(checked) => place_to_expr(checked.place),
            Self::Temp(value) => value,
        }
    }
}

impl Checker<'_> {
    pub(super) fn check_ref_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        expected_ref: TypeId,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match &expr.kind {
            ExprKind::NullLit => Ok(TypedExpr {
                kind: TypedExprKind::NullLit,
                ty: expected_ref,
            }),
            ExprKind::Ident(name) => {
                let (id, ty) = self.resolve_local_or_module_err(fn_scope, name, expr.span)?;
                if self.types.as_ref(ty).is_some() {
                    Ok(TypedExpr {
                        kind: TypedExprKind::Local(id),
                        ty,
                    })
                } else {
                    self.require_ref_pointee(ty, expr.span)?;
                    let ref_ty = self.types.ref_of(ty);
                    Ok(TypedExpr {
                        kind: TypedExprKind::AddrOf(Box::new(TypedPlace {
                            kind: TypedPlaceKind::Local(id),
                            ty,
                        })),
                        ty: ref_ty,
                    })
                }
            }
            ExprKind::Builtin { .. } => {
                let typed = self.check_expr(fn_scope, expr, None, reachable)?;
                if typed.ty == TypeId::NEVER {
                    return Ok(typed);
                }
                if let Some(inner) = self.types.as_adr(typed.ty) {
                    let ref_ty = self.types.ref_of(inner);
                    Ok(TypedExpr {
                        kind: TypedExprKind::CastPtr(Box::new(typed)),
                        ty: ref_ty,
                    })
                } else {
                    Err(CompileError::new(
                        "cannot create reference to temporary value",
                        expr.span,
                    ))
                }
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => {
                let call_expr = self.check_invocation(fn_scope, expr, reachable)?;
                if call_expr.ty == TypeId::NEVER || self.types.as_ref(call_expr.ty).is_some() {
                    Ok(call_expr)
                } else {
                    Err(CompileError::new(
                        "cannot create reference to temporary value",
                        expr.span,
                    ))
                }
            }
            ExprKind::FieldAccess {
                target,
                field,
                field_span,
            } if field.is_adr() => {
                let adr_expr = self.check_adr_access(fn_scope, target, *field_span, reachable)?;
                if adr_expr.ty == TypeId::NEVER {
                    return Ok(adr_expr);
                }
                let inner = self
                    .types
                    .as_adr(adr_expr.ty)
                    .expect("check_adr_access returns adr type");
                let ref_ty = self.types.ref_of(inner);
                Ok(TypedExpr {
                    kind: TypedExprKind::CastPtr(Box::new(adr_expr)),
                    ty: ref_ty,
                })
            }
            ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => {
                let projection = self.check_projection(fn_scope, expr, reachable)?;
                let ty = projection.ty();
                if ty == TypeId::NEVER || self.types.as_ref(ty).is_some() {
                    Ok(projection.into_expr())
                } else if let PlaceOrTemp::Place(checked) = projection {
                    if let Some(origin) = checked.const_origin {
                        return Err(CompileError::new(
                            format!(
                                "cannot create reference to `const` field `{}` of `{}`",
                                origin.field, origin.struct_name
                            ),
                            expr.span,
                        ));
                    }
                    self.require_ref_pointee(ty, expr.span)?;
                    Ok(TypedExpr {
                        kind: TypedExprKind::AddrOf(Box::new(checked.place)),
                        ty: self.types.ref_of(ty),
                    })
                } else {
                    Err(CompileError::new(
                        "cannot create reference to temporary value",
                        expr.span,
                    ))
                }
            }
            ExprKind::Binary {
                op: BinaryOp::Add | BinaryOp::Sub,
                ..
            } => {
                let typed = self.check_expr(fn_scope, expr, None, reachable)?;
                if typed.ty == TypeId::NEVER {
                    return Ok(typed);
                }
                if let Some(inner) = self.types.as_adr(typed.ty) {
                    let ref_ty = self.types.ref_of(inner);
                    Ok(TypedExpr {
                        kind: TypedExprKind::CastPtr(Box::new(typed)),
                        ty: ref_ty,
                    })
                } else {
                    Err(CompileError::new(
                        "cannot create reference to temporary value",
                        expr.span,
                    ))
                }
            }
            ExprKind::Grouping(inner) => {
                self.check_ref_expr(fn_scope, inner, expected_ref, reachable)
            }
            ExprKind::Block(block) => {
                let typed_block =
                    self.check_block(fn_scope, block, Some(expected_ref), reachable)?;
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
            } => {
                let typed_cond =
                    self.check_expr(fn_scope, condition, Some(TypeId::BLN), reachable)?;
                self.expect_type(typed_cond.ty, TypeId::BLN, condition.span)?;
                let cond_diverges = typed_cond.ty == TypeId::NEVER;
                let branch_reachable = reachable && !cond_diverges;
                match else_branch {
                    Some(else_expr) => {
                        let typed_then = self.check_block(
                            fn_scope,
                            then_branch,
                            Some(expected_ref),
                            branch_reachable,
                        )?;
                        let typed_else = self.check_expr(
                            fn_scope,
                            else_expr,
                            Some(expected_ref),
                            branch_reachable,
                        )?;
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
                        if cond_diverges {
                            Ok(TypedExpr {
                                kind: TypedExprKind::If {
                                    condition: Box::new(typed_cond),
                                    then_branch: typed_then,
                                    else_branch: None,
                                },
                                ty: TypeId::NEVER,
                            })
                        } else {
                            Err(CompileError::new(
                                format!(
                                    "expected `{}`, found `[]`",
                                    self.types.display(expected_ref)
                                ),
                                expr.span,
                            ))
                        }
                    }
                }
            }
            _ => {
                let typed = self.check_expr(fn_scope, expr, None, reachable)?;
                if typed.ty == TypeId::NEVER {
                    Ok(typed)
                } else {
                    Err(CompileError::new(
                        "cannot create reference to temporary value",
                        expr.span,
                    ))
                }
            }
        }
    }

    // Keep the raw field slot or call result until its caller decides whether to dereference it.
    pub(super) fn check_projection(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        reachable: bool,
    ) -> Result<PlaceOrTemp, CompileError> {
        let target = match &expr.kind {
            ExprKind::FieldAccess { target, .. } | ExprKind::Index { target, .. } => target,
            _ => unreachable!("not a projection"),
        };
        let base = self.check_place_or_temp(fn_scope, target, reachable)?;
        let ty = base.ty();
        if ty == TypeId::NEVER {
            return Ok(base);
        }
        let index_contract = self.type_contracts.get(&ty).and_then(|c| c.index);
        match &expr.kind {
            ExprKind::Index { index, .. } => {
                let (_, _, callee) = index_contract
                    .or_else(|| {
                        let pointee = self.types.as_adr(ty)?;
                        self.type_contracts.get(&pointee)?.index
                    })
                    .ok_or_else(|| {
                        CompileError::new(
                            format!(
                                "type `{}` does not implement `@Index`",
                                self.types.display(ty)
                            ),
                            target.span,
                        )
                    })?;
                self.check_index_call(fn_scope, base, callee, target.span, index, reachable)
            }
            ExprKind::FieldAccess {
                field, field_span, ..
            } => {
                if let FieldKey::Index(idx) = field
                    && let Some((_, _, callee)) = index_contract
                    && !usize::try_from(*idx)
                        .ok()
                        .and_then(|idx| self.types.get(ty).as_struct()?.fields.get(idx))
                        .is_some_and(|field| field.name.is_none())
                {
                    let index = Expr {
                        kind: ExprKind::IntLit(*idx),
                        span: *field_span,
                    };
                    return self.check_index_call(
                        fn_scope,
                        base,
                        callee,
                        target.span,
                        &index,
                        reachable,
                    );
                }
                let (ty, offset, field_const) =
                    self.lookup_struct_field(fn_scope.scope, ty, field, *field_span)?;
                Ok(match base {
                    PlaceOrTemp::Place(base) => PlaceOrTemp::Place(CheckedPlace {
                        place: TypedPlace {
                            kind: TypedPlaceKind::Field {
                                base: Box::new(base.place),
                                offset,
                            },
                            ty,
                        },
                        const_origin: base.const_origin.or(field_const),
                    }),
                    PlaceOrTemp::Temp(base) => PlaceOrTemp::Temp(TypedExpr {
                        kind: TypedExprKind::FieldAccess {
                            target: Box::new(base),
                            offset,
                        },
                        ty,
                    }),
                })
            }
            _ => unreachable!("not a projection"),
        }
    }

    fn check_index_call(
        &mut self,
        fn_scope: &mut FunctionScope,
        base: PlaceOrTemp,
        callee: Callee,
        target_span: Span,
        index: &Expr,
        reachable: bool,
    ) -> Result<PlaceOrTemp, CompileError> {
        let expected = self.callee_sig(callee).params[0].1;
        let receiver = if self.types.as_adr(base.ty()) == Some(expected) {
            TypedExpr {
                kind: TypedExprKind::Deref(Box::new(base.into_expr())),
                ty: expected,
            }
        } else {
            self.coerce_receiver(base, expected, target_span)?
        };
        let call = self.check_call_args(
            fn_scope,
            callee,
            Some(receiver),
            std::slice::from_ref(index),
            reachable,
        )?;
        Ok(PlaceOrTemp::Temp(call))
    }

    pub(super) fn check_adr_access(
        &mut self,
        fn_scope: &mut FunctionScope,
        target: &Expr,
        adr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match &target.kind {
            ExprKind::Ident(name) => {
                let (id, ty) = self.resolve_local_or_module_err(fn_scope, name, target.span)?;
                if let Some(inner) = self.types.as_ref(ty) {
                    let adr_ty = self.types.adr_of(inner);
                    Ok(TypedExpr {
                        kind: TypedExprKind::CastPtr(Box::new(TypedExpr {
                            kind: TypedExprKind::Local(id),
                            ty,
                        })),
                        ty: adr_ty,
                    })
                } else {
                    if self.types.is_zero_sized(ty) {
                        return Err(CompileError::new(
                            format!(
                                "cannot take address of zero-sized type `{}`",
                                self.types.display(ty)
                            ),
                            adr_span,
                        ));
                    }
                    let adr_ty = self.types.adr_of(ty);
                    Ok(TypedExpr {
                        kind: TypedExprKind::AddrOf(Box::new(TypedPlace {
                            kind: TypedPlaceKind::Local(id),
                            ty,
                        })),
                        ty: adr_ty,
                    })
                }
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => {
                let call_expr = self.check_invocation(fn_scope, target, reachable)?;
                if call_expr.ty == TypeId::NEVER {
                    return Ok(call_expr);
                }
                if let Some(inner) = self.types.as_ref(call_expr.ty) {
                    let adr_ty = self.types.adr_of(inner);
                    Ok(TypedExpr {
                        kind: TypedExprKind::CastPtr(Box::new(call_expr)),
                        ty: adr_ty,
                    })
                } else {
                    Err(CompileError::new(
                        "cannot take address of temporary value",
                        target.span,
                    ))
                }
            }
            ExprKind::FieldAccess { field, .. } if field.is_adr() => Err(CompileError::new(
                "cannot access `.adr` on an address",
                adr_span,
            )),
            ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => {
                let projection = self.check_projection(fn_scope, target, reachable)?;
                let ty = projection.ty();
                if ty == TypeId::NEVER {
                    Ok(projection.into_expr())
                } else if let Some(inner) = self.types.as_ref(ty) {
                    Ok(TypedExpr {
                        kind: TypedExprKind::CastPtr(Box::new(projection.into_expr())),
                        ty: self.types.adr_of(inner),
                    })
                } else if let PlaceOrTemp::Place(checked) = projection {
                    if let Some(origin) = checked.const_origin {
                        return Err(CompileError::new(
                            format!(
                                "cannot take address of `const` field `{}` of `{}`",
                                origin.field, origin.struct_name
                            ),
                            adr_span,
                        ));
                    }
                    if self.types.is_zero_sized(ty) {
                        return Err(CompileError::new(
                            format!(
                                "cannot take address of zero-sized type `{}`",
                                self.types.display(ty)
                            ),
                            adr_span,
                        ));
                    }
                    Ok(TypedExpr {
                        kind: TypedExprKind::AddrOf(Box::new(checked.place)),
                        ty: self.types.adr_of(ty),
                    })
                } else {
                    Err(CompileError::new(
                        "cannot take address of temporary value",
                        target.span,
                    ))
                }
            }
            ExprKind::Grouping(inner) => {
                self.check_adr_access(fn_scope, inner, adr_span, reachable)
            }
            ExprKind::NullLit => Err(CompileError::new(
                "cannot take address of temporary value",
                target.span,
            )),
            _ => {
                let typed = self.check_expr(fn_scope, target, None, reachable)?;
                if typed.ty == TypeId::NEVER {
                    return Ok(typed);
                }
                if self.types.as_adr(typed.ty).is_some() {
                    Err(CompileError::new(
                        "cannot access `.adr` on an address",
                        adr_span,
                    ))
                } else {
                    Err(CompileError::new(
                        "cannot take address of temporary value",
                        target.span,
                    ))
                }
            }
        }
    }

    /// Type-checks `expr` once as either an addressable value place (auto-dereferencing `ref`
    /// steps) or a temporary expression, avoiding duplicate checking on fallback.
    pub(super) fn check_place_or_temp(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        reachable: bool,
    ) -> Result<PlaceOrTemp, CompileError> {
        match &expr.kind {
            ExprKind::Ident(name) => {
                let (id, ty) = self.resolve_local_or_module_err(fn_scope, name, expr.span)?;
                if let Some(inner) = self.types.as_ref(ty) {
                    Ok(PlaceOrTemp::Place(CheckedPlace {
                        place: TypedPlace {
                            kind: TypedPlaceKind::Deref(Box::new(TypedExpr {
                                kind: TypedExprKind::Local(id),
                                ty,
                            })),
                            ty: inner,
                        },
                        const_origin: None,
                    }))
                } else {
                    Ok(PlaceOrTemp::Place(CheckedPlace {
                        place: TypedPlace {
                            kind: TypedPlaceKind::Local(id),
                            ty,
                        },
                        const_origin: None,
                    }))
                }
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => {
                let call_expr = self.check_invocation(fn_scope, expr, reachable)?;
                if let Some(inner) = self.types.as_ref(call_expr.ty) {
                    Ok(PlaceOrTemp::Place(CheckedPlace {
                        place: TypedPlace {
                            kind: TypedPlaceKind::Deref(Box::new(call_expr)),
                            ty: inner,
                        },
                        const_origin: None,
                    }))
                } else {
                    Ok(PlaceOrTemp::Temp(call_expr))
                }
            }
            ExprKind::FieldAccess {
                target,
                field,
                field_span,
            } if field.is_adr() => Ok(PlaceOrTemp::Temp(self.check_adr_access(
                fn_scope,
                target,
                *field_span,
                reachable,
            )?)),
            ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => {
                let projection = self.check_projection(fn_scope, expr, reachable)?;
                if let Some(inner) = self.types.as_ref(projection.ty()) {
                    Ok(PlaceOrTemp::Place(CheckedPlace {
                        place: TypedPlace {
                            kind: TypedPlaceKind::Deref(Box::new(projection.into_expr())),
                            ty: inner,
                        },
                        const_origin: None,
                    }))
                } else {
                    Ok(projection)
                }
            }
            ExprKind::Grouping(inner) => self.check_place_or_temp(fn_scope, inner, reachable),
            _ => Ok(PlaceOrTemp::Temp(
                self.check_expr(fn_scope, expr, None, reachable)?,
            )),
        }
    }

    pub(super) fn check_ref_slot_place(
        &mut self,
        fn_scope: &mut FunctionScope,
        base: &Expr,
        adr_span: Span,
        reachable: bool,
    ) -> Result<PlaceOrTemp, CompileError> {
        let base = unwrap_grouping(base);
        match &base.kind {
            ExprKind::Ident(name) => {
                let (local, ty) = self.resolve_local_or_module_err(fn_scope, name, base.span)?;
                if self.types.as_ref(ty).is_none() {
                    return Err(CompileError::new(
                        format!("cannot assign to address of non-reference `{name}`"),
                        adr_span,
                    ));
                }
                Ok(PlaceOrTemp::Place(CheckedPlace {
                    place: TypedPlace {
                        kind: TypedPlaceKind::Local(local),
                        ty,
                    },
                    const_origin: None,
                }))
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => Err(CompileError::new(
                "cannot rebind temporary reference",
                base.span,
            )),
            ExprKind::FieldAccess { .. } | ExprKind::Index { .. } => {
                match self.check_projection(fn_scope, base, reachable)? {
                    PlaceOrTemp::Place(checked)
                        if self.types.as_ref(checked.place.ty).is_some() =>
                    {
                        Ok(PlaceOrTemp::Place(checked))
                    }
                    PlaceOrTemp::Place(_) => {
                        let ExprKind::FieldAccess { field, .. } = &base.kind else {
                            unreachable!("computed indexing does not return a reference slot");
                        };
                        Err(CompileError::new(
                            format!("cannot assign to address of non-reference field `{field}`"),
                            adr_span,
                        ))
                    }
                    PlaceOrTemp::Temp(value) if value.ty == TypeId::NEVER => {
                        Ok(PlaceOrTemp::Temp(value))
                    }
                    PlaceOrTemp::Temp(value)
                        if self.types.as_ref(value.ty).is_some()
                            && matches!(value.kind, TypedExprKind::Call { .. }) =>
                    {
                        Err(CompileError::new(
                            "cannot rebind temporary reference",
                            base.span,
                        ))
                    }
                    PlaceOrTemp::Temp(_) => {
                        Err(CompileError::new("invalid assignment target", base.span))
                    }
                }
            }
            _ => Err(CompileError::new("invalid assignment target", base.span)),
        }
    }
}

pub(super) fn unwrap_grouping(mut expr: &Expr) -> &Expr {
    while let ExprKind::Grouping(inner) = &expr.kind {
        expr = inner;
    }
    expr
}

pub(super) fn place_to_expr(place: TypedPlace) -> TypedExpr {
    let ty = place.ty;
    let kind = match place.kind {
        TypedPlaceKind::Local(id) => TypedExprKind::Local(id),
        TypedPlaceKind::Deref(expr) => TypedExprKind::Deref(expr),
        TypedPlaceKind::Field { base, offset } => TypedExprKind::FieldAccess {
            target: Box::new(place_to_expr(*base)),
            offset,
        },
    };
    TypedExpr { kind, ty }
}
