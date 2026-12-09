use crate::diag::CompileError;
use crate::sema::Checker;
use crate::sema::scope::FunctionScope;
use crate::sema::typed::{
    TypedAssignOp, TypedBlock, TypedExpr, TypedExprKind, TypedForKind, TypedStmt,
};
use crate::syntax::ast::{AssignOp, AssignTarget, Block, Expr, ForKind, Stmt};
use crate::types::TypeId;

impl Checker<'_> {
    pub(super) fn check_block(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
        expected: Option<TypeId>,
        reachable: bool,
    ) -> Result<TypedBlock, CompileError> {
        fn_scope.push_scope();
        let result = self.check_block_body(fn_scope, block, expected, false, reachable);
        fn_scope.pop_scope();
        result
    }

    pub(super) fn check_block_body(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
        expected: Option<TypeId>,
        is_fn_body: bool,
        reachable: bool,
    ) -> Result<TypedBlock, CompileError> {
        let mut stmts = Vec::with_capacity(block.stmts.len());
        let mut diverged = false;
        for stmt in &block.stmts {
            let (typed_stmt, stmt_diverges) =
                self.check_stmt(fn_scope, stmt, reachable && !diverged)?;
            if stmt_diverges {
                diverged = true;
            }
            stmts.push(typed_stmt);
        }
        let tail_expected = if is_fn_body {
            expected.or(fn_scope.inferred_return)
        } else {
            expected
        };
        let (tail, ty) = match &block.tail {
            Some(expr) => {
                let typed =
                    self.check_expr(fn_scope, expr, tail_expected, reachable && !diverged)?;
                let ty = if diverged { TypeId::NEVER } else { typed.ty };
                (Some(Box::new(typed)), ty)
            }
            None => (
                None,
                if diverged {
                    TypeId::NEVER
                } else {
                    TypeId::UNIT
                },
            ),
        };
        Ok(TypedBlock { stmts, tail, ty })
    }

    fn check_stmt(
        &mut self,
        fn_scope: &mut FunctionScope,
        stmt: &Stmt,
        reachable: bool,
    ) -> Result<(TypedStmt, bool), CompileError> {
        match stmt {
            Stmt::Let {
                is_ref,
                name,
                name_span,
                ty,
                value,
                ..
            } => {
                let inner_ty = self.resolve_type(ty)?;
                let declared_ty = if *is_ref {
                    self.require_ref_pointee(inner_ty, ty.span)?;
                    self.types.ref_of(inner_ty)
                } else {
                    inner_ty
                };
                // Evaluate initializer before introducing the binding so `let x: int = x`
                // resolves against outer scopes (or errors if undefined).
                let typed_value = self.check_expr(fn_scope, value, Some(declared_ty), reachable)?;
                self.expect_type(typed_value.ty, declared_ty, value.span)?;
                let diverges = typed_value.ty == TypeId::NEVER;
                let local = fn_scope.define_local(name, declared_ty, *name_span)?;
                Ok((
                    TypedStmt::Init {
                        local,
                        value: typed_value,
                    },
                    diverges,
                ))
            }
            Stmt::Assign {
                target, op, value, ..
            } => self.check_assign_stmt(fn_scope, target, *op, value, reachable),
            Stmt::For { kind, body, .. } => match kind {
                ForKind::Infinite => {
                    fn_scope.loop_breaks.push(false);
                    let typed_body = self.check_block(fn_scope, body, None, reachable)?;
                    let broke = fn_scope.loop_breaks.pop().expect("loop break frame");
                    Ok((
                        TypedStmt::For {
                            kind: TypedForKind::Infinite,
                            body: typed_body,
                        },
                        !broke,
                    ))
                }
                ForKind::Cond(cond) => {
                    let typed_cond =
                        self.check_expr(fn_scope, cond, Some(TypeId::BLN), reachable)?;
                    self.expect_type(typed_cond.ty, TypeId::BLN, cond.span)?;
                    let cond_diverges = typed_cond.ty == TypeId::NEVER;
                    fn_scope.loop_breaks.push(false);
                    let typed_body =
                        self.check_block(fn_scope, body, None, reachable && !cond_diverges)?;
                    let _ = fn_scope.loop_breaks.pop();
                    Ok((
                        TypedStmt::For {
                            kind: TypedForKind::Cond(typed_cond),
                            body: typed_body,
                        },
                        cond_diverges,
                    ))
                }
                ForKind::Range {
                    var,
                    var_span,
                    ty,
                    start,
                    end,
                    inclusive,
                } => {
                    let declared_ty = self.resolve_type(ty)?;
                    let declared_type = self.types.get(declared_ty);
                    if !declared_type.is_int() {
                        return Err(CompileError::new(
                            format!(
                                "range loop variable must be an integer type, found `{declared_type}`"
                            ),
                            ty.span,
                        ));
                    }
                    // Check range bounds in the outer scope before binding the loop variable.
                    let typed_start =
                        self.check_expr(fn_scope, start, Some(declared_ty), reachable)?;
                    self.expect_type(typed_start.ty, declared_ty, start.span)?;
                    let start_diverges = typed_start.ty == TypeId::NEVER;
                    let typed_end = self.check_expr(
                        fn_scope,
                        end,
                        Some(declared_ty),
                        reachable && !start_diverges,
                    )?;
                    self.expect_type(typed_end.ty, declared_ty, end.span)?;
                    let bounds_diverge = start_diverges || typed_end.ty == TypeId::NEVER;

                    fn_scope.push_scope();
                    let var_local = fn_scope.define_local(var, declared_ty, *var_span)?;
                    fn_scope.loop_breaks.push(false);
                    let body_result = self.check_block_body(
                        fn_scope,
                        body,
                        None,
                        false,
                        reachable && !bounds_diverge,
                    );
                    let _ = fn_scope.loop_breaks.pop();
                    fn_scope.pop_scope();
                    let typed_body = body_result?;

                    Ok((
                        TypedStmt::For {
                            kind: TypedForKind::Range {
                                var: var_local,
                                start: typed_start,
                                end: typed_end,
                                inclusive: *inclusive,
                            },
                            body: typed_body,
                        },
                        bounds_diverge,
                    ))
                }
            },
            Stmt::Break { span } => {
                let Some(broke) = fn_scope.loop_breaks.last_mut() else {
                    return Err(CompileError::new("`break` outside of a loop", *span));
                };
                if reachable {
                    *broke = true;
                }
                Ok((TypedStmt::Break, true))
            }
            Stmt::Cont { span } => {
                if fn_scope.loop_breaks.is_empty() {
                    return Err(CompileError::new("`cont` outside of a loop", *span));
                }
                Ok((TypedStmt::Cont, true))
            }
            Stmt::Ret { value, span } => {
                let ret_hint = fn_scope.expected_return.or(fn_scope.inferred_return);
                let (typed_value, ret_ty, ret_span) = match value {
                    Some(expr) => {
                        let typed = self.check_expr(fn_scope, expr, ret_hint, reachable)?;
                        let ty = typed.ty;
                        (Some(typed), ty, expr.span)
                    }
                    None => (None, TypeId::UNIT, *span),
                };

                if let Some(expected) = fn_scope.expected_return {
                    self.expect_type(ret_ty, expected, ret_span)?;
                } else if let Some(inferred) = fn_scope.inferred_return {
                    self.expect_type(ret_ty, inferred, ret_span)?;
                } else if ret_ty != TypeId::NEVER {
                    if self.types.as_adr(ret_ty).is_some() {
                        return Err(CompileError::new(
                            format!(
                                "cannot return address type `{}` from function; use an explicit `ref` return type",
                                self.types.display(ret_ty)
                            ),
                            ret_span,
                        ));
                    }
                    fn_scope.inferred_return = Some(ret_ty);
                }

                Ok((TypedStmt::Ret(typed_value), true))
            }
            Stmt::Expr(expr) => {
                let typed = self.check_expr(fn_scope, expr, None, reachable)?;
                let diverges = typed.ty == TypeId::NEVER;
                Ok((TypedStmt::Expr(typed), diverges))
            }
        }
    }

    fn check_assign_stmt(
        &mut self,
        fn_scope: &mut FunctionScope,
        target: &AssignTarget,
        op: AssignOp,
        value: &Expr,
        reachable: bool,
    ) -> Result<(TypedStmt, bool), CompileError> {
        let is_adr_assign = target.fields.last().is_some_and(|(name, _)| name == "adr");

        if is_adr_assign {
            let (_, adr_span) = target.fields.last().unwrap();
            let base_fields = &target.fields[..target.fields.len() - 1];
            for (name, span) in base_fields {
                if name == "adr" {
                    return Err(CompileError::new(
                        "cannot access field on an address",
                        *span,
                    ));
                }
            }

            let ref_slot_place = self.check_ref_slot_place(
                fn_scope,
                &target.base,
                base_fields,
                *adr_span,
                reachable,
            )?;
            let inner_ty = self
                .types
                .as_ref(ref_slot_place.ty)
                .expect("check_ref_slot_place returns ref slot");
            let adr_ty = self.types.adr_of(inner_ty);

            match op {
                AssignOp::Assign => {
                    let typed_value = self.check_expr(fn_scope, value, Some(adr_ty), reachable)?;
                    self.expect_type(typed_value.ty, adr_ty, value.span)?;
                    let diverges = typed_value.ty == TypeId::NEVER;
                    let final_value = if diverges {
                        typed_value
                    } else {
                        TypedExpr {
                            kind: TypedExprKind::CastPtr(Box::new(typed_value)),
                            ty: ref_slot_place.ty,
                        }
                    };
                    return Ok((
                        TypedStmt::Assign {
                            target: ref_slot_place,
                            op: TypedAssignOp::Assign,
                            value: final_value,
                        },
                        diverges,
                    ));
                }
                AssignOp::Add | AssignOp::Sub => {
                    let typed_value =
                        self.check_expr(fn_scope, value, Some(TypeId::LNG), reachable)?;
                    let diverges = typed_value.ty == TypeId::NEVER;
                    if !diverges && !self.types.get(typed_value.ty).is_int() {
                        return Err(CompileError::new(
                            format!(
                                "address arithmetic requires integer offset, found `{}`",
                                self.types.display(typed_value.ty)
                            ),
                            value.span,
                        ));
                    }
                    let elem_size = self.types.get(inner_ty).size();
                    let typed_op = if op == AssignOp::Add {
                        TypedAssignOp::PtrAdd { elem_size }
                    } else {
                        TypedAssignOp::PtrSub { elem_size }
                    };
                    return Ok((
                        TypedStmt::Assign {
                            target: ref_slot_place,
                            op: typed_op,
                            value: typed_value,
                        },
                        diverges,
                    ));
                }
                AssignOp::Mul | AssignOp::Div | AssignOp::Rem => {
                    let op_str = match op {
                        AssignOp::Mul => "*=",
                        AssignOp::Div => "/=",
                        AssignOp::Rem => "%=",
                        _ => unreachable!(),
                    };
                    return Err(CompileError::new(
                        format!(
                            "operator `{op_str}` cannot be applied to address type `{}`",
                            self.types.display(adr_ty)
                        ),
                        target.span,
                    ));
                }
            }
        }

        for (name, span) in &target.fields {
            if name == "adr" {
                return Err(CompileError::new(
                    "cannot access field on an address",
                    *span,
                ));
            }
        }

        let target_place = self.check_assign_value_place(
            fn_scope,
            &target.base,
            &target.fields,
            target.span,
            reachable,
        )?;
        let target_ty = target_place.ty;

        let typed_value = self.check_expr(fn_scope, value, Some(target_ty), reachable)?;
        let diverges = typed_value.ty == TypeId::NEVER;
        let typed_op = match op {
            AssignOp::Assign => {
                self.expect_type(typed_value.ty, target_ty, value.span)?;
                TypedAssignOp::Assign
            }
            AssignOp::Add | AssignOp::Sub | AssignOp::Mul | AssignOp::Div | AssignOp::Rem => {
                let target_type = self.types.get(target_ty);
                if op == AssignOp::Rem {
                    if !target_type.is_int() {
                        return Err(CompileError::new(
                            format!(
                                "operator `%` requires integer type, found `{}`",
                                self.types.display(target_ty)
                            ),
                            target.span,
                        ));
                    }
                } else if !target_type.is_numeric() {
                    return Err(CompileError::new(
                        format!(
                            "expected numeric type, found `{}`",
                            self.types.display(target_ty)
                        ),
                        target.span,
                    ));
                }
                self.expect_type(typed_value.ty, target_ty, value.span)?;
                match op {
                    AssignOp::Add => TypedAssignOp::Add,
                    AssignOp::Sub => TypedAssignOp::Sub,
                    AssignOp::Mul => TypedAssignOp::Mul,
                    AssignOp::Div => TypedAssignOp::Div,
                    AssignOp::Rem => TypedAssignOp::Rem,
                    AssignOp::Assign => unreachable!(),
                }
            }
        };

        Ok((
            TypedStmt::Assign {
                target: target_place,
                op: typed_op,
                value: typed_value,
            },
            diverges,
        ))
    }
}
