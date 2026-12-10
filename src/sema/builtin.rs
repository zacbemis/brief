use crate::diag::{CompileError, Span};
use crate::sema::expr::is_pure_null_expr;
use crate::sema::scope::{FunctionScope, UntypedKind};
use crate::sema::typed::{TypedExpr, TypedExprKind};
use crate::sema::{Checker, DeclItem};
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
            "convert" => self.check_convert_builtin(fn_scope, args, expr_span, reachable),
            "trap" => self.check_trap_builtin(args, expr_span),
            "cast" => self.check_cast_builtin(fn_scope, args, expr_span, reachable),
            "stack" => self.check_stack_builtin(fn_scope, args, expr_span, reachable),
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
                    match self.lookup_unqualified(fn_scope.scope, name) {
                        Some(DeclItem::Type(id)) => Ok(id),
                        Some(DeclItem::Module(_) | DeclItem::ParamModule(_)) => {
                            Err(CompileError::new(
                                format!("`{name}` is a module, not a type or value"),
                                expr.span,
                            ))
                        }
                        Some(DeclItem::Func(_)) => Err(CompileError::new(
                            format!("`{name}` is a function, not a type or value"),
                            expr.span,
                        )),
                        None => Err(CompileError::new(
                            format!("undefined variable or type `{name}`"),
                            expr.span,
                        )),
                    }
                }
                ExprKind::FieldAccess { .. } => {
                    if let Ok(path) = expr_to_path(expr)
                        && fn_scope.lookup_local(&path.segments[0].name).is_none()
                        && !self.call_target_is_value_expr(fn_scope, expr)
                    {
                        return match self.resolve_qualified_path(fn_scope.scope, &path)? {
                            DeclItem::Type(id) => Ok(id),
                            DeclItem::Module(_) | DeclItem::ParamModule(_) => {
                                Err(CompileError::new(
                                    format!(
                                        "`{}` is a module, not a type or value",
                                        path.display_name()
                                    ),
                                    path.span,
                                ))
                            }
                            DeclItem::Func(_) => Err(CompileError::new(
                                format!(
                                    "`{}` is a function, not a type or value",
                                    path.display_name()
                                ),
                                path.span,
                            )),
                        };
                    }
                    self.check_unevaluated_expr_type(fn_scope, expr, is_align)
                }
                ExprKind::Call { .. } => {
                    if let Ok(path) = expr_to_path(expr)
                        && fn_scope.lookup_local(&path.segments[0].name).is_none()
                        && !self.call_target_is_value_expr(fn_scope, expr)
                    {
                        return Err(CompileError::new(
                            format!("`{}` is a module, not a type or value", path.display_name()),
                            path.span,
                        ));
                    }
                    self.check_unevaluated_expr_type(fn_scope, expr, is_align)
                }
                _ => self.check_unevaluated_expr_type(fn_scope, expr, is_align),
            },
        }
    }

    fn call_target_is_value_expr(&mut self, fn_scope: &FunctionScope, expr: &Expr) -> bool {
        let mut cur = expr;
        loop {
            match &cur.kind {
                ExprKind::FieldAccess { target, .. } => cur = target,
                ExprKind::Call { callee, .. } => {
                    if callee.segments.len() == 1 {
                        let name = &callee.segments[0].name;
                        if fn_scope.lookup_local(name).is_some()
                            || self.types.lookup_primitive(name).is_some()
                        {
                            return true;
                        }
                        return matches!(
                            self.lookup_unqualified(fn_scope.scope, name),
                            Some(DeclItem::Func(_) | DeclItem::Type(_)) | None
                        );
                    }
                    return matches!(
                        self.resolve_qualified_path(fn_scope.scope, callee),
                        Ok(DeclItem::Func(_) | DeclItem::Type(_))
                    );
                }
                _ => return false,
            }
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

    pub(super) fn check_conversion_value(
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
