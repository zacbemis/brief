use crate::diag::{CompileError, Span};
use crate::sema::Checker;
use crate::sema::scope::FunctionScope;
use crate::sema::typed::{TypedExpr, TypedExprKind, TypedPlace, TypedPlaceKind};
use crate::syntax::ast::{BinaryOp, Expr, ExprKind, FieldKey};
use crate::types::TypeId;

pub(super) enum PlaceOrTemp {
    Place(TypedPlace),
    Temp(TypedExpr),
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
            } => {
                if field.is_adr() {
                    let adr_expr =
                        self.check_adr_access(fn_scope, target, *field_span, reachable)?;
                    if adr_expr.ty == TypeId::NEVER {
                        return Ok(adr_expr);
                    }
                    let inner = self
                        .types
                        .as_adr(adr_expr.ty)
                        .expect("check_adr_access returns adr type");
                    let ref_ty = self.types.ref_of(inner);
                    return Ok(TypedExpr {
                        kind: TypedExprKind::CastPtr(Box::new(adr_expr)),
                        ty: ref_ty,
                    });
                }
                self.check_field_ref_expr(
                    fn_scope,
                    target,
                    field,
                    *field_span,
                    expr.span,
                    reachable,
                )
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
                            self.check_block(fn_scope, then_branch, None, branch_reachable)?;
                        if typed_then.ty != TypeId::UNIT && typed_then.ty != TypeId::NEVER {
                            return Err(CompileError::new(
                                format!(
                                    "`if` without `else` must evaluate to `[]`, found `{}`",
                                    self.types.display(typed_then.ty)
                                ),
                                then_branch.span,
                            ));
                        }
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

    fn check_field_ref_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        target: &Expr,
        field: &FieldKey,
        field_span: Span,
        full_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match self.check_place_or_temp(fn_scope, target, reachable)? {
            PlaceOrTemp::Place(base_place) => {
                let (field_ty, offset) =
                    self.lookup_struct_field(base_place.ty, field, field_span)?;
                if self.types.as_ref(field_ty).is_some() {
                    Ok(TypedExpr {
                        kind: TypedExprKind::FieldAccess {
                            target: Box::new(place_to_expr(base_place)),
                            offset,
                        },
                        ty: field_ty,
                    })
                } else {
                    self.require_ref_pointee(field_ty, full_span)?;
                    let ref_ty = self.types.ref_of(field_ty);
                    Ok(TypedExpr {
                        kind: TypedExprKind::AddrOf(Box::new(TypedPlace {
                            kind: TypedPlaceKind::Field {
                                base: Box::new(base_place),
                                offset,
                            },
                            ty: field_ty,
                        })),
                        ty: ref_ty,
                    })
                }
            }
            PlaceOrTemp::Temp(typed_target) => {
                if typed_target.ty == TypeId::NEVER {
                    return Ok(typed_target);
                }
                let (field_ty, offset) =
                    self.lookup_struct_field(typed_target.ty, field, field_span)?;
                if self.types.as_ref(field_ty).is_some() {
                    Ok(TypedExpr {
                        kind: TypedExprKind::FieldAccess {
                            target: Box::new(typed_target),
                            offset,
                        },
                        ty: field_ty,
                    })
                } else {
                    Err(CompileError::new(
                        "cannot create reference to temporary value",
                        full_span,
                    ))
                }
            }
        }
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
            ExprKind::FieldAccess {
                target: inner_target,
                field,
                field_span,
            } => {
                if field.is_adr() {
                    return Err(CompileError::new(
                        "cannot access `.adr` on an address",
                        adr_span,
                    ));
                }
                match self.check_place_or_temp(fn_scope, inner_target, reachable)? {
                    PlaceOrTemp::Place(base_place) => {
                        let (field_ty, offset) =
                            self.lookup_struct_field(base_place.ty, field, *field_span)?;
                        if let Some(inner) = self.types.as_ref(field_ty) {
                            let adr_ty = self.types.adr_of(inner);
                            Ok(TypedExpr {
                                kind: TypedExprKind::CastPtr(Box::new(TypedExpr {
                                    kind: TypedExprKind::FieldAccess {
                                        target: Box::new(place_to_expr(base_place)),
                                        offset,
                                    },
                                    ty: field_ty,
                                })),
                                ty: adr_ty,
                            })
                        } else {
                            if self.types.is_zero_sized(field_ty) {
                                return Err(CompileError::new(
                                    format!(
                                        "cannot take address of zero-sized type `{}`",
                                        self.types.display(field_ty)
                                    ),
                                    adr_span,
                                ));
                            }
                            let adr_ty = self.types.adr_of(field_ty);
                            Ok(TypedExpr {
                                kind: TypedExprKind::AddrOf(Box::new(TypedPlace {
                                    kind: TypedPlaceKind::Field {
                                        base: Box::new(base_place),
                                        offset,
                                    },
                                    ty: field_ty,
                                })),
                                ty: adr_ty,
                            })
                        }
                    }
                    PlaceOrTemp::Temp(typed_inner) => {
                        if typed_inner.ty == TypeId::NEVER {
                            return Ok(typed_inner);
                        }
                        let (field_ty, offset) =
                            self.lookup_struct_field(typed_inner.ty, field, *field_span)?;
                        if let Some(inner) = self.types.as_ref(field_ty) {
                            let adr_ty = self.types.adr_of(inner);
                            Ok(TypedExpr {
                                kind: TypedExprKind::CastPtr(Box::new(TypedExpr {
                                    kind: TypedExprKind::FieldAccess {
                                        target: Box::new(typed_inner),
                                        offset,
                                    },
                                    ty: field_ty,
                                })),
                                ty: adr_ty,
                            })
                        } else {
                            Err(CompileError::new(
                                "cannot take address of temporary value",
                                target.span,
                            ))
                        }
                    }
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
                    Ok(PlaceOrTemp::Place(TypedPlace {
                        kind: TypedPlaceKind::Deref(Box::new(TypedExpr {
                            kind: TypedExprKind::Local(id),
                            ty,
                        })),
                        ty: inner,
                    }))
                } else {
                    Ok(PlaceOrTemp::Place(TypedPlace {
                        kind: TypedPlaceKind::Local(id),
                        ty,
                    }))
                }
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => {
                let call_expr = self.check_invocation(fn_scope, expr, reachable)?;
                if let Some(inner) = self.types.as_ref(call_expr.ty) {
                    Ok(PlaceOrTemp::Place(TypedPlace {
                        kind: TypedPlaceKind::Deref(Box::new(call_expr)),
                        ty: inner,
                    }))
                } else {
                    Ok(PlaceOrTemp::Temp(call_expr))
                }
            }
            ExprKind::FieldAccess {
                target,
                field,
                field_span,
            } => {
                if field.is_adr() {
                    return Ok(PlaceOrTemp::Temp(self.check_adr_access(
                        fn_scope,
                        target,
                        *field_span,
                        reachable,
                    )?));
                }
                match self.check_place_or_temp(fn_scope, target, reachable)? {
                    PlaceOrTemp::Place(base_place) => {
                        let (field_ty, offset) =
                            self.lookup_struct_field(base_place.ty, field, *field_span)?;
                        let field_place = TypedPlace {
                            kind: TypedPlaceKind::Field {
                                base: Box::new(base_place),
                                offset,
                            },
                            ty: field_ty,
                        };
                        if let Some(inner) = self.types.as_ref(field_ty) {
                            Ok(PlaceOrTemp::Place(TypedPlace {
                                kind: TypedPlaceKind::Deref(Box::new(place_to_expr(field_place))),
                                ty: inner,
                            }))
                        } else {
                            Ok(PlaceOrTemp::Place(field_place))
                        }
                    }
                    PlaceOrTemp::Temp(typed_target) => {
                        if typed_target.ty == TypeId::NEVER {
                            return Ok(PlaceOrTemp::Temp(typed_target));
                        }
                        let (field_ty, offset) =
                            self.lookup_struct_field(typed_target.ty, field, *field_span)?;
                        let access = TypedExpr {
                            kind: TypedExprKind::FieldAccess {
                                target: Box::new(typed_target),
                                offset,
                            },
                            ty: field_ty,
                        };
                        if let Some(inner) = self.types.as_ref(field_ty) {
                            Ok(PlaceOrTemp::Place(TypedPlace {
                                kind: TypedPlaceKind::Deref(Box::new(access)),
                                ty: inner,
                            }))
                        } else {
                            Ok(PlaceOrTemp::Temp(access))
                        }
                    }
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
    ) -> Result<TypedPlace, CompileError> {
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
                Ok(TypedPlace {
                    kind: TypedPlaceKind::Local(local),
                    ty,
                })
            }
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => Err(CompileError::new(
                "cannot rebind temporary reference",
                base.span,
            )),
            ExprKind::FieldAccess {
                target,
                field,
                field_span,
            } => {
                let parent_place = self.check_assign_value_place(fn_scope, target, reachable)?;
                let (field_ty, field_offset) =
                    self.lookup_struct_field(parent_place.ty, field, *field_span)?;
                if self.types.as_ref(field_ty).is_none() {
                    return Err(CompileError::new(
                        format!("cannot assign to address of non-reference field `{field}`"),
                        adr_span,
                    ));
                }
                Ok(TypedPlace {
                    kind: TypedPlaceKind::Field {
                        base: Box::new(parent_place),
                        offset: field_offset,
                    },
                    ty: field_ty,
                })
            }
            _ => Err(CompileError::new("invalid assignment target", base.span)),
        }
    }

    pub(super) fn check_assign_value_place(
        &mut self,
        fn_scope: &mut FunctionScope,
        target: &Expr,
        reachable: bool,
    ) -> Result<TypedPlace, CompileError> {
        match self.check_place_or_temp(fn_scope, target, reachable)? {
            PlaceOrTemp::Place(place) => Ok(place),
            PlaceOrTemp::Temp(_) => {
                Err(CompileError::new("invalid assignment target", target.span))
            }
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
