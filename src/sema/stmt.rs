use crate::diag::CompileError;
use crate::sema::Checker;
use crate::sema::expr::{block_tail_is_null, is_null_expr};
use crate::sema::place::{PlaceOrTemp, unwrap_grouping};
use crate::sema::scope::FunctionScope;
use crate::sema::typed::{
    TypedAssignOp, TypedBlock, TypedExpr, TypedExprKind, TypedForKind, TypedStmt,
};
use crate::syntax::ast::{AssignOp, Block, Expr, ExprKind, ForKind, Stmt};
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
        let result = self.check_block_body(fn_scope, block, expected, reachable);
        fn_scope.pop_scope();
        result
    }

    fn check_discarded_block(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
        reachable: bool,
    ) -> Result<TypedBlock, CompileError> {
        fn_scope.push_scope();
        let result = self.check_discarded_block_body(fn_scope, block, reachable);
        fn_scope.pop_scope();
        result
    }

    fn check_discarded_block_body(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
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
        let (tail, ty) = match &block.tail {
            Some(expr) => {
                let typed = self.check_discarded_expr(fn_scope, expr, reachable && !diverged)?;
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

    fn check_discarded_expr(
        &mut self,
        fn_scope: &mut FunctionScope,
        expr: &Expr,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        // Discarded expressions (statement lines and `for`-loop body tails) must not
        // auto-dereference `ref` values, since the target pointer may be `null`.
        match &expr.kind {
            ExprKind::Call { .. } | ExprKind::MethodCall { .. } => {
                self.check_invocation(fn_scope, expr, reachable)
            }
            ExprKind::Ident(name) => {
                let (id, ty) = self.resolve_local_or_module_err(fn_scope, name, expr.span)?;
                Ok(TypedExpr {
                    kind: TypedExprKind::Local(id),
                    ty,
                })
            }
            ExprKind::FieldAccess { field, .. } if !field.is_adr() => Ok(self
                .check_projection(fn_scope, expr, reachable)?
                .into_expr()),
            ExprKind::Index { .. } => Ok(self
                .check_projection(fn_scope, expr, reachable)?
                .into_expr()),
            ExprKind::Grouping(inner) => self.check_discarded_expr(fn_scope, inner, reachable),
            ExprKind::Block(block) => {
                let typed = self.check_discarded_block(fn_scope, block, reachable)?;
                let ty = typed.ty;
                Ok(TypedExpr {
                    kind: TypedExprKind::Block(typed),
                    ty,
                })
            }
            ExprKind::If {
                condition,
                then_branch,
                else_branch: Some(else_expr),
            } => {
                self.check_discarded_if_else(fn_scope, condition, then_branch, else_expr, reachable)
            }
            _ => self.check_expr(fn_scope, expr, None, reachable),
        }
    }

    fn check_discarded_if_else(
        &mut self,
        fn_scope: &mut FunctionScope,
        condition: &Expr,
        then_branch: &Block,
        else_expr: &Expr,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let typed_cond = self.check_expr(fn_scope, condition, Some(TypeId::BLN), reachable)?;
        self.expect_type(typed_cond.ty, TypeId::BLN, condition.span)?;
        let cond_diverges = typed_cond.ty == TypeId::NEVER;
        let branch_reachable = reachable && !cond_diverges;

        let (mut typed_then, mut typed_else) = if (fn_scope
            .block_tail_is_untyped_numeric(then_branch)
            && !expr_or_block_is_untyped_numeric(fn_scope, else_expr))
            || (block_tail_is_null(then_branch) && !expr_or_block_is_null(else_expr))
        {
            let e = self.check_discarded_expr(fn_scope, else_expr, branch_reachable)?;
            let hint = (e.ty != TypeId::NEVER).then_some(e.ty);
            let t = self.check_block(fn_scope, then_branch, hint, branch_reachable)?;
            (t, e)
        } else {
            let t = self.check_discarded_block(fn_scope, then_branch, branch_reachable)?;
            let e = if expr_or_block_is_null(else_expr)
                || expr_or_block_is_untyped_numeric(fn_scope, else_expr)
            {
                let hint = (t.ty != TypeId::NEVER).then_some(t.ty);
                self.check_expr(fn_scope, else_expr, hint, branch_reachable)?
            } else {
                self.check_discarded_expr(fn_scope, else_expr, branch_reachable)?
            };
            (t, e)
        };

        // If one branch is `ref T` and the other is `T` (e.g. `if c { r } else { 1 }`),
        // dereference the `ref` branch so value-level unification still succeeds.
        if typed_then.ty != typed_else.ty
            && typed_then.ty != TypeId::NEVER
            && typed_else.ty != TypeId::NEVER
        {
            if self.types.as_ref(typed_then.ty) == Some(typed_else.ty)
                && let Some(tail) = typed_then.tail.take()
            {
                let deref_ty = typed_else.ty;
                typed_then.tail = Some(Box::new(TypedExpr {
                    kind: TypedExprKind::Deref(tail),
                    ty: deref_ty,
                }));
                typed_then.ty = deref_ty;
            } else if self.types.as_ref(typed_else.ty) == Some(typed_then.ty) {
                let deref_ty = typed_then.ty;
                typed_else = TypedExpr {
                    kind: TypedExprKind::Deref(Box::new(typed_else)),
                    ty: deref_ty,
                };
            }
        }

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

    pub(super) fn check_block_body(
        &mut self,
        fn_scope: &mut FunctionScope,
        block: &Block,
        expected: Option<TypeId>,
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
        let (tail, ty) = match &block.tail {
            Some(expr) => {
                let typed = self.check_expr(fn_scope, expr, expected, reachable && !diverged)?;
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
                let inner_ty = self.resolve_type(fn_scope.scope, ty)?;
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
                        ty: declared_ty,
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
                    let typed_body = self.check_discarded_block(fn_scope, body, reachable)?;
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
                        self.check_discarded_block(fn_scope, body, reachable && !cond_diverges)?;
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
                    binding,
                    start,
                    end,
                    inclusive,
                } => {
                    let (typed_start, typed_end, loop_ty, bounds_diverge) = match binding {
                        Some(binding) => {
                            let declared_ty = self.resolve_type(fn_scope.scope, &binding.ty)?;
                            let declared_type = self.types.get(declared_ty);
                            if !declared_type.is_int() {
                                return Err(CompileError::new(
                                    format!(
                                        "range loop variable must be an integer type, found `{declared_type}`"
                                    ),
                                    binding.ty.span,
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
                            (typed_start, typed_end, declared_ty, bounds_diverge)
                        }
                        None => {
                            let (typed_start, typed_end) = if fn_scope.is_untyped_numeric(start)
                                && !fn_scope.is_untyped_numeric(end)
                            {
                                let te = self.check_expr(fn_scope, end, None, reachable)?;
                                let hint = (te.ty != TypeId::NEVER
                                    && self.types.get(te.ty).is_int())
                                .then_some(te.ty);
                                let ts = self.check_expr(fn_scope, start, hint, reachable)?;
                                (ts, te)
                            } else {
                                let ts = self.check_expr(fn_scope, start, None, reachable)?;
                                let start_diverges = ts.ty == TypeId::NEVER;
                                let hint = (!start_diverges && self.types.get(ts.ty).is_int())
                                    .then_some(ts.ty);
                                let te = self.check_expr(
                                    fn_scope,
                                    end,
                                    hint,
                                    reachable && !start_diverges,
                                )?;
                                (ts, te)
                            };

                            if typed_start.ty != TypeId::NEVER
                                && !self.types.get(typed_start.ty).is_int()
                            {
                                return Err(CompileError::new(
                                    format!(
                                        "range bounds must be an integer type, found `{}`",
                                        self.types.display(typed_start.ty)
                                    ),
                                    start.span,
                                ));
                            }
                            if typed_end.ty != TypeId::NEVER {
                                if typed_start.ty == TypeId::NEVER {
                                    if !self.types.get(typed_end.ty).is_int() {
                                        return Err(CompileError::new(
                                            format!(
                                                "range bounds must be an integer type, found `{}`",
                                                self.types.display(typed_end.ty)
                                            ),
                                            end.span,
                                        ));
                                    }
                                } else {
                                    self.expect_type(typed_end.ty, typed_start.ty, end.span)?;
                                }
                            }

                            let bounds_diverge =
                                typed_start.ty == TypeId::NEVER || typed_end.ty == TypeId::NEVER;
                            let loop_ty = if typed_start.ty != TypeId::NEVER {
                                typed_start.ty
                            } else if typed_end.ty != TypeId::NEVER {
                                typed_end.ty
                            } else {
                                TypeId::INT
                            };
                            (typed_start, typed_end, loop_ty, bounds_diverge)
                        }
                    };

                    fn_scope.push_scope();
                    let var_local = match binding {
                        Some(binding) => {
                            fn_scope.define_local(&binding.var, loop_ty, binding.var_span)?
                        }
                        None => fn_scope.define_hidden_local(loop_ty),
                    };
                    fn_scope.loop_breaks.push(false);
                    let body_result = self.check_discarded_block_body(
                        fn_scope,
                        body,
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
                let ret_hint = Some(fn_scope.expected_return);
                let (typed_value, ret_ty, ret_span) = match value {
                    Some(expr) => {
                        let typed = self.check_expr(fn_scope, expr, ret_hint, reachable)?;
                        let ty = typed.ty;
                        (Some(typed), ty, expr.span)
                    }
                    None => (None, TypeId::UNIT, *span),
                };

                self.expect_type(ret_ty, fn_scope.expected_return, ret_span)?;

                Ok((TypedStmt::Ret(typed_value), true))
            }
            Stmt::Expr(expr) => {
                let typed = self.check_discarded_expr(fn_scope, expr, reachable)?;
                let diverges = typed.ty == TypeId::NEVER;
                Ok((TypedStmt::Expr(typed), diverges))
            }
        }
    }

    fn check_assign_stmt(
        &mut self,
        fn_scope: &mut FunctionScope,
        target: &Expr,
        op: AssignOp,
        value: &Expr,
        reachable: bool,
    ) -> Result<(TypedStmt, bool), CompileError> {
        let unwrapped = unwrap_grouping(target);
        if let ExprKind::FieldAccess {
            target: base,
            field,
            field_span: adr_span,
        } = &unwrapped.kind
            && field.is_adr()
        {
            reject_inner_adr_in_assign(base)?;
            let ref_slot = self.check_ref_slot_place(fn_scope, base, *adr_span, reachable)?;
            let PlaceOrTemp::Place(ref_slot_place) = ref_slot else {
                self.check_expr(fn_scope, value, None, false)?;
                return Ok((TypedStmt::Expr(ref_slot.into_expr()), true));
            };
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

        reject_inner_adr_in_assign(target)?;
        let target_place = match self.check_place_or_temp(fn_scope, target, reachable)? {
            PlaceOrTemp::Place(place) => place,
            PlaceOrTemp::Temp(expr) if expr.ty == TypeId::NEVER => {
                self.check_expr(fn_scope, value, None, false)?;
                return Ok((TypedStmt::Expr(expr), true));
            }
            PlaceOrTemp::Temp(_) => {
                return Err(CompileError::new("invalid assignment target", target.span));
            }
        };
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

fn expr_or_block_is_null(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Block(block) => block_tail_is_null(block),
        _ => is_null_expr(expr),
    }
}

fn expr_or_block_is_untyped_numeric(fn_scope: &mut FunctionScope, expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Block(block) => fn_scope.block_tail_is_untyped_numeric(block),
        _ => fn_scope.is_untyped_numeric(expr),
    }
}

fn reject_inner_adr_in_assign(mut expr: &Expr) -> Result<(), CompileError> {
    loop {
        match &expr.kind {
            ExprKind::Grouping(inner) => expr = inner,
            ExprKind::FieldAccess {
                target,
                field,
                field_span,
            } => {
                if field.is_adr() {
                    return Err(CompileError::new(
                        "cannot access field on an address",
                        *field_span,
                    ));
                }
                expr = target;
            }
            // Calls (including computed indexing) can refer to a new place.
            _ => return Ok(()),
        }
    }
}
