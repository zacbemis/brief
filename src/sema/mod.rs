mod expr;
mod layout;
mod place;
mod scope;
mod stmt;
pub mod typed;

use std::collections::{HashMap, HashSet};

use crate::diag::{CompileError, Span};
use crate::sema::scope::FunctionScope;
use crate::syntax::ast::Program;
use crate::types::{FuncId, TypeId, TypeTable};

pub use typed::*;

const MAX_INFERENCE_DEPTH: usize = 64;

pub(super) struct FuncSig {
    pub(super) name: String,
    pub(super) params: Vec<(String, TypeId)>,
    pub(super) annotated_return: Option<TypeId>,
}

pub(super) enum CheckState {
    Unchecked,
    InProgress,
    Checked(TypedFunction),
}

pub(super) struct FnRecord {
    pub(super) sig: FuncSig,
    pub(super) state: CheckState,
}

pub fn check(program: &Program) -> Result<TypedProgram, CompileError> {
    let mut checker = Checker::new(program);
    checker.check_program()
}

pub(super) struct Checker<'a> {
    pub(super) program: &'a Program,
    pub(super) types: TypeTable,
    pub(super) types_by_name: HashMap<String, TypeId>,
    pub(super) functions_by_name: HashMap<String, FuncId>,
    pub(super) functions: Vec<FnRecord>,
    inference_depth: usize,
}

impl<'a> Checker<'a> {
    fn new(program: &'a Program) -> Self {
        Self {
            program,
            types: TypeTable::new(),
            types_by_name: HashMap::new(),
            functions_by_name: HashMap::new(),
            functions: Vec::new(),
            inference_depth: 0,
        }
    }

    fn check_program(&mut self) -> Result<TypedProgram, CompileError> {
        // Pass 0: register struct types and compute layouts.
        self.register_types()?;

        // Pass 1: register all top-level function signatures and validate parameter lists.
        for func in &self.program.functions {
            if self.types.lookup_primitive(&func.name).is_some() {
                return Err(CompileError::new(
                    format!(
                        "cannot define function with primitive type name `{}`",
                        func.name
                    ),
                    func.name_span,
                ));
            }
            if self.types_by_name.contains_key(&func.name) {
                return Err(CompileError::new(
                    format!("cannot define function with type name `{}`", func.name),
                    func.name_span,
                ));
            }
            if self.functions_by_name.contains_key(&func.name) {
                return Err(CompileError::new(
                    format!("duplicate function `{}`", func.name),
                    func.name_span,
                ));
            }
            if func.name == "main" && !func.params.is_empty() {
                return Err(CompileError::new(
                    "`main` function cannot take parameters",
                    func.params[0].span,
                ));
            }

            let mut seen_params = HashSet::new();
            let mut params = Vec::with_capacity(func.params.len());
            for param in &func.params {
                if !seen_params.insert(param.name.as_str()) {
                    return Err(CompileError::new(
                        format!(
                            "duplicate parameter `{}` in function `{}`",
                            param.name, func.name
                        ),
                        param.name_span,
                    ));
                }
                let inner_ty = self.resolve_type(&param.ty)?;
                let param_ty = if param.is_ref {
                    self.require_ref_pointee(inner_ty, param.ty.span)?;
                    self.types.ref_of(inner_ty)
                } else {
                    inner_ty
                };
                params.push((param.name.clone(), param_ty));
            }

            let annotated_return = match &func.return_type {
                Some(ret) => {
                    let inner_ty = self.resolve_type(&ret.ty)?;
                    if ret.is_ref {
                        self.require_ref_pointee(inner_ty, ret.ty.span)?;
                        Some(self.types.ref_of(inner_ty))
                    } else {
                        Some(inner_ty)
                    }
                }
                None => None,
            };

            let id = FuncId::new(self.functions.len() as u32);
            self.functions_by_name.insert(func.name.clone(), id);
            self.functions.push(FnRecord {
                sig: FuncSig {
                    name: func.name.clone(),
                    params,
                    annotated_return,
                },
                state: CheckState::Unchecked,
            });
        }

        let main_id = self
            .functions_by_name
            .get("main")
            .copied()
            .ok_or_else(|| CompileError::without_span("missing `main` function"))?;

        // Pass 2: check all function bodies (on-demand for inferred return types).
        for idx in 0..self.program.functions.len() {
            let id = FuncId::new(idx as u32);
            self.check_function(id, self.program.functions[idx].name_span)?;
        }

        let main_ret = match &self.functions[main_id.index()].state {
            CheckState::Checked(func) => func.return_type,
            _ => unreachable!("main checked"),
        };
        if main_ret != TypeId::INT {
            let main_fn = &self.program.functions[main_id.index()];
            let span = main_fn
                .return_type
                .as_ref()
                .map_or(main_fn.body.span, |ty| ty.span);
            return Err(CompileError::new(
                format!(
                    "`main` function must return `int`, got `{}`",
                    self.types.display(main_ret)
                ),
                span,
            ));
        }

        let functions = self
            .functions
            .drain(..)
            .map(|record| match record.state {
                CheckState::Checked(func) => func,
                _ => unreachable!("all functions checked"),
            })
            .collect();

        Ok(TypedProgram {
            types: std::mem::take(&mut self.types),
            functions,
            main_id,
        })
    }

    fn check_function(&mut self, id: FuncId, trigger_span: Span) -> Result<TypeId, CompileError> {
        let idx = id.index();
        match &self.functions[idx].state {
            CheckState::Checked(func) => return Ok(func.return_type),
            CheckState::InProgress => {
                if let Some(annotated) = self.functions[idx].sig.annotated_return {
                    return Ok(annotated);
                }
                let name = &self.functions[idx].sig.name;
                return Err(CompileError::new(
                    format!(
                        "cannot infer return type of recursive function `{name}`; add an explicit return type"
                    ),
                    self.program.functions[idx].name_span,
                ));
            }
            CheckState::Unchecked => {}
        }

        self.inference_depth += 1;
        if self.inference_depth > MAX_INFERENCE_DEPTH {
            self.inference_depth -= 1;
            return Err(CompileError::new(
                "function return type inference depth limit exceeded; add an explicit return type",
                trigger_span,
            ));
        }

        self.functions[idx].state = CheckState::InProgress;
        let result = self.check_function_body(id);
        self.inference_depth -= 1;
        result
    }

    fn check_function_body(&mut self, id: FuncId) -> Result<TypeId, CompileError> {
        let idx = id.index();
        let func = &self.program.functions[idx];
        let annotated_return = self.functions[idx].sig.annotated_return;
        let mut fn_scope = FunctionScope::new(annotated_return);
        fn_scope.push_scope();

        let param_count = self.functions[idx].sig.params.len();
        for p_idx in 0..param_count {
            let (name, ty) = self.functions[idx].sig.params[p_idx].clone();
            let span = func.params[p_idx].name_span;
            fn_scope.define_local(&name, ty, span)?;
        }

        let body =
            self.check_block_body(&mut fn_scope, &func.body, annotated_return, true, true)?;
        fn_scope.pop_scope();

        let return_type = match annotated_return {
            Some(expected) => {
                if body.ty != expected && body.ty != TypeId::NEVER {
                    return Err(CompileError::new(
                        format!(
                            "function `{}` expects return type `{}`, got `{}`",
                            func.name,
                            self.types.display(expected),
                            self.types.display(body.ty),
                        ),
                        func.body.span,
                    ));
                }
                expected
            }
            None => {
                let inferred = match (fn_scope.inferred_return, body.ty) {
                    (Some(inferred), TypeId::NEVER) => inferred,
                    (Some(inferred), body_ty) => {
                        self.expect_type(body_ty, inferred, func.body.span)?;
                        inferred
                    }
                    (None, TypeId::NEVER) => TypeId::UNIT,
                    (None, body_ty) => body_ty,
                };
                if self.types.as_adr(inferred).is_some() {
                    return Err(CompileError::new(
                        format!(
                            "cannot return address type `{}` from function `{}`; use an explicit `ref` return type",
                            self.types.display(inferred),
                            func.name
                        ),
                        func.body.span,
                    ));
                }
                inferred
            }
        };

        let mut all_locals = fn_scope.locals;
        let local_count = all_locals.len() as u32;
        let locals = all_locals.split_off(param_count);
        let params = all_locals;

        self.functions[idx].state = CheckState::Checked(TypedFunction {
            id,
            name: func.name.clone(),
            params,
            return_type,
            locals,
            local_count,
            body,
        });

        Ok(return_type)
    }

    pub(super) fn resolve_return_type(
        &mut self,
        id: FuncId,
        call_span: Span,
    ) -> Result<TypeId, CompileError> {
        let idx = id.index();
        if let Some(annotated) = self.functions[idx].sig.annotated_return {
            return Ok(annotated);
        }
        match &self.functions[idx].state {
            CheckState::Checked(func) => Ok(func.return_type),
            CheckState::Unchecked => self.check_function(id, call_span),
            CheckState::InProgress => {
                let name = &self.functions[idx].sig.name;
                Err(CompileError::new(
                    format!(
                        "cannot infer return type of recursive function `{name}`; add an explicit return type"
                    ),
                    call_span,
                ))
            }
        }
    }

    pub(super) fn expect_type(
        &self,
        found: TypeId,
        expected: TypeId,
        span: Span,
    ) -> Result<(), CompileError> {
        if found == expected || found == TypeId::NEVER {
            Ok(())
        } else {
            Err(CompileError::new(
                format!(
                    "expected `{}`, found `{}`",
                    self.types.display(expected),
                    self.types.display(found)
                ),
                span,
            ))
        }
    }
}
