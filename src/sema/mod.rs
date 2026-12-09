mod expr;
mod layout;
mod place;
mod scope;
mod stmt;
pub mod typed;

use std::collections::{HashMap, HashSet};

use crate::diag::{CompileError, Span};
use crate::sema::scope::FunctionScope;
use crate::syntax::ast::{Param, Program, ReturnType};
use crate::types::{Callee, ExternFuncId, FuncId, Type, TypeId, TypeTable};

pub use typed::*;

pub(super) struct FuncSig {
    pub(super) params: Vec<(String, TypeId)>,
    pub(super) return_type: TypeId,
}

pub fn check(program: &Program) -> Result<TypedProgram, CompileError> {
    let mut checker = Checker::new(program);
    checker.check_program()
}

pub(super) struct Checker<'a> {
    pub(super) program: &'a Program,
    pub(super) types: TypeTable,
    pub(super) types_by_name: HashMap<String, TypeId>,
    pub(super) functions_by_name: HashMap<String, Callee>,
    pub(super) extern_functions: Vec<FuncSig>,
    pub(super) functions: Vec<FuncSig>,
}

impl<'a> Checker<'a> {
    fn new(program: &'a Program) -> Self {
        Self {
            program,
            types: TypeTable::new(),
            types_by_name: HashMap::new(),
            functions_by_name: HashMap::new(),
            extern_functions: Vec::new(),
            functions: Vec::new(),
        }
    }

    fn check_program(&mut self) -> Result<TypedProgram, CompileError> {
        // Pass 0: register struct types and compute layouts.
        self.register_types()?;

        // Pass 1a: register all `extern fn` declarations and validate C FFI types.
        let mut typed_externs = Vec::with_capacity(self.program.extern_functions.len());
        for ext in &self.program.extern_functions {
            if ext.name == "main" {
                return Err(CompileError::new(
                    "cannot declare `main` as `extern`",
                    ext.name_span,
                ));
            }
            if ext.name.starts_with("__brief_") {
                return Err(CompileError::new(
                    "cannot declare `extern` function with reserved `__brief_` prefix",
                    ext.name_span,
                ));
            }
            self.check_function_name(&ext.name, ext.name_span)?;
            let params = self.resolve_params(&ext.name, &ext.params)?;
            for ((_, param_ty), param) in params.iter().zip(&ext.params) {
                self.validate_extern_param_type(*param_ty, param.span)?;
            }
            let return_type = self.resolve_return_type(ext.return_type.as_ref())?;
            let ret_span = ext
                .return_type
                .as_ref()
                .map_or(ext.name_span, |ret| ret.span);
            self.validate_extern_return_type(return_type, ret_span)?;

            let id = ExternFuncId::new(self.extern_functions.len() as u32);
            self.functions_by_name
                .insert(ext.name.clone(), Callee::Extern(id));
            let param_types: Vec<TypeId> = params.iter().map(|(_, ty)| *ty).collect();
            self.extern_functions.push(FuncSig {
                params,
                return_type,
            });
            typed_externs.push(TypedExternFunction {
                id,
                name: ext.name.clone(),
                params: param_types,
                return_type,
            });
        }

        // Pass 1b: register all top-level function signatures and validate parameter lists.
        for func in &self.program.functions {
            self.check_function_name(&func.name, func.name_span)?;
            if func.name == "main" && !func.params.is_empty() {
                return Err(CompileError::new(
                    "`main` function cannot take parameters",
                    func.params[0].span,
                ));
            }

            let params = self.resolve_params(&func.name, &func.params)?;
            let return_type = self.resolve_return_type(func.return_type.as_ref())?;

            let id = FuncId::new(self.functions.len() as u32);
            self.functions_by_name
                .insert(func.name.clone(), Callee::Defined(id));
            self.functions.push(FuncSig {
                params,
                return_type,
            });
        }

        let main_id = match self.functions_by_name.get("main").copied() {
            Some(Callee::Defined(id)) => id,
            Some(Callee::Extern(_)) => unreachable!("extern `main` rejected in pass 1a"),
            None => return Err(CompileError::without_span("missing `main` function")),
        };

        let main_ret = self.functions[main_id.index()].return_type;
        if main_ret != TypeId::INT {
            let main_fn = &self.program.functions[main_id.index()];
            let span = main_fn
                .return_type
                .as_ref()
                .map_or(main_fn.name_span, |ty| ty.span);
            return Err(CompileError::new(
                format!(
                    "`main` function must return `int`, got `{}`",
                    self.types.display(main_ret)
                ),
                span,
            ));
        }

        // Pass 2: check all function bodies.
        let mut functions = Vec::with_capacity(self.program.functions.len());
        for idx in 0..self.program.functions.len() {
            let id = FuncId::new(idx as u32);
            functions.push(self.check_function_body(id)?);
        }

        Ok(TypedProgram {
            types: std::mem::take(&mut self.types),
            extern_functions: typed_externs,
            functions,
            main_id,
        })
    }

    fn check_function_name(&self, name: &str, name_span: Span) -> Result<(), CompileError> {
        if self.types.lookup_primitive(name).is_some() {
            return Err(CompileError::new(
                format!("cannot define function with primitive type name `{name}`"),
                name_span,
            ));
        }
        if self.types_by_name.contains_key(name) {
            return Err(CompileError::new(
                format!("cannot define function with type name `{name}`"),
                name_span,
            ));
        }
        if self.functions_by_name.contains_key(name) {
            return Err(CompileError::new(
                format!("duplicate function `{name}`"),
                name_span,
            ));
        }
        Ok(())
    }

    fn resolve_params(
        &mut self,
        func_name: &str,
        params: &[Param],
    ) -> Result<Vec<(String, TypeId)>, CompileError> {
        let mut seen_params = HashSet::new();
        let mut resolved = Vec::with_capacity(params.len());
        for param in params {
            if !seen_params.insert(param.name.as_str()) {
                return Err(CompileError::new(
                    format!(
                        "duplicate parameter `{}` in function `{func_name}`",
                        param.name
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
            resolved.push((param.name.clone(), param_ty));
        }
        Ok(resolved)
    }

    fn resolve_return_type(&mut self, ret: Option<&ReturnType>) -> Result<TypeId, CompileError> {
        match ret {
            Some(ret) => {
                let inner_ty = self.resolve_type(&ret.ty)?;
                if ret.is_ref {
                    self.require_ref_pointee(inner_ty, ret.ty.span)?;
                    Ok(self.types.ref_of(inner_ty))
                } else {
                    Ok(inner_ty)
                }
            }
            None => Ok(TypeId::UNIT),
        }
    }

    fn validate_extern_param_type(&self, ty: TypeId, span: Span) -> Result<(), CompileError> {
        match self.types.get(ty) {
            Type::Byt
            | Type::Bln
            | Type::Sht
            | Type::Usht
            | Type::Int
            | Type::Uint
            | Type::Lng
            | Type::Ulng
            | Type::Flt
            | Type::Dbl
            | Type::Chr => Ok(()),
            Type::Ref(inner) => {
                if *inner == TypeId::STR {
                    Err(CompileError::new(
                        "type `ref str` is not allowed in `extern` function signatures",
                        span,
                    ))
                } else {
                    Ok(())
                }
            }
            Type::Str => Err(CompileError::new(
                "type `str` is not allowed in `extern` function signatures",
                span,
            )),
            Type::Unit => Err(CompileError::new(
                "zero-sized type `[]` is not allowed as an `extern` parameter",
                span,
            )),
            Type::Struct(st) if st.size == 0 => Err(CompileError::new(
                format!(
                    "zero-sized type `{}` is not allowed as an `extern` parameter",
                    st.name
                ),
                span,
            )),
            Type::Struct(st) => Err(CompileError::new(
                format!(
                    "record type `{}` cannot be passed by value in `extern` function signatures; use `ref {}` instead",
                    st.name, st.name
                ),
                span,
            )),
            Type::Never | Type::Adr(_) => unreachable!(
                "internal type `{}` cannot appear in function signatures",
                self.types.display(ty)
            ),
        }
    }

    fn validate_extern_return_type(&self, ty: TypeId, span: Span) -> Result<(), CompileError> {
        match self.types.get(ty) {
            Type::Byt
            | Type::Bln
            | Type::Sht
            | Type::Usht
            | Type::Int
            | Type::Uint
            | Type::Lng
            | Type::Ulng
            | Type::Flt
            | Type::Dbl
            | Type::Chr
            | Type::Unit => Ok(()),
            Type::Ref(inner) => {
                if *inner == TypeId::STR {
                    Err(CompileError::new(
                        "type `ref str` is not allowed in `extern` function signatures",
                        span,
                    ))
                } else {
                    Ok(())
                }
            }
            Type::Str => Err(CompileError::new(
                "type `str` is not allowed in `extern` function signatures",
                span,
            )),
            Type::Struct(st) if st.size == 0 => Err(CompileError::new(
                format!(
                    "zero-sized type `{}` is not allowed in `extern` function signatures",
                    st.name
                ),
                span,
            )),
            Type::Struct(st) => Err(CompileError::new(
                format!(
                    "record type `{}` cannot be returned by value in `extern` function signatures; use `ref {}` instead",
                    st.name, st.name
                ),
                span,
            )),
            Type::Never | Type::Adr(_) => unreachable!(
                "internal type `{}` cannot appear in function signatures",
                self.types.display(ty)
            ),
        }
    }

    fn check_function_body(&mut self, id: FuncId) -> Result<TypedFunction, CompileError> {
        let idx = id.index();
        let func = &self.program.functions[idx];
        let return_type = self.functions[idx].return_type;
        let mut fn_scope = FunctionScope::new(return_type);
        fn_scope.push_scope();

        let param_count = self.functions[idx].params.len();
        for p_idx in 0..param_count {
            let (name, ty) = self.functions[idx].params[p_idx].clone();
            let span = func.params[p_idx].name_span;
            fn_scope.define_local(&name, ty, span)?;
        }

        let body = self.check_block_body(&mut fn_scope, &func.body, Some(return_type), true)?;
        fn_scope.pop_scope();

        if body.ty != return_type && body.ty != TypeId::NEVER {
            return Err(CompileError::new(
                format!(
                    "function `{}` expects return type `{}`, got `{}`",
                    func.name,
                    self.types.display(return_type),
                    self.types.display(body.ty),
                ),
                func.body.span,
            ));
        }

        let mut all_locals = fn_scope.locals;
        let local_count = all_locals.len() as u32;
        let locals = all_locals.split_off(param_count);
        let params = all_locals;

        Ok(TypedFunction {
            id,
            name: func.name.clone(),
            params,
            return_type,
            locals,
            local_count,
            body,
        })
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
