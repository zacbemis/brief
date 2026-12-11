use std::collections::{HashMap, HashSet};

use crate::diag::{CompileError, Span};
use crate::sema::place::PlaceOrTemp;
use crate::sema::scope::FunctionScope;
use crate::sema::{
    Checker, FuncEntry, FunctionItem, MAX_INSTANTIATION_DEPTH, ModuleId, ScopeCtx, TypedExpr,
};
use crate::syntax::ast::{ArgGroup, Function, ParamGroup, TypeParam};
use crate::syntax::parser::expr_to_type_name;
use crate::types::{Callee, FuncId, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct GenericFuncId(usize);

#[derive(Default)]
pub(super) struct GenericFunctions<'a> {
    templates: Vec<FuncEntry<'a>>,
    instances: HashMap<(GenericFuncId, Vec<TypeId>), FuncId>,
    specializations: HashMap<FuncId, Specialization>,
}

struct Specialization {
    bindings: HashMap<String, TypeId>,
    depth: u32,
}

impl<'a> Checker<'a> {
    pub(super) fn validate_entry_groups(
        &self,
        module: ModuleId,
        func: &Function,
    ) -> Result<(), CompileError> {
        if !matches!(&func.param_groups[..], [ParamGroup::Values(_)]) {
            let restricted = if module == ModuleId::ROOT && func.name == "main" {
                Some("`main`")
            } else if func.is_contract {
                Some("a contract function")
            } else {
                None
            };
            if let Some(restricted) = restricted {
                return Err(CompileError::new(
                    format!("{restricted} must have a single runtime parameter group"),
                    func.name_span,
                ));
            }
        }
        Ok(())
    }

    pub(super) fn register_function(
        &mut self,
        entry: FuncEntry<'a>,
    ) -> Result<FunctionItem, CompileError> {
        if type_params(entry.decl).next().is_none() {
            let id = FuncId::new(self.func_entries.len() as u32);
            self.func_entries.push(entry);
            return Ok(FunctionItem::Concrete(Callee::Defined(id)));
        }

        let mut seen = HashSet::new();
        for group in &entry.decl.param_groups {
            match group {
                ParamGroup::Types(params) => {
                    for param in params {
                        let name = param.name.as_str();
                        if self.types.lookup_primitive(name).is_some() || name == "Any" {
                            return Err(CompileError::new(
                                format!("cannot use built-in name `{name}` as a type parameter"),
                                param.name_span,
                            ));
                        }
                        check_param_name(&mut seen, &entry.qualified_name, name, param.name_span)?;
                    }
                }
                ParamGroup::Values(params) => {
                    for param in params {
                        check_param_name(
                            &mut seen,
                            &entry.qualified_name,
                            &param.name,
                            param.name_span,
                        )?;
                    }
                }
            }
        }
        let id = GenericFuncId(self.generic_functions.templates.len());
        self.generic_functions.templates.push(entry);
        Ok(FunctionItem::Generic(id))
    }

    pub(super) fn lookup_type_parameter(&self, scope: ScopeCtx, name: &str) -> Option<TypeId> {
        self.generic_functions
            .specializations
            .get(&scope.specialization?)?
            .bindings
            .get(name)
            .copied()
    }

    pub(super) fn instantiation_depth(&self, scope: ScopeCtx) -> u32 {
        match scope.specialization {
            Some(id) => self.generic_functions.specializations[&id].depth,
            None => self.modules[scope.module.index()].instantiation_depth,
        }
    }

    fn specialize_function(
        &mut self,
        caller: ScopeCtx,
        generic: GenericFuncId,
        type_args: Vec<TypeId>,
        span: Span,
    ) -> Result<Callee, CompileError> {
        let key = (generic, type_args);
        if let Some(&id) = self.generic_functions.instances.get(&key) {
            return Ok(Callee::Defined(id));
        }

        let template = &self.generic_functions.templates[generic.0];
        let depth = self
            .instantiation_depth(caller)
            .max(self.instantiation_depth(template.scope))
            + 1;
        if depth > MAX_INSTANTIATION_DEPTH {
            return Err(CompileError::new(
                format!(
                    "function instantiation depth limit ({MAX_INSTANTIATION_DEPTH}) exceeded while instantiating `{}`",
                    template.qualified_name
                ),
                span,
            ));
        }

        let decl = template.decl;
        let id = FuncId::new(self.func_entries.len() as u32);
        let mut scope = template.scope;
        scope.specialization = Some(id);
        let args = key
            .1
            .iter()
            .map(|&ty| self.types.display(ty))
            .collect::<Vec<_>>();
        let bindings = type_params(decl)
            .zip(key.1.iter().copied())
            .map(|(param, ty)| (param.name.clone(), ty))
            .collect();
        self.generic_functions
            .specializations
            .insert(id, Specialization { bindings, depth });
        self.generic_functions.instances.insert(key, id);
        self.func_entries.push(FuncEntry {
            scope,
            qualified_name: format!("{}({})", template.qualified_name, args.join(", ")),
            decl,
        });

        // Signatures are needed now; bodies join the normal queue so recursion can reuse this ID.
        self.flush_func_sigs()?;
        self.flush_contracts()?;
        Ok(Callee::Defined(id))
    }

    pub(super) fn check_grouped_call(
        &mut self,
        fn_scope: &mut FunctionScope,
        item: FunctionItem,
        display_name: impl Fn() -> String,
        groups: &[ArgGroup],
        receiver: Option<(PlaceOrTemp, Span)>,
        reachable: bool,
    ) -> Result<TypedExpr, CompileError> {
        let declared: &'a [ParamGroup] = match item {
            FunctionItem::Concrete(Callee::Defined(id)) => {
                &self.func_entries[id.index()].decl.param_groups[..]
            }
            FunctionItem::Generic(id) => {
                &self.generic_functions.templates[id.0].decl.param_groups[..]
            }
            FunctionItem::Concrete(Callee::Extern(_)) => &[],
        };
        let expected_groups = declared.len().max(1);
        let span = groups[0].span.merge(groups.last().unwrap().span);
        if groups.len() != expected_groups {
            return Err(CompileError::new(
                format!(
                    "function `{}` expects {expected_groups} argument group(s), got {}",
                    display_name(),
                    groups.len()
                ),
                span,
            ));
        }

        let mut type_args = Vec::new();
        let mut needs_receiver = receiver.is_some();
        for (index, group) in groups.iter().enumerate() {
            let count = match declared.get(index) {
                Some(ParamGroup::Types(params)) => {
                    check_group_arity(
                        &display_name,
                        "type argument",
                        params.len(),
                        group.args.len(),
                        group.span,
                    )?;
                    for arg in &group.args {
                        let ty = expr_to_type_name(arg)?;
                        type_args.push(self.resolve_type(fn_scope.scope, &ty)?);
                    }
                    continue;
                }
                Some(ParamGroup::Values(params)) => params.len(),
                None => {
                    let FunctionItem::Concrete(callee) = item else {
                        unreachable!("only extern functions have implicit parameter groups")
                    };
                    self.callee_sig(callee).params.len()
                }
            };
            let supplied = group.args.len() + usize::from(needs_receiver);
            check_group_arity(&display_name, "argument", count, supplied, group.span)?;
            needs_receiver = false;
        }

        if needs_receiver {
            return Err(CompileError::new(
                format!(
                    "function `{}` has no runtime parameter for a receiver",
                    display_name()
                ),
                span,
            ));
        }
        let callee = match item {
            FunctionItem::Concrete(callee) => callee,
            FunctionItem::Generic(id) => {
                self.specialize_function(fn_scope.scope, id, type_args, span)?
            }
        };
        let typed_recv = if let Some((recv, recv_span)) = receiver {
            let expected = self.callee_sig(callee).params[0].1;
            Some(self.coerce_receiver(recv, expected, recv_span)?)
        } else {
            None
        };
        let value_args = groups
            .iter()
            .enumerate()
            .filter(|(index, _)| !matches!(declared.get(*index), Some(ParamGroup::Types(_))))
            .flat_map(|(_, group)| &group.args);
        self.check_call_args(fn_scope, callee, typed_recv, value_args, reachable)
    }
}

fn type_params(func: &Function) -> impl Iterator<Item = &TypeParam> {
    func.param_groups.iter().flat_map(|group| match group {
        ParamGroup::Types(params) => params.iter(),
        ParamGroup::Values(_) => [].iter(),
    })
}

fn check_param_name<'a>(
    seen: &mut HashSet<&'a str>,
    function: &str,
    name: &'a str,
    span: Span,
) -> Result<(), CompileError> {
    if !seen.insert(name) {
        return Err(CompileError::new(
            format!("duplicate parameter `{name}` in function `{function}`"),
            span,
        ));
    }
    Ok(())
}

fn check_group_arity(
    display_name: impl FnOnce() -> String,
    kind: &str,
    expected: usize,
    got: usize,
    span: Span,
) -> Result<(), CompileError> {
    if expected != got {
        return Err(CompileError::new(
            format!(
                "function `{}` expects {expected} {kind}(s), got {got}",
                display_name()
            ),
            span,
        ));
    }
    Ok(())
}
