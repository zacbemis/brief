use crate::diag::{CompileError, Span};
use crate::sema::Checker;
use crate::sema::contracts::is_hashable_primitive;
use crate::sema::expr::is_pure_null_expr;
use crate::sema::scope::{FunctionScope, UntypedKind};
use crate::sema::typed::{TypedExpr, TypedExprKind};
use crate::syntax::ast::{BuiltinArg, Expr, ExprKind};
use crate::syntax::parser::{expr_to_path, expr_to_type_name};
use crate::types::TypeId;

impl Checker<'_> {
    pub(super) fn check_builtin_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        name: &str,
        name_span: Span,
        args: &[BuiltinArg],
        expr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        match name {
            "size" => self.check_size_or_align_builtin(fn_scope, "size", false, args, expr_span),
            "align" => self.check_size_or_align_builtin(fn_scope, "align", true, args, expr_span),
            "min" => self.check_min_or_max_builtin(fn_scope, "min", false, args, expr_span),
            "max" => self.check_min_or_max_builtin(fn_scope, "max", true, args, expr_span),
            "convert" => self.check_convert_builtin(fn_scope, args, expr_span, reachable),
            "trap" => self.check_trap_builtin(args, expr_span),
            "cast" => self.check_cast_builtin(fn_scope, args, expr_span, reachable),
            "stack" => self.check_stack_builtin(fn_scope, args, expr_span, reachable),
            "hash" => self.check_hash_builtin(fn_scope, args, expr_span, reachable),
            _ => Err(CompileError::new(
                format!("unknown compiler builtin `@{name}`"),
                name_span,
            )),
        }
    }

    fn check_size_or_align_builtin(
        &mut self,
        fn_scope: &mut FunctionScope,
        builtin: &str,
        is_align: bool,
        args: &[BuiltinArg],
        expr_span: Span,
    ) -> Result<TypedExpr, CompileError> {
        if args.len() != 1 {
            return Err(CompileError::new(
                format!("`@{builtin}` expects 1 argument, got {}", args.len()),
                expr_span,
            ));
        }
        let target_ty = self.resolve_size_or_align_target(fn_scope, is_align, &args[0])?;
        let value = if is_align {
            self.types.get(target_ty).align()
        } else {
            self.types.get(target_ty).size()
        };
        Ok(TypedExpr {
            kind: TypedExprKind::IntLit(i128::from(value)),
            ty: TypeId::ULNG,
        })
    }

    fn check_min_or_max_builtin(
        &mut self,
        fn_scope: &FunctionScope,
        builtin: &str,
        is_max: bool,
        args: &[BuiltinArg],
        expr_span: Span,
    ) -> Result<TypedExpr, CompileError> {
        if args.len() != 1 {
            return Err(CompileError::new(
                format!("`@{builtin}` expects 1 argument, got {}", args.len()),
                expr_span,
            ));
        }
        let (target_ty, ty_span) = match &args[0] {
            BuiltinArg::RefType { ty, span } => {
                return Err(CompileError::new(
                    format!(
                        "`@{builtin}` requires a primitive numeric type, found `ref {}`",
                        ty.display_name()
                    ),
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => {
                let ty_name = expr_to_type_name(expr)?;
                (self.resolve_type(fn_scope.scope, &ty_name)?, expr.span)
            }
        };

        let ty = self.types.get(target_ty);
        if let Some((min, max)) = ty.int_bounds() {
            return Ok(TypedExpr {
                kind: TypedExprKind::IntLit(if is_max { max } else { min }),
                ty: target_ty,
            });
        }
        match target_ty {
            TypeId::FLT => {
                let val = if is_max { f32::MAX } else { f32::MIN };
                Ok(TypedExpr {
                    kind: TypedExprKind::FloatLit(u64::from(val.to_bits())),
                    ty: TypeId::FLT,
                })
            }
            TypeId::DBL => {
                let val = if is_max { f64::MAX } else { f64::MIN };
                Ok(TypedExpr {
                    kind: TypedExprKind::FloatLit(val.to_bits()),
                    ty: TypeId::DBL,
                })
            }
            _ => Err(CompileError::new(
                format!(
                    "`@{builtin}` requires a primitive numeric type, found `{}`",
                    self.types.display(target_ty)
                ),
                ty_span,
            )),
        }
    }

    fn resolve_size_or_align_target(
        &mut self,
        fn_scope: &mut FunctionScope,
        is_align: bool,
        arg: &BuiltinArg,
    ) -> Result<TypeId, CompileError> {
        match arg {
            BuiltinArg::RefType { ty, span } => {
                let inner = self.resolve_type(fn_scope.scope, ty)?;
                self.require_ref_pointee(inner, *span)?;
                Ok(self.types.ref_of(inner))
            }
            BuiltinArg::Expr(expr) => match &expr.kind {
                ExprKind::UnitLit => Ok(TypeId::UNIT),
                ExprKind::Ident(name) => {
                    if fn_scope.lookup_local(name).is_some() {
                        return self.check_unevaluated_expr_type(fn_scope, expr, is_align);
                    }
                    if let Some(prim) = self.types.lookup_primitive(name) {
                        return Ok(prim);
                    }
                    if name == "Any" {
                        return Err(CompileError::new(
                            "`Any` can only be used as a type parameter constraint",
                            expr.span,
                        ));
                    }
                    let item = self
                        .lookup_unqualified(fn_scope.scope, name)
                        .ok_or_else(|| {
                            CompileError::new(
                                format!("undefined variable or type `{name}`"),
                                expr.span,
                            )
                        })?;
                    let path = expr_to_path(expr)?;
                    self.type_from_item(fn_scope.scope, item, &path, expr.span, " or value")
                }
                ExprKind::FieldAccess { .. }
                | ExprKind::Call { .. }
                | ExprKind::MethodCall { .. } => {
                    if self.is_namespace_expr(fn_scope, expr)? {
                        let path = expr_to_path(expr)?;
                        let item = if path.segments.len() == 1 {
                            let seg = &path.segments[0];
                            let item = self
                                .lookup_unqualified(fn_scope.scope, &seg.name)
                                .expect("builtin module candidate");
                            self.resolve_item_type_args(fn_scope.scope, None, seg, item)?
                        } else {
                            self.resolve_qualified_path(fn_scope.scope, &path)?
                        };
                        return self.type_from_item(
                            fn_scope.scope,
                            item,
                            &path,
                            path.span,
                            " or value",
                        );
                    }
                    self.check_unevaluated_expr_type(fn_scope, expr, is_align)
                }
                _ => self.check_unevaluated_expr_type(fn_scope, expr, is_align),
            },
        }
    }

    fn check_unevaluated_expr_type(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        is_align: bool,
    ) -> Result<TypeId, CompileError> {
        // `@size(expr)` / `@align(expr)` never execute `expr`, so check with `reachable = false`
        // and always discard any locals declared inside `expr` (even if checking fails).
        let saved_locals = fn_scope.locals.len();
        let result = self.check_expr(fn_scope, expr, None, false);
        fn_scope.locals.truncate(saved_locals);
        let typed = result?;
        if typed.ty == TypeId::NEVER {
            let prop = if is_align { "alignment" } else { "size" };
            return Err(CompileError::new(
                format!("cannot get {prop} of diverging expression"),
                expr.span,
            ));
        }
        Ok(typed.ty)
    }

    fn check_convert_builtin(
        &mut self,
        fn_scope: &mut FunctionScope,
        args: &[BuiltinArg],
        expr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        if args.len() != 2 {
            return Err(CompileError::new(
                format!("`@convert` expects 2 arguments, got {}", args.len()),
                expr_span,
            ));
        }
        let target_ty = match &args[0] {
            BuiltinArg::RefType { ty, span } => {
                return Err(CompileError::new(
                    format!(
                        "cannot convert to reference type `ref {}`",
                        ty.display_name()
                    ),
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => {
                let ty_name = expr_to_type_name(expr)?;
                self.resolve_type(fn_scope.scope, &ty_name)?
            }
        };
        let value_expr = match &args[1] {
            BuiltinArg::RefType { span, .. } => {
                return Err(CompileError::new(
                    "expected expression, found reference type",
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => expr,
        };
        self.check_conversion_value(fn_scope, target_ty, value_expr, expr_span, reachable)
    }

    fn check_conversion_value(
        &mut self,
        fn_scope: &mut FunctionScope,
        target_ty: TypeId,
        arg: &Expr,
        span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let dst_is_int = self.types.get(target_ty).is_int();
        let dst_is_float = self.types.get(target_ty).is_float();
        let arg_untyped = fn_scope.untyped_kind(arg);
        let arg_hint = if target_ty == TypeId::CHR && arg_untyped == UntypedKind::Int {
            Some(TypeId::UINT)
        } else if (dst_is_int && arg_untyped == UntypedKind::Int)
            || (dst_is_float && arg_untyped == UntypedKind::Float)
        {
            Some(target_ty)
        } else {
            None
        };
        let typed_arg = self.check_expr(fn_scope, arg, arg_hint, reachable)?;
        if typed_arg.ty == TypeId::NEVER {
            return Ok(typed_arg);
        }

        let src_ty = typed_arg.ty;
        let src_type = self.types.get(src_ty);
        let dst_type = self.types.get(target_ty);

        let allowed = src_ty == target_ty
            || (src_type.is_int() && dst_type.is_int())
            || (src_type.is_int() && dst_type.is_float())
            || (src_type.is_float() && dst_type.is_int())
            || (src_type.is_float() && dst_type.is_float())
            || (src_ty == TypeId::CHR && target_ty == TypeId::UINT)
            || (src_ty == TypeId::UINT && target_ty == TypeId::CHR);

        if !allowed {
            return Err(CompileError::new(
                format!(
                    "cannot convert `{}` to `{}`",
                    self.types.display(src_ty),
                    self.types.display(target_ty)
                ),
                span,
            ));
        }

        if src_ty == target_ty {
            return Ok(typed_arg);
        }

        Ok(TypedExpr {
            kind: TypedExprKind::Cast {
                expr: Box::new(typed_arg),
                target: target_ty,
            },
            ty: target_ty,
        })
    }

    fn check_trap_builtin(
        &self,
        args: &[BuiltinArg],
        expr_span: Span,
    ) -> Result<TypedExpr, CompileError> {
        if !args.is_empty() {
            return Err(CompileError::new(
                format!("`@trap` expects 0 arguments, got {}", args.len()),
                expr_span,
            ));
        }
        Ok(TypedExpr {
            kind: TypedExprKind::Trap,
            ty: TypeId::NEVER,
        })
    }

    fn check_hash_builtin(
        &mut self,
        fn_scope: &mut FunctionScope,
        args: &[BuiltinArg],
        expr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let [BuiltinArg::Expr(arg)] = args else {
            return Err(CompileError::new(
                format!("`@hash` expects 1 value argument, got {}", args.len()),
                expr_span,
            ));
        };
        let value = self.check_expr(fn_scope, arg, None, reachable)?;
        let ty = value.ty;
        let operand = if ty == TypeId::NEVER || is_hashable_primitive(ty) {
            value
        } else if let Some(callee) = self.type_contracts.get(&ty).and_then(|c| c.hash) {
            TypedExpr {
                kind: TypedExprKind::Call {
                    callee,
                    args: vec![value],
                },
                ty: TypeId::ULNG,
            }
        } else if matches!(ty, TypeId::FLT | TypeId::DBL) {
            return Err(CompileError::new(
                format!(
                    "cannot hash `{}`: floating-point `==` is not an equivalence (NaN != NaN)",
                    self.types.display(ty)
                ),
                arg.span,
            ));
        } else {
            return Err(CompileError::new(
                format!(
                    "cannot hash values of type `{}`; implement `@Hash` on its module",
                    self.types.display(ty)
                ),
                arg.span,
            ));
        };
        let ty = if operand.ty == TypeId::NEVER {
            TypeId::NEVER
        } else {
            TypeId::ULNG
        };
        Ok(TypedExpr {
            kind: TypedExprKind::Hash(Box::new(operand)),
            ty,
        })
    }

    fn check_cast_builtin(
        &mut self,
        fn_scope: &mut FunctionScope,
        args: &[BuiltinArg],
        expr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        if args.len() != 2 {
            return Err(CompileError::new(
                format!("`@cast` expects 2 arguments, got {}", args.len()),
                expr_span,
            ));
        }
        let (target_ty, ty_span) = match &args[0] {
            BuiltinArg::RefType { ty, span } => {
                return Err(CompileError::new(
                    format!(
                        "cannot cast address to reference type `ref {}`",
                        ty.display_name()
                    ),
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => {
                let ty_name = expr_to_type_name(expr)?;
                (self.resolve_type(fn_scope.scope, &ty_name)?, expr.span)
            }
        };
        if self.types.is_zero_sized(target_ty) {
            return Err(CompileError::new(
                format!(
                    "cannot cast address to zero-sized type `{}`",
                    self.types.display(target_ty)
                ),
                ty_span,
            ));
        }
        let addr_expr = match &args[1] {
            BuiltinArg::RefType { span, .. } => {
                return Err(CompileError::new(
                    "expected address expression, found reference type",
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => expr,
        };
        let target_adr = self.types.adr_of(target_ty);
        let addr_hint = is_pure_null_expr(addr_expr).then_some(target_adr);
        let typed_addr = self.check_expr(fn_scope, addr_expr, addr_hint, reachable)?;
        if typed_addr.ty == TypeId::NEVER {
            return Ok(typed_addr);
        }
        if self.types.as_adr(typed_addr.ty).is_none() {
            return Err(CompileError::new(
                format!(
                    "`@cast` requires an address, found `{}`",
                    self.types.display(typed_addr.ty)
                ),
                addr_expr.span,
            ));
        }
        if typed_addr.ty == target_adr {
            return Ok(typed_addr);
        }
        Ok(TypedExpr {
            kind: TypedExprKind::CastPtr(Box::new(typed_addr)),
            ty: target_adr,
        })
    }

    fn check_stack_builtin(
        &mut self,
        fn_scope: &mut FunctionScope,
        args: &[BuiltinArg],
        expr_span: Span,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        if args.len() != 2 {
            return Err(CompileError::new(
                format!("`@stack` expects 2 arguments, got {}", args.len()),
                expr_span,
            ));
        }
        let (elem_ty, ty_span) = match &args[0] {
            BuiltinArg::RefType { ty, span } => {
                return Err(CompileError::new(
                    format!(
                        "cannot stack-allocate reference type `ref {}`",
                        ty.display_name()
                    ),
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => {
                let ty_name = expr_to_type_name(expr)?;
                (self.resolve_type(fn_scope.scope, &ty_name)?, expr.span)
            }
        };
        if self.types.is_zero_sized(elem_ty) {
            return Err(CompileError::new(
                format!(
                    "cannot stack-allocate zero-sized type `{}`",
                    self.types.display(elem_ty)
                ),
                ty_span,
            ));
        }
        let count_expr = match &args[1] {
            BuiltinArg::RefType { span, .. } => {
                return Err(CompileError::new(
                    "expected count expression, found reference type",
                    *span,
                ));
            }
            BuiltinArg::Expr(expr) => expr,
        };
        let count = self.check_expr(fn_scope, count_expr, Some(TypeId::ULNG), reachable)?;
        if count.ty == TypeId::NEVER {
            return Ok(count);
        }
        self.expect_type(count.ty, TypeId::ULNG, count_expr.span)?;
        Ok(TypedExpr {
            kind: TypedExprKind::StackAlloc {
                elem_ty,
                count: Box::new(count),
            },
            ty: self.types.adr_of(elem_ty),
        })
    }
}
