use std::collections::HashMap;

use crate::diag::{CompileError, Span};
use crate::sema::ScopeCtx;
use crate::sema::typed::TypedLocal;
use crate::syntax::ast::{BinaryOp, Block, Expr, ExprKind, UnaryOp};
use crate::types::{LocalId, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UntypedKind {
    Int,
    Float,
    None,
}

pub(super) struct FunctionScope {
    pub(super) scope: ScopeCtx,
    pub(super) locals: Vec<TypedLocal>,
    scopes: Vec<HashMap<String, LocalId>>,
    pub(super) expected_return: TypeId,
    pub(super) loop_breaks: Vec<bool>,
    untyped_cache: HashMap<Span, UntypedKind>,
}

impl FunctionScope {
    pub(super) fn new(scope: ScopeCtx, expected_return: TypeId) -> Self {
        Self {
            scope,
            locals: Vec::new(),
            scopes: Vec::new(),
            expected_return,
            loop_breaks: Vec::new(),
            untyped_cache: HashMap::new(),
        }
    }

    pub(super) fn untyped_kind(&mut self, expr: &Expr) -> UntypedKind {
        if let Some(&cached) = self.untyped_cache.get(&expr.span) {
            return cached;
        }
        let kind = match &expr.kind {
            ExprKind::IntLit(_) => UntypedKind::Int,
            ExprKind::FloatLit(_) => UntypedKind::Float,
            ExprKind::Grouping(inner) => self.untyped_kind(inner),
            ExprKind::Unary {
                op: UnaryOp::Neg | UnaryOp::Pos,
                operand,
            } => self.untyped_kind(operand),
            ExprKind::Unary {
                op: UnaryOp::BitNot,
                operand,
            } if self.untyped_kind(operand) == UntypedKind::Int => UntypedKind::Int,
            ExprKind::Binary {
                op: BinaryOp::Bitwise(op),
                lhs,
                rhs,
            } if self.untyped_kind(lhs) == UntypedKind::Int
                && (op.is_shift() || self.untyped_kind(rhs) == UntypedKind::Int) =>
            {
                UntypedKind::Int
            }
            ExprKind::Binary {
                op:
                    op @ (BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Rem),
                lhs,
                rhs,
            } => {
                let lk = self.untyped_kind(lhs);
                if lk == UntypedKind::None
                    || (lk == UntypedKind::Float && *op == BinaryOp::Rem)
                    || self.untyped_kind(rhs) != lk
                {
                    UntypedKind::None
                } else {
                    lk
                }
            }
            _ => UntypedKind::None,
        };
        self.untyped_cache.insert(expr.span, kind);
        kind
    }

    pub(super) fn is_untyped_numeric(&mut self, expr: &Expr) -> bool {
        self.untyped_kind(expr) != UntypedKind::None
    }

    pub(super) fn block_tail_is_untyped_numeric(&mut self, block: &Block) -> bool {
        block
            .tail
            .as_deref()
            .is_some_and(|tail| self.is_untyped_numeric(tail))
    }

    pub(super) fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub(super) fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    pub(super) fn define_local(
        &mut self,
        name: &str,
        ty: TypeId,
        span: Span,
    ) -> Result<LocalId, CompileError> {
        let current = self.scopes.last_mut().expect("active lexical scope");
        if current.contains_key(name) {
            return Err(CompileError::new(
                format!("duplicate variable `{name}` in the same scope"),
                span,
            ));
        }
        let id = LocalId::new(self.locals.len() as u32);
        self.locals.push(TypedLocal {
            id,
            name: name.to_string(),
            ty,
        });
        current.insert(name.to_string(), id);
        Ok(id)
    }

    pub(super) fn define_hidden_local(&mut self, ty: TypeId) -> LocalId {
        let id = LocalId::new(self.locals.len() as u32);
        self.locals.push(TypedLocal {
            id,
            name: String::new(),
            ty,
        });
        id
    }

    pub(super) fn resolve_local(
        &self,
        name: &str,
        span: Span,
    ) -> Result<(LocalId, TypeId), CompileError> {
        if let Some((id, ty)) = self.lookup_local(name) {
            return Ok((id, ty));
        }
        Err(CompileError::new(
            format!("undefined variable `{name}`"),
            span,
        ))
    }

    pub(super) fn lookup_local(&self, name: &str) -> Option<(LocalId, TypeId)> {
        for scope in self.scopes.iter().rev() {
            if let Some(&id) = scope.get(name) {
                return Some((id, self.locals[id.index()].ty));
            }
        }
        None
    }
}
