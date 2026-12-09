use crate::diag::{CompileError, Span};
use crate::sema::Checker;
use crate::sema::scope::FunctionScope;
use crate::sema::typed::{TypedExpr, TypedExprKind, TypedPlace, TypedPlaceKind};
use crate::syntax::ast::{AssignBase, BinaryOp, Expr, ExprKind};
use crate::types::TypeId;

enum PlaceOrTemp {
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
                let (id, ty) = fn_scope.resolve_local(name, expr.span)?;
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
            ExprKind::Call {
                callee,
                callee_span,
                args,
            } => {
                let call_expr = self.check_call_raw(
                    fn_scope,
                    callee,
                    *callee_span,
                    args,
                    expr.span,
                    reachable,
                )?;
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
                if field == "adr" {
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
        field: &str,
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
                let (id, ty) = fn_scope.resolve_local(name, target.span)?;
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
            ExprKind::Call {
                callee,
                callee_span,
                args,
            } => {
                let call_expr = self.check_call_raw(
                    fn_scope,
                    callee,
                    *callee_span,
                    args,
                    target.span,
                    reachable,
                )?;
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
                if field == "adr" {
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
            _ => Err(CompileError::new(
                "cannot take address of temporary value",
                target.span,
            )),
        }
    }

    /// Type-checks `expr` once as either an addressable value place (auto-dereferencing `ref`
    /// steps) or a temporary expression, avoiding duplicate checking on fallback.
    fn check_place_or_temp(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        reachable: bool,
    ) -> Result<PlaceOrTemp, CompileError> {
        match &expr.kind {
            ExprKind::Ident(name) => {
                let (id, ty) = fn_scope.resolve_local(name, expr.span)?;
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
            ExprKind::Call {
                callee,
                callee_span,
                args,
            } => {
                let call_expr = self.check_call_raw(
                    fn_scope,
                    callee,
                    *callee_span,
                    args,
                    expr.span,
                    reachable,
                )?;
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
                if field == "adr" {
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
            _ => Ok(PlaceOrTemp::Temp(
                self.check_expr(fn_scope, expr, None, reachable)?,
            )),
        }
    }

    pub(super) fn check_ref_slot_place(
        &mut self,
        fn_scope: &mut FunctionScope,
        base: &AssignBase,
        fields: &[(String, Span)],
        adr_span: Span,
        reachable: bool,
    ) -> Result<TypedPlace, CompileError> {
        if fields.is_empty() {
            match base {
                AssignBase::Ident(name, name_span) => {
                    let (local, ty) = fn_scope.resolve_local(name, *name_span)?;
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
                AssignBase::Call { span, .. } => Err(CompileError::new(
                    "cannot rebind temporary reference",
                    *span,
                )),
            }
        } else {
            let parent_fields = &fields[..fields.len() - 1];
            let (last_field, last_span) = fields.last().unwrap();
            let parent_place = self.check_assign_value_place(
                fn_scope,
                base,
                parent_fields,
                *last_span,
                reachable,
            )?;
            let (field_ty, field_offset) =
                self.lookup_struct_field(parent_place.ty, last_field, *last_span)?;
            if self.types.as_ref(field_ty).is_none() {
                return Err(CompileError::new(
                    format!("cannot assign to address of non-reference field `{last_field}`"),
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
    }

    pub(super) fn check_assign_value_place(
        &mut self,
        fn_scope: &mut FunctionScope,
        base: &AssignBase,
        fields: &[(String, Span)],
        full_span: Span,
        reachable: bool,
    ) -> Result<TypedPlace, CompileError> {
        let mut cur_place: Option<TypedPlace> = None;
        let mut cur_temp: Option<TypedExpr> = None;

        match base {
            AssignBase::Ident(name, name_span) => {
                let (local, ty) = fn_scope.resolve_local(name, *name_span)?;
                if let Some(inner) = self.types.as_ref(ty) {
                    cur_place = Some(TypedPlace {
                        kind: TypedPlaceKind::Deref(Box::new(TypedExpr {
                            kind: TypedExprKind::Local(local),
                            ty,
                        })),
                        ty: inner,
                    });
                } else {
                    cur_place = Some(TypedPlace {
                        kind: TypedPlaceKind::Local(local),
                        ty,
                    });
                }
            }
            AssignBase::Call {
                callee,
                callee_span,
                args,
                span,
            } => {
                let call_expr =
                    self.check_call_raw(fn_scope, callee, *callee_span, args, *span, reachable)?;
                if let Some(inner) = self.types.as_ref(call_expr.ty) {
                    cur_place = Some(TypedPlace {
                        kind: TypedPlaceKind::Deref(Box::new(call_expr)),
                        ty: inner,
                    });
                } else {
                    cur_temp = Some(call_expr);
                }
            }
        }

        for (field_name, field_span) in fields {
            if let Some(place) = cur_place.take() {
                let (field_ty, offset) =
                    self.lookup_struct_field(place.ty, field_name, *field_span)?;
                let field_place = TypedPlace {
                    kind: TypedPlaceKind::Field {
                        base: Box::new(place),
                        offset,
                    },
                    ty: field_ty,
                };
                if let Some(inner) = self.types.as_ref(field_ty) {
                    cur_place = Some(TypedPlace {
                        kind: TypedPlaceKind::Deref(Box::new(place_to_expr(field_place))),
                        ty: inner,
                    });
                } else {
                    cur_place = Some(field_place);
                }
            } else {
                let temp = cur_temp.take().expect("either place or temp");
                let (field_ty, offset) =
                    self.lookup_struct_field(temp.ty, field_name, *field_span)?;
                let access = TypedExpr {
                    kind: TypedExprKind::FieldAccess {
                        target: Box::new(temp),
                        offset,
                    },
                    ty: field_ty,
                };
                if let Some(inner) = self.types.as_ref(field_ty) {
                    cur_place = Some(TypedPlace {
                        kind: TypedPlaceKind::Deref(Box::new(access)),
                        ty: inner,
                    });
                } else {
                    cur_temp = Some(access);
                }
            }
        }

        cur_place.ok_or_else(|| CompileError::new("invalid assignment target", full_span))
    }
}

fn place_to_expr(place: TypedPlace) -> TypedExpr {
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
