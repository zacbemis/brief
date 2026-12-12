mod builtin;
mod contracts;
mod expr;
mod function;
mod layout;
mod place;
mod scope;
mod stmt;
pub mod typed;
mod visibility;

use std::collections::{HashMap, HashSet};

use crate::diag::{CompileError, FileId, Span};
use crate::sema::contracts::{ContractEntry, ContractFuncEntry, ContractKind, TypeContracts};
use crate::sema::function::{GenericFuncId, GenericFunctions};
use crate::sema::scope::FunctionScope;
use crate::syntax::ast::{
    ExternFunction, Function, ModuleAliasDecl, ModuleDecl, Param, Path, PathSegment, Program,
    ReturnType, TypeDecl, TypeName, TypeNameKind, UseDecl, Visibility,
};
use crate::types::{Callee, ExternFuncId, FuncId, LocalId, Type, TypeId, TypeTable};

pub use typed::*;

const MAX_INSTANTIATION_DEPTH: u32 = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ModuleId(u32);

impl ModuleId {
    pub(super) const ROOT: Self = Self(0);

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ParamModuleId(u32);

impl ParamModuleId {
    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ScopeCtx {
    pub(super) module: ModuleId,
    pub(super) file: FileId,
    specialization: Option<FuncId>,
}

impl ScopeCtx {
    fn new(module: ModuleId, file: FileId) -> Self {
        Self {
            module,
            file,
            specialization: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FunctionItem {
    Concrete(Callee),
    Generic(GenericFuncId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeclItem {
    Module(ModuleId),
    ParamModule(ParamModuleId),
    Type(TypeId),
    Func(FunctionItem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum UseTarget {
    Module(ModuleId),
    ParamModule(ParamModuleId),
}

impl UseTarget {
    fn as_decl_item(self) -> DeclItem {
        match self {
            Self::Module(id) => DeclItem::Module(id),
            Self::ParamModule(id) => DeclItem::ParamModule(id),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeclKind {
    Module,
    Type,
    Func,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UseLookup {
    Found(DeclItem),
    Pending,
    NotFound,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UseResolution {
    Resolved(UseTarget),
    Pending,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeResolution {
    Resolved(TypeId),
    Pending,
}

pub(super) struct ModuleScope<'a> {
    pub(super) parent: Option<ModuleId>,
    // The declaration name, independent of aliases, qualification and type arguments.
    name: &'a str,
    associated_type: Option<TypeId>,
    pub(super) qualified_name: String,
    declared_files: HashSet<FileId>,
    declared_contracts: HashSet<ContractKind>,
    contract_funcs: HashMap<ContractKind, FuncId>,
    pub(super) items: HashMap<String, DeclItem>,
    private_items: HashSet<String>,
    // Set for instantiations of a parameterized module.
    template: Option<ParamModuleId>,
    pub(super) instantiation_depth: u32,
}

impl ModuleScope<'_> {
    // Inside Box(T), `Box` names this instance and `Box(U)` names another
    // specialization. The local type declaration must not hide the module.
    fn lexical_item(&self, id: ModuleId, name: &str, args: &[TypeName]) -> Option<DeclItem> {
        if self.name == name && self.associated_type.is_some() {
            if !args.is_empty()
                && let Some(pid) = self.template
            {
                return Some(DeclItem::ParamModule(pid));
            }
            return Some(DeclItem::Module(id));
        }
        self.items.get(name).copied()
    }
}

struct ParamModuleTemplate<'a> {
    parent: ModuleId,
    file: FileId,
    qualified_name: String,
    decl: &'a ModuleDecl,
}

struct UseEntry<'a> {
    scope: ScopeCtx,
    decl: &'a UseDecl,
}

struct ModuleAliasEntry<'a> {
    scope: ScopeCtx,
    decl: &'a ModuleAliasDecl,
}

pub(super) struct TypeEntry<'a> {
    pub(super) scope: ScopeCtx,
    pub(super) id: TypeId,
    pub(super) qualified_name: String,
    pub(super) decl: &'a TypeDecl,
}

struct ExternEntry<'a> {
    scope: ScopeCtx,
    id: ExternFuncId,
    qualified_name: String,
    decl: &'a ExternFunction,
}

struct FuncEntry<'a> {
    scope: ScopeCtx,
    qualified_name: String,
    decl: &'a Function,
}

pub(super) struct FuncSig {
    pub(super) params: Vec<(String, TypeId)>,
    pub(super) return_type: TypeId,
}

pub fn check(program: &Program) -> Result<TypedProgram, CompileError> {
    check_programs(std::slice::from_ref(program))
}

pub fn check_programs(programs: &[Program]) -> Result<TypedProgram, CompileError> {
    Checker::new(programs).check_program()
}

pub(super) struct Checker<'a> {
    programs: &'a [Program],
    pub(super) types: TypeTable,
    pub(super) modules: Vec<ModuleScope<'a>>,
    param_modules: Vec<ParamModuleTemplate<'a>>,
    param_instantiations: HashMap<(ParamModuleId, Vec<TypeId>), ModuleId>,
    use_entries: Vec<UseEntry<'a>>,
    module_alias_entries: Vec<ModuleAliasEntry<'a>>,
    file_uses: HashMap<ScopeCtx, HashMap<String, UseTarget>>,
    pub(super) type_entries: Vec<TypeEntry<'a>>,
    pub(super) struct_index_by_id: HashMap<TypeId, usize>,
    type_owner: HashMap<TypeId, ModuleId>,
    type_contracts: HashMap<TypeId, TypeContracts>,
    contract_entries: Vec<ContractEntry<'a>>,
    next_contract_idx: usize,
    contract_func_entries: Vec<ContractFuncEntry>,
    next_contract_func_idx: usize,
    flushing_contracts: bool,
    extern_entries: Vec<ExternEntry<'a>>,
    func_entries: Vec<FuncEntry<'a>>,
    generic_functions: GenericFunctions<'a>,
    extern_sigs_by_symbol: HashMap<String, (Vec<TypeId>, TypeId)>,
    typed_externs: Vec<TypedExternFunction>,
    pub(super) extern_functions: Vec<FuncSig>,
    pub(super) functions: Vec<FuncSig>,
    pub(super) next_layout_idx: usize,
    next_extern_idx: usize,
    next_func_sig_idx: usize,
    resolving_uses: bool,
    layouts_finalized: bool,
    externs_finalized: bool,
    funcs_finalized: bool,
    pub(super) flushing_layouts: bool,
    flushing_externs: bool,
    flushing_funcs: bool,
    active_instantiation_depth: u32,
}

impl<'a> Checker<'a> {
    fn new(programs: &'a [Program]) -> Self {
        Self {
            programs,
            types: TypeTable::new(),
            modules: vec![ModuleScope {
                parent: None,
                name: "",
                associated_type: None,
                qualified_name: String::new(),
                declared_files: HashSet::new(),
                declared_contracts: HashSet::new(),
                contract_funcs: HashMap::new(),
                items: HashMap::new(),
                private_items: HashSet::new(),
                template: None,
                instantiation_depth: 0,
            }],
            param_modules: Vec::new(),
            param_instantiations: HashMap::new(),
            use_entries: Vec::new(),
            module_alias_entries: Vec::new(),
            file_uses: HashMap::new(),
            type_entries: Vec::new(),
            struct_index_by_id: HashMap::new(),
            type_owner: HashMap::new(),
            type_contracts: HashMap::new(),
            contract_entries: Vec::new(),
            next_contract_idx: 0,
            contract_func_entries: Vec::new(),
            next_contract_func_idx: 0,
            flushing_contracts: false,
            extern_entries: Vec::new(),
            func_entries: Vec::new(),
            generic_functions: GenericFunctions::default(),
            extern_sigs_by_symbol: HashMap::new(),
            typed_externs: Vec::new(),
            extern_functions: Vec::new(),
            functions: Vec::new(),
            next_layout_idx: 0,
            next_extern_idx: 0,
            next_func_sig_idx: 0,
            resolving_uses: false,
            layouts_finalized: false,
            externs_finalized: false,
            funcs_finalized: false,
            flushing_layouts: false,
            flushing_externs: false,
            flushing_funcs: false,
            active_instantiation_depth: 0,
        }
    }

    fn check_program(mut self) -> Result<TypedProgram, CompileError> {
        // Pass 0a: build the module tree and register all declarations across all files and modules.
        for program in self.programs {
            self.collect_module_decls(
                ModuleId::ROOT,
                &program.uses,
                &program.module_aliases,
                &program.modules,
                &program.types,
                &program.extern_functions,
                &program.functions,
            )?;
        }

        // Pass 0a.5: validate and resolve module `use` bindings and `mod Alias = ...` declarations.
        self.resolve_uses_and_aliases(0, 0)?;

        // Pass 0b: resolve struct field types, detect cycles, and compute layouts.
        self.flush_type_layouts()?;
        self.layouts_finalized = true;

        // Pass 1a: resolve all `extern fn` signatures and validate C FFI types.
        self.flush_extern_sigs()?;
        self.externs_finalized = true;

        // Pass 1b: resolve all function signatures and validate parameter lists.
        self.flush_func_sigs()?;
        self.funcs_finalized = true;

        self.flush_contracts()?;

        let main_id = match self.modules[ModuleId::ROOT.index()]
            .items
            .get("main")
            .copied()
        {
            Some(DeclItem::Func(FunctionItem::Concrete(Callee::Defined(id)))) => id,
            Some(DeclItem::Func(_)) => {
                unreachable!("extern and generic `main` rejected in pass 0a")
            }
            Some(DeclItem::Module(_) | DeclItem::ParamModule(_) | DeclItem::Type(_)) | None => {
                return Err(CompileError::without_span("missing `main` function"));
            }
        };

        let main_ret = self.functions[main_id.index()].return_type;
        if main_ret != TypeId::INT {
            let main_fn = self.func_entries[main_id.index()].decl;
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

        let main_args = self.validate_main_params(main_id)?;

        // Pass 2: check all function bodies (including any monomorphized during checking).
        let mut functions = Vec::new();
        let mut idx = 0;
        while idx < self.func_entries.len() {
            let id = FuncId::new(idx as u32);
            functions.push(self.check_function_body(id)?);
            idx += 1;
        }

        Ok(TypedProgram {
            types: self.types,
            extern_functions: self.typed_externs,
            functions,
            main_id,
            main_args,
        })
    }

    fn validate_main_params(&self, main_id: FuncId) -> Result<Option<MainArgsSpec>, CompileError> {
        let params = &self.functions[main_id.index()].params;
        if params.is_empty() {
            return Ok(None);
        }
        let main_fn = self.func_entries[main_id.index()].decl;
        let param_ty = params[0].1;
        if let Some(spec) = self.lookup_main_args_spec()
            && param_ty == spec.arr_str_ty
        {
            return Ok(Some(spec));
        }
        Err(CompileError::new(
            format!(
                "`main` parameter must have type `Arr(Str)`, got `{}`",
                self.types.display(param_ty)
            ),
            main_fn.value_params().next().unwrap().span,
        ))
    }

    fn lookup_main_args_spec(&self) -> Option<MainArgsSpec> {
        let &DeclItem::Module(std_mod) = self.modules[ModuleId::ROOT.index()].items.get("std")?
        else {
            return None;
        };
        let &DeclItem::Module(str_mod) = self.modules[std_mod.index()].items.get("Str")? else {
            return None;
        };
        let str_ty = self.modules[str_mod.index()].associated_type?;
        let &DeclItem::Func(FunctionItem::Concrete(Callee::Defined(str_from))) =
            self.modules[str_mod.index()].items.get("from")?
        else {
            return None;
        };
        let str_from_sig = &self.functions[str_from.index()];
        if str_from_sig.params.len() != 2
            || self.types.as_ref(str_from_sig.params[0].1) != Some(TypeId::BYT)
            || str_from_sig.params[1].1 != TypeId::ULNG
            || str_from_sig.return_type != str_ty
        {
            return None;
        }

        let &DeclItem::ParamModule(arr_pid) = self.modules[std_mod.index()].items.get("Arr")?
        else {
            return None;
        };
        let &arr_mod = self.param_instantiations.get(&(arr_pid, vec![str_ty]))?;
        let arr_str_ty = self.modules[arr_mod.index()].associated_type?;
        let &DeclItem::Func(FunctionItem::Concrete(Callee::Defined(arr_from))) =
            self.modules[arr_mod.index()].items.get("from")?
        else {
            return None;
        };
        let arr_from_sig = &self.functions[arr_from.index()];
        if arr_from_sig.params.len() != 2
            || self.types.as_ref(arr_from_sig.params[0].1) != Some(str_ty)
            || arr_from_sig.params[1].1 != TypeId::ULNG
            || arr_from_sig.return_type != arr_str_ty
        {
            return None;
        }

        Some(MainArgsSpec {
            arr_str_ty,
            str_ty,
            str_from,
            arr_from,
        })
    }

    fn flush_extern_sigs(&mut self) -> Result<(), CompileError> {
        self.flushing_externs = true;
        let res = self.flush_extern_sigs_inner();
        self.flushing_externs = false;
        res
    }

    fn flush_extern_sigs_inner(&mut self) -> Result<(), CompileError> {
        while self.next_extern_idx < self.extern_entries.len() {
            let idx = self.next_extern_idx;
            self.next_extern_idx += 1;
            let scope = self.extern_entries[idx].scope;
            let id = self.extern_entries[idx].id;
            let qualified_name = self.extern_entries[idx].qualified_name.clone();
            let ext = self.extern_entries[idx].decl;

            let params = self.resolve_params(scope, &qualified_name, ext.params.iter())?;
            for ((_, param_ty), param) in params.iter().zip(&ext.params) {
                self.validate_extern_param_type(*param_ty, param.span)?;
            }
            let return_type = self.resolve_return_type(scope, ext.return_type.as_ref())?;
            let ret_span = ext
                .return_type
                .as_ref()
                .map_or(ext.name_span, |ret| ret.span);
            self.validate_extern_return_type(return_type, ret_span)?;

            let param_types: Vec<TypeId> = params.iter().map(|(_, ty)| *ty).collect();
            if let Some((prev_params, prev_ret)) = self.extern_sigs_by_symbol.get(&ext.name) {
                if prev_params != &param_types || *prev_ret != return_type {
                    return Err(CompileError::new(
                        format!(
                            "conflicting `extern` declaration for `{}`: signature does not match previous declaration",
                            ext.name
                        ),
                        ext.name_span,
                    ));
                }
            } else {
                self.extern_sigs_by_symbol
                    .insert(ext.name.clone(), (param_types.clone(), return_type));
            }
            self.extern_functions.push(FuncSig {
                params,
                return_type,
            });
            self.typed_externs.push(TypedExternFunction {
                id,
                name: ext.name.clone(),
                params: param_types,
                return_type,
            });
        }
        Ok(())
    }

    fn flush_func_sigs(&mut self) -> Result<(), CompileError> {
        self.flushing_funcs = true;
        let res = self.flush_func_sigs_inner();
        self.flushing_funcs = false;
        res
    }

    fn flush_func_sigs_inner(&mut self) -> Result<(), CompileError> {
        while self.next_func_sig_idx < self.func_entries.len() {
            let idx = self.next_func_sig_idx;
            self.next_func_sig_idx += 1;
            let scope = self.func_entries[idx].scope;
            let qualified_name = self.func_entries[idx].qualified_name.clone();
            let func = self.func_entries[idx].decl;

            if scope.module == ModuleId::ROOT
                && func.name == "main"
                && let Some(extra) = func.value_params().nth(1)
            {
                return Err(CompileError::new(
                    "`main` function can take at most 1 parameter (`args: Arr(Str)`)",
                    extra.span,
                ));
            }

            let params = self.resolve_params(scope, &qualified_name, func.value_params())?;
            let return_type = self.resolve_return_type(scope, func.return_type.as_ref())?;
            self.functions.push(FuncSig {
                params,
                return_type,
            });
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_module_decls(
        &mut self,
        module: ModuleId,
        uses: &'a [UseDecl],
        module_aliases: &'a [ModuleAliasDecl],
        submodules: &'a [ModuleDecl],
        types: &'a [TypeDecl],
        extern_functions: &'a [ExternFunction],
        functions: &'a [Function],
    ) -> Result<(), CompileError> {
        for use_decl in uses {
            self.use_entries.push(UseEntry {
                scope: ScopeCtx::new(module, use_decl.span.file),
                decl: use_decl,
            });
        }

        for alias in module_aliases {
            self.check_decl_name(module, &alias.name, alias.name_span, DeclKind::Module)?;
            self.declare_visibility(module, &alias.name, alias.visibility)?;
            self.module_alias_entries.push(ModuleAliasEntry {
                scope: ScopeCtx::new(module, alias.span.file),
                decl: alias,
            });
        }

        let parent_depth = self.modules[module.index()].instantiation_depth;
        for sub in submodules {
            if !sub.params.is_empty() {
                self.check_decl_name(module, &sub.name, sub.name_span, DeclKind::Module)?;
                self.declare_visibility(module, &sub.name, sub.visibility)?;
                self.validate_param_module_template(sub)?;
                let qualified_name = self.qualify_name(module, &sub.name);
                let pid = ParamModuleId(self.param_modules.len() as u32);
                self.param_modules.push(ParamModuleTemplate {
                    parent: module,
                    file: sub.name_span.file,
                    qualified_name,
                    decl: sub,
                });
                self.modules[module.index()]
                    .items
                    .insert(sub.name.clone(), DeclItem::ParamModule(pid));
                continue;
            }

            let child_id = match self.modules[module.index()].items.get(&sub.name).copied() {
                Some(DeclItem::Module(existing_id)) => {
                    self.check_redeclared_module_visibility(
                        module,
                        &sub.name,
                        sub.visibility,
                        sub.name_span,
                    )?;
                    if !self.modules[existing_id.index()]
                        .declared_files
                        .insert(sub.name_span.file)
                    {
                        return Err(CompileError::new(
                            format!("duplicate module `{}`", sub.name),
                            sub.name_span,
                        ));
                    }
                    existing_id
                }
                _ => {
                    self.check_decl_name(module, &sub.name, sub.name_span, DeclKind::Module)?;
                    self.declare_visibility(module, &sub.name, sub.visibility)?;
                    let qualified_name = self.qualify_name(module, &sub.name);
                    let child_id = ModuleId(self.modules.len() as u32);
                    self.modules.push(ModuleScope {
                        parent: Some(module),
                        name: &sub.name,
                        associated_type: None,
                        qualified_name,
                        declared_files: HashSet::from([sub.name_span.file]),
                        declared_contracts: HashSet::new(),
                        contract_funcs: HashMap::new(),
                        items: HashMap::new(),
                        private_items: HashSet::new(),
                        template: None,
                        instantiation_depth: parent_depth,
                    });
                    self.modules[module.index()]
                        .items
                        .insert(sub.name.clone(), DeclItem::Module(child_id));
                    child_id
                }
            };
            self.collect_contracts(child_id, &sub.contracts)?;
            self.collect_module_decls(
                child_id,
                &sub.uses,
                &sub.module_aliases,
                &sub.modules,
                &sub.types,
                &sub.extern_functions,
                &sub.functions,
            )?;
        }

        for decl in types {
            self.check_decl_name(module, &decl.name, decl.name_span, DeclKind::Type)?;
            self.declare_visibility(module, &decl.name, decl.visibility)?;
            self.check_private_fields_allowed(module, decl.fields.iter().map(|f| f.visibility))?;
            let owner = &self.modules[module.index()];
            let is_associated = decl.name == owner.name;
            let qualified_name = if is_associated {
                owner.qualified_name.clone()
            } else {
                self.qualify_name(module, &decl.name)
            };
            let id = self.types.add_struct(qualified_name.clone());
            self.type_owner.insert(id, module);
            let owner = &mut self.modules[module.index()];
            if is_associated {
                owner.associated_type = Some(id);
            }
            owner.items.insert(decl.name.clone(), DeclItem::Type(id));
            let entry_idx = self.type_entries.len();
            self.struct_index_by_id.insert(id, entry_idx);
            self.type_entries.push(TypeEntry {
                scope: ScopeCtx::new(module, decl.name_span.file),
                id,
                qualified_name,
                decl,
            });
        }

        for ext in extern_functions {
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
            self.check_decl_name(module, &ext.name, ext.name_span, DeclKind::Func)?;
            self.declare_visibility(module, &ext.name, ext.visibility)?;
            let qualified_name = self.qualify_name(module, &ext.name);
            let id = ExternFuncId::new(self.extern_entries.len() as u32);
            self.modules[module.index()].items.insert(
                ext.name.clone(),
                DeclItem::Func(FunctionItem::Concrete(Callee::Extern(id))),
            );
            self.extern_entries.push(ExternEntry {
                scope: ScopeCtx::new(module, ext.name_span.file),
                id,
                qualified_name,
                decl: ext,
            });
        }

        for func in functions {
            self.validate_entry_groups(module, func)?;
            let scope = ScopeCtx::new(module, func.name_span.file);
            if func.is_contract {
                if module == ModuleId::ROOT {
                    return Err(CompileError::new(
                        format!(
                            "contract function `@{}` must be defined inside a module",
                            func.name
                        ),
                        func.name_span,
                    ));
                }
                if let Visibility::Private(span) = func.visibility {
                    return Err(CompileError::new(
                        "contract functions cannot be `priv`; the compiler calls them from any module",
                        span,
                    ));
                }
                let Some(kind) = ContractKind::from_fn_name(&func.name) else {
                    return Err(CompileError::new(
                        format!("unknown contract function `@{}`", func.name),
                        func.name_span,
                    ));
                };
                if self.modules[module.index()]
                    .contract_funcs
                    .contains_key(&kind)
                {
                    return Err(CompileError::new(
                        format!(
                            "duplicate contract function `@{}` in module `{}`",
                            func.name,
                            self.modules[module.index()].qualified_name
                        ),
                        func.name_span,
                    ));
                }
                let qualified_name = self.qualify_name(module, &format!("@{}", func.name));
                let id = FuncId::new(self.func_entries.len() as u32);
                self.modules[module.index()].contract_funcs.insert(kind, id);
                self.contract_func_entries.push(ContractFuncEntry {
                    module,
                    kind,
                    span: func.name_span,
                });
                self.func_entries.push(FuncEntry {
                    scope,
                    qualified_name,
                    decl: func,
                });
                continue;
            }
            self.check_decl_name(module, &func.name, func.name_span, DeclKind::Func)?;
            self.declare_visibility(module, &func.name, func.visibility)?;
            let qualified_name = self.qualify_name(module, &func.name);
            let entry = FuncEntry {
                scope,
                qualified_name,
                decl: func,
            };
            let item = self.register_function(entry)?;
            self.modules[module.index()]
                .items
                .insert(func.name.clone(), DeclItem::Func(item));
        }

        Ok(())
    }

    fn validate_param_module_template(&self, sub: &ModuleDecl) -> Result<(), CompileError> {
        self.validate_template_contracts(sub)?;
        let mut param_names = HashSet::new();
        for param in &sub.params {
            if self.types.lookup_primitive(&param.name).is_some() {
                return Err(CompileError::new(
                    format!(
                        "cannot name type parameter with primitive type name `{}`",
                        param.name
                    ),
                    param.name_span,
                ));
            }
            if param.name == "Any" {
                return Err(CompileError::new(
                    "cannot name type parameter with built-in name `Any`",
                    param.name_span,
                ));
            }
            if !param_names.insert(param.name.as_str()) {
                return Err(CompileError::new(
                    format!(
                        "duplicate type parameter `{}` in module `{}`",
                        param.name, sub.name
                    ),
                    param.name_span,
                ));
            }
            let mut bounds = HashSet::new();
            for bound in &param.bounds {
                if !bounds.insert(ContractKind::parse_bound(bound)?) {
                    return Err(CompileError::new(
                        format!("duplicate bound `@{}` on `{}`", bound.name, param.name),
                        bound.span,
                    ));
                }
            }
        }

        for use_decl in &sub.uses {
            let (bind_name, bind_span) = use_binding(use_decl);
            if param_names.contains(bind_name) {
                return Err(CompileError::new(
                    format!(
                        "`use` binding `{bind_name}` conflicts with type parameter `{bind_name}`"
                    ),
                    bind_span,
                ));
            }
        }
        for alias in &sub.module_aliases {
            if param_names.contains(alias.name.as_str()) {
                return Err(CompileError::new(
                    format!(
                        "cannot define module with type parameter name `{}`",
                        alias.name
                    ),
                    alias.name_span,
                ));
            }
        }
        for child in &sub.modules {
            if param_names.contains(child.name.as_str()) {
                return Err(CompileError::new(
                    format!(
                        "cannot define module with type parameter name `{}`",
                        child.name
                    ),
                    child.name_span,
                ));
            }
        }
        for ty in &sub.types {
            if param_names.contains(ty.name.as_str()) {
                return Err(CompileError::new(
                    format!("cannot define type with type parameter name `{}`", ty.name),
                    ty.name_span,
                ));
            }
        }
        for ext in &sub.extern_functions {
            if param_names.contains(ext.name.as_str()) {
                return Err(CompileError::new(
                    format!(
                        "cannot define function with type parameter name `{}`",
                        ext.name
                    ),
                    ext.name_span,
                ));
            }
        }
        for func in &sub.functions {
            if func.is_contract {
                continue;
            }
            if param_names.contains(func.name.as_str()) {
                return Err(CompileError::new(
                    format!(
                        "cannot define function with type parameter name `{}`",
                        func.name
                    ),
                    func.name_span,
                ));
            }
        }
        Ok(())
    }

    fn resolve_uses_and_aliases(
        &mut self,
        start_uses: usize,
        start_aliases: usize,
    ) -> Result<(), CompileError> {
        let prev_resolving = self.resolving_uses;
        self.resolving_uses = true;
        let res = self.resolve_uses_and_aliases_inner(start_uses, start_aliases);
        self.resolving_uses = prev_resolving;
        res
    }

    fn resolve_uses_and_aliases_inner(
        &mut self,
        start_uses: usize,
        start_aliases: usize,
    ) -> Result<(), CompileError> {
        #[derive(Clone, Copy)]
        enum WorkItem {
            Alias(usize),
            Use(usize),
        }

        let mut pending_aliases: HashMap<ModuleId, HashSet<String>> = HashMap::new();
        let mut pending_uses: HashMap<ScopeCtx, HashSet<String>> = HashMap::new();
        let mut unresolved: Vec<WorkItem> = Vec::new();
        let mut next_alias = start_aliases;
        let mut next_use = start_uses;

        loop {
            while next_alias < self.module_alias_entries.len() {
                let idx = next_alias;
                next_alias += 1;
                let scope = self.module_alias_entries[idx].scope;
                let decl = self.module_alias_entries[idx].decl;
                self.check_decl_name(scope.module, &decl.name, decl.name_span, DeclKind::Module)?;
                if !pending_aliases
                    .entry(scope.module)
                    .or_default()
                    .insert(decl.name.clone())
                {
                    return Err(CompileError::new(
                        format!("duplicate module `{}`", decl.name),
                        decl.name_span,
                    ));
                }
                unresolved.push(WorkItem::Alias(idx));
            }

            while next_use < self.use_entries.len() {
                let idx = next_use;
                next_use += 1;
                let scope = self.use_entries[idx].scope;
                let decl = self.use_entries[idx].decl;
                let (bind_name, bind_span) = use_binding(decl);
                if self.types.lookup_primitive(bind_name).is_some() {
                    return Err(CompileError::new(
                        format!("cannot bind `use` alias with primitive type name `{bind_name}`"),
                        bind_span,
                    ));
                }
                if bind_name == "Any" {
                    return Err(CompileError::new(
                        "cannot bind `use` alias with built-in name `Any`",
                        bind_span,
                    ));
                }
                if let Some(&existing) = self.modules[scope.module.index()].items.get(bind_name) {
                    let existing_kind = match existing {
                        DeclItem::Module(_) | DeclItem::ParamModule(_) => "module",
                        DeclItem::Type(_) => "type",
                        DeclItem::Func(_) => "function",
                    };
                    return Err(CompileError::new(
                        format!(
                            "`use` binding `{bind_name}` conflicts with {existing_kind} `{bind_name}`"
                        ),
                        bind_span,
                    ));
                }
                if pending_aliases
                    .get(&scope.module)
                    .is_some_and(|pending| pending.contains(bind_name))
                {
                    return Err(CompileError::new(
                        format!("`use` binding `{bind_name}` conflicts with module `{bind_name}`"),
                        bind_span,
                    ));
                }
                if self
                    .file_uses
                    .get(&scope)
                    .is_some_and(|uses| uses.contains_key(bind_name))
                    || !pending_uses
                        .entry(scope)
                        .or_default()
                        .insert(bind_name.to_string())
                {
                    return Err(CompileError::new(
                        format!("duplicate `use` binding `{bind_name}`"),
                        bind_span,
                    ));
                }
                unresolved.push(WorkItem::Use(idx));
            }

            if unresolved.is_empty() {
                break;
            }

            let mut next_unresolved = Vec::new();
            let mut made_progress = false;

            for item in unresolved {
                match item {
                    WorkItem::Alias(idx) => {
                        let scope = self.module_alias_entries[idx].scope;
                        let decl = self.module_alias_entries[idx].decl;
                        match self.try_resolve_use_path(
                            scope,
                            &decl.path,
                            true,
                            &pending_uses,
                            &pending_aliases,
                            next_alias,
                        )? {
                            UseResolution::Resolved(target) => {
                                pending_aliases
                                    .get_mut(&scope.module)
                                    .expect("registered pending alias module")
                                    .remove(&decl.name);
                                self.modules[scope.module.index()]
                                    .items
                                    .insert(decl.name.clone(), target.as_decl_item());
                                made_progress = true;
                            }
                            UseResolution::Pending => {
                                next_unresolved.push(item);
                            }
                        }
                    }
                    WorkItem::Use(idx) => {
                        let scope = self.use_entries[idx].scope;
                        let decl = self.use_entries[idx].decl;
                        match self.try_resolve_use_path(
                            scope,
                            &decl.path,
                            false,
                            &pending_uses,
                            &pending_aliases,
                            next_alias,
                        )? {
                            UseResolution::Resolved(target) => {
                                let (bind_name, _) = use_binding(decl);
                                pending_uses
                                    .get_mut(&scope)
                                    .expect("registered pending scope")
                                    .remove(bind_name);
                                self.file_uses
                                    .entry(scope)
                                    .or_default()
                                    .insert(bind_name.to_string(), target);
                                made_progress = true;
                            }
                            UseResolution::Pending => {
                                next_unresolved.push(item);
                            }
                        }
                    }
                }
            }

            if !made_progress
                && next_alias == self.module_alias_entries.len()
                && next_use == self.use_entries.len()
            {
                return match next_unresolved[0] {
                    WorkItem::Use(idx) => {
                        let first_seg = &self.use_entries[idx].decl.path.segments[0];
                        Err(CompileError::new(
                            format!("cyclic `use` declaration involving `{}`", first_seg.name),
                            first_seg.span,
                        ))
                    }
                    WorkItem::Alias(idx) => {
                        let decl = self.module_alias_entries[idx].decl;
                        Err(CompileError::new(
                            format!("cyclic module alias `{}`", decl.name),
                            decl.name_span,
                        ))
                    }
                };
            }

            unresolved = next_unresolved;
        }

        Ok(())
    }

    fn has_pending_alias(
        &self,
        module: ModuleId,
        name: &str,
        pending_aliases: &HashMap<ModuleId, HashSet<String>>,
        next_unvalidated_alias: usize,
    ) -> bool {
        pending_aliases
            .get(&module)
            .is_some_and(|pending| pending.contains(name))
            || self.module_alias_entries[next_unvalidated_alias..]
                .iter()
                .any(|entry| entry.scope.module == module && entry.decl.name == name)
    }

    fn lookup_for_use(
        &self,
        scope: ScopeCtx,
        segment: &PathSegment,
        pending_uses: &HashMap<ScopeCtx, HashSet<String>>,
        pending_aliases: &HashMap<ModuleId, HashSet<String>>,
        next_unvalidated_alias: usize,
    ) -> UseLookup {
        let name = segment.name.as_str();
        let mut cur = Some(scope.module);
        while let Some(mod_id) = cur {
            let cur_scope = ScopeCtx::new(mod_id, scope.file);
            if let Some(item) =
                self.modules[mod_id.index()].lexical_item(mod_id, name, &segment.type_args)
            {
                return UseLookup::Found(item);
            }
            if self.has_pending_alias(mod_id, name, pending_aliases, next_unvalidated_alias) {
                return UseLookup::Pending;
            }
            if let Some(&used) = self
                .file_uses
                .get(&cur_scope)
                .and_then(|uses| uses.get(name))
            {
                return UseLookup::Found(used.as_decl_item());
            }
            if pending_uses
                .get(&cur_scope)
                .is_some_and(|pending| pending.contains(name))
            {
                return UseLookup::Pending;
            }
            cur = self.modules[mod_id.index()].parent;
        }
        UseLookup::NotFound
    }

    fn try_resolve_type_args_for_use(
        &mut self,
        scope: ScopeCtx,
        type_args: &[TypeName],
        pending_uses: &HashMap<ScopeCtx, HashSet<String>>,
        pending_aliases: &HashMap<ModuleId, HashSet<String>>,
        next_unvalidated_alias: usize,
    ) -> Result<Option<Vec<TypeId>>, CompileError> {
        let mut resolved = Vec::with_capacity(type_args.len());
        for arg in type_args {
            match self.try_resolve_type_for_use(
                scope,
                arg,
                pending_uses,
                pending_aliases,
                next_unvalidated_alias,
            )? {
                TypeResolution::Resolved(ty) => resolved.push(ty),
                TypeResolution::Pending => return Ok(None),
            }
        }
        Ok(Some(resolved))
    }

    fn try_resolve_type_for_use(
        &mut self,
        scope: ScopeCtx,
        ty: &TypeName,
        pending_uses: &HashMap<ScopeCtx, HashSet<String>>,
        pending_aliases: &HashMap<ModuleId, HashSet<String>>,
        next_unvalidated_alias: usize,
    ) -> Result<TypeResolution, CompileError> {
        match &ty.kind {
            TypeNameKind::Unit => Ok(TypeResolution::Resolved(TypeId::UNIT)),
            TypeNameKind::Path(path) => {
                let last = path.segments.last().unwrap();
                let (item, qualifier) = if path.segments.len() == 1 {
                    if let Some(prim) = self.types.lookup_primitive(&last.name) {
                        if !last.type_args.is_empty() {
                            return Err(CompileError::new(
                                format!(
                                    "primitive type `{}` does not take type arguments",
                                    last.name
                                ),
                                last.span,
                            ));
                        }
                        return Ok(TypeResolution::Resolved(prim));
                    }
                    if last.name == "Any" {
                        return Err(CompileError::new(
                            "`Any` can only be used as a type parameter constraint",
                            ty.span,
                        ));
                    }
                    let item = match self.lookup_for_use(
                        scope,
                        last,
                        pending_uses,
                        pending_aliases,
                        next_unvalidated_alias,
                    ) {
                        UseLookup::Pending => return Ok(TypeResolution::Pending),
                        UseLookup::Found(item) => item,
                        UseLookup::NotFound => {
                            return Err(CompileError::new(
                                format!("unknown type `{}`", last.name),
                                ty.span,
                            ));
                        }
                    };
                    (item, None)
                } else {
                    let prefix_len = path.segments.len() - 1;
                    let cur_mod = match self.try_resolve_module_prefix_for_use(
                        scope,
                        &path.segments[..prefix_len],
                        pending_uses,
                        pending_aliases,
                        next_unvalidated_alias,
                    )? {
                        Some(id) => id,
                        None => return Ok(TypeResolution::Pending),
                    };
                    self.check_item_access(scope, cur_mod, &last.name, last.span)?;
                    let item = match self.modules[cur_mod.index()].items.get(&last.name).copied() {
                        Some(item) => item,
                        None => {
                            if self.has_pending_alias(
                                cur_mod,
                                &last.name,
                                pending_aliases,
                                next_unvalidated_alias,
                            ) {
                                return Ok(TypeResolution::Pending);
                            }
                            let cur_qname = &self.modules[cur_mod.index()].qualified_name;
                            return Err(CompileError::new(
                                format!("no item `{}` in module `{cur_qname}`", last.name),
                                last.span,
                            ));
                        }
                    };
                    (item, Some(cur_mod))
                };
                let item = if let DeclItem::ParamModule(pid) = item
                    && !last.type_args.is_empty()
                {
                    let Some(type_args) = self.try_resolve_type_args_for_use(
                        scope,
                        &last.type_args,
                        pending_uses,
                        pending_aliases,
                        next_unvalidated_alias,
                    )?
                    else {
                        return Ok(TypeResolution::Pending);
                    };
                    DeclItem::Module(
                        self.instantiate_param_module(scope, pid, type_args, last.span)?,
                    )
                } else {
                    self.reject_item_type_args(qualifier, last, item)?;
                    item
                };
                self.type_from_item(scope, item, path, ty.span, "")
                    .map(TypeResolution::Resolved)
            }
        }
    }

    fn try_resolve_module_prefix_for_use(
        &mut self,
        scope: ScopeCtx,
        segments: &[PathSegment],
        pending_uses: &HashMap<ScopeCtx, HashSet<String>>,
        pending_aliases: &HashMap<ModuleId, HashSet<String>>,
        next_unvalidated_alias: usize,
    ) -> Result<Option<ModuleId>, CompileError> {
        let first = &segments[0];
        let mut cur_mod = match self.lookup_for_use(
            scope,
            first,
            pending_uses,
            pending_aliases,
            next_unvalidated_alias,
        ) {
            UseLookup::Pending => return Ok(None),
            UseLookup::Found(DeclItem::Module(id)) => {
                if !first.type_args.is_empty() {
                    return Err(CompileError::new(
                        format!("module `{}` does not take type arguments", first.name),
                        first.span,
                    ));
                }
                id
            }
            UseLookup::Found(DeclItem::ParamModule(pid)) => {
                if first.type_args.is_empty() {
                    return Err(CompileError::new(
                        format!("module `{}` requires type arguments", first.name),
                        first.span,
                    ));
                }
                let Some(type_args) = self.try_resolve_type_args_for_use(
                    scope,
                    &first.type_args,
                    pending_uses,
                    pending_aliases,
                    next_unvalidated_alias,
                )?
                else {
                    return Ok(None);
                };
                self.instantiate_param_module(scope, pid, type_args, first.span)?
            }
            UseLookup::Found(DeclItem::Type(ty_id)) => {
                return Err(CompileError::new(
                    format!("`{}` is a type, not a module", self.types.display(ty_id)),
                    first.span,
                ));
            }
            UseLookup::Found(DeclItem::Func(_)) => {
                return Err(CompileError::new(
                    format!("`{}` is a function, not a module", first.name),
                    first.span,
                ));
            }
            UseLookup::NotFound => {
                if self.types.lookup_primitive(&first.name).is_some() {
                    return Err(CompileError::new(
                        format!("primitive type `{}` is not a module", first.name),
                        first.span,
                    ));
                }
                return Err(CompileError::new(
                    format!("unknown module `{}`", first.name),
                    first.span,
                ));
            }
        };

        for seg in &segments[1..] {
            self.check_item_access(scope, cur_mod, &seg.name, seg.span)?;
            let cur_qname = self.modules[cur_mod.index()].qualified_name.clone();
            match self.modules[cur_mod.index()].items.get(&seg.name).copied() {
                Some(DeclItem::Module(next_mod)) => {
                    if !seg.type_args.is_empty() {
                        return Err(CompileError::new(
                            format!(
                                "module `{cur_qname}.{}` does not take type arguments",
                                seg.name
                            ),
                            seg.span,
                        ));
                    }
                    cur_mod = next_mod;
                }
                Some(DeclItem::ParamModule(pid)) => {
                    if seg.type_args.is_empty() {
                        return Err(CompileError::new(
                            format!("module `{cur_qname}.{}` requires type arguments", seg.name),
                            seg.span,
                        ));
                    }
                    let Some(type_args) = self.try_resolve_type_args_for_use(
                        scope,
                        &seg.type_args,
                        pending_uses,
                        pending_aliases,
                        next_unvalidated_alias,
                    )?
                    else {
                        return Ok(None);
                    };
                    cur_mod = self.instantiate_param_module(scope, pid, type_args, seg.span)?;
                }
                Some(DeclItem::Type(ty_id)) => {
                    return Err(CompileError::new(
                        format!("`{}` is a type, not a module", self.types.display(ty_id)),
                        seg.span,
                    ));
                }
                Some(DeclItem::Func(_)) => {
                    return Err(CompileError::new(
                        format!("`{cur_qname}.{}` is a function, not a module", seg.name),
                        seg.span,
                    ));
                }
                None => {
                    if self.has_pending_alias(
                        cur_mod,
                        &seg.name,
                        pending_aliases,
                        next_unvalidated_alias,
                    ) {
                        return Ok(None);
                    }
                    return Err(CompileError::new(
                        format!("no module `{}` in module `{cur_qname}`", seg.name),
                        seg.span,
                    ));
                }
            }
        }

        Ok(Some(cur_mod))
    }

    fn try_resolve_use_path(
        &mut self,
        scope: ScopeCtx,
        path: &Path,
        is_alias: bool,
        pending_uses: &HashMap<ScopeCtx, HashSet<String>>,
        pending_aliases: &HashMap<ModuleId, HashSet<String>>,
        next_unvalidated_alias: usize,
    ) -> Result<UseResolution, CompileError> {
        let last_idx = path.segments.len() - 1;
        let last = &path.segments[last_idx];
        let (target_item, qualifier) = if path.segments.len() == 1 {
            match self.lookup_for_use(
                scope,
                last,
                pending_uses,
                pending_aliases,
                next_unvalidated_alias,
            ) {
                UseLookup::Pending => return Ok(UseResolution::Pending),
                UseLookup::Found(item) => (item, None),
                UseLookup::NotFound => {
                    if self.types.lookup_primitive(&last.name).is_some() {
                        let msg = if is_alias {
                            format!("cannot alias primitive type `{}` as a module", last.name)
                        } else {
                            format!(
                                "cannot `use` primitive type `{}`; `use` only binds modules",
                                last.name
                            )
                        };
                        return Err(CompileError::new(msg, last.span));
                    }
                    return Err(CompileError::new(
                        format!("unknown module `{}`", last.name),
                        last.span,
                    ));
                }
            }
        } else {
            let Some(cur_mod) = self.try_resolve_module_prefix_for_use(
                scope,
                &path.segments[..last_idx],
                pending_uses,
                pending_aliases,
                next_unvalidated_alias,
            )?
            else {
                return Ok(UseResolution::Pending);
            };
            self.check_item_access(scope, cur_mod, &last.name, last.span)?;
            let cur_qname = self.modules[cur_mod.index()].qualified_name.clone();
            match self.modules[cur_mod.index()].items.get(&last.name).copied() {
                Some(item) => (item, Some(cur_qname)),
                None => {
                    if self.has_pending_alias(
                        cur_mod,
                        &last.name,
                        pending_aliases,
                        next_unvalidated_alias,
                    ) {
                        return Ok(UseResolution::Pending);
                    }
                    return Err(CompileError::new(
                        format!("no module `{}` in module `{cur_qname}`", last.name),
                        last.span,
                    ));
                }
            }
        };

        let qual_name = match &qualifier {
            Some(prefix) => format!("{prefix}.{}", last.name),
            None => last.name.clone(),
        };

        match target_item {
            DeclItem::Module(id) => {
                if !last.type_args.is_empty() {
                    return Err(CompileError::new(
                        format!("module `{qual_name}` does not take type arguments"),
                        last.span,
                    ));
                }
                Ok(UseResolution::Resolved(UseTarget::Module(id)))
            }
            DeclItem::ParamModule(pid) => {
                if last.type_args.is_empty() {
                    Ok(UseResolution::Resolved(UseTarget::ParamModule(pid)))
                } else {
                    let Some(type_args) = self.try_resolve_type_args_for_use(
                        scope,
                        &last.type_args,
                        pending_uses,
                        pending_aliases,
                        next_unvalidated_alias,
                    )?
                    else {
                        return Ok(UseResolution::Pending);
                    };
                    let inst_mod =
                        self.instantiate_param_module(scope, pid, type_args, last.span)?;
                    Ok(UseResolution::Resolved(UseTarget::Module(inst_mod)))
                }
            }
            DeclItem::Type(ty_id) => {
                let msg = if is_alias {
                    format!(
                        "cannot alias type `{}` as a module",
                        self.types.display(ty_id)
                    )
                } else {
                    format!(
                        "cannot `use` type `{}`; `use` only binds modules",
                        self.types.display(ty_id)
                    )
                };
                Err(CompileError::new(msg, last.span))
            }
            DeclItem::Func(_) => {
                let msg = if is_alias {
                    format!("cannot alias function `{qual_name}` as a module")
                } else {
                    format!("cannot `use` function `{qual_name}`; `use` only binds modules")
                };
                Err(CompileError::new(msg, last.span))
            }
        }
    }

    fn check_type_arg_bounds(
        &self,
        pid: ParamModuleId,
        type_args: &[TypeId],
        call_span: Span,
    ) -> Result<(), CompileError> {
        let template = &self.param_modules[pid.index()];
        for (param, &ty) in template.decl.params.iter().zip(type_args) {
            for bound in &param.bounds {
                let kind = ContractKind::parse_bound(bound)?;
                if ty == TypeId::NEVER || self.satisfies_bound(ty, kind) {
                    continue;
                }
                return Err(CompileError::new(
                    format!(
                        "`{}` does not satisfy `@{}` required by type parameter `{}` of `{}`",
                        self.types.display(ty),
                        kind.contract_name(),
                        param.name,
                        template.qualified_name,
                    ),
                    call_span,
                ));
            }
        }
        Ok(())
    }

    pub(super) fn instantiate_param_module(
        &mut self,
        caller_scope: ScopeCtx,
        pid: ParamModuleId,
        type_args: Vec<TypeId>,
        call_span: Span,
    ) -> Result<ModuleId, CompileError> {
        let expected = self.param_modules[pid.index()].decl.params.len();
        if type_args.len() != expected {
            let qname = &self.param_modules[pid.index()].qualified_name;
            return Err(CompileError::new(
                format!(
                    "module `{qname}` expects {expected} type argument(s), got {}",
                    type_args.len()
                ),
                call_span,
            ));
        }

        let key = (pid, type_args.clone());
        if let Some(&existing) = self.param_instantiations.get(&key) {
            return Ok(existing);
        }
        self.check_type_arg_bounds(pid, &type_args, call_span)?;

        let caller_depth = self.instantiation_depth(caller_scope);
        let next_depth = caller_depth + 1;
        if next_depth > MAX_INSTANTIATION_DEPTH
            || self.active_instantiation_depth >= MAX_INSTANTIATION_DEPTH
        {
            let qname = &self.param_modules[pid.index()].qualified_name;
            return Err(CompileError::new(
                format!(
                    "module instantiation depth limit ({MAX_INSTANTIATION_DEPTH}) exceeded while instantiating `{qname}`"
                ),
                call_span,
            ));
        }

        let template_parent = self.param_modules[pid.index()].parent;
        let template_file = self.param_modules[pid.index()].file;
        let template_qname = self.param_modules[pid.index()].qualified_name.clone();
        let formatted_args: Vec<String> =
            type_args.iter().map(|&ty| self.types.display(ty)).collect();
        let qualified_name = format!("{template_qname}({})", formatted_args.join(", "));

        let inst_mod = ModuleId(self.modules.len() as u32);
        let decl = self.param_modules[pid.index()].decl;
        let mut items = HashMap::new();
        for (param, &ty_id) in decl.params.iter().zip(&type_args) {
            items.insert(param.name.clone(), DeclItem::Type(ty_id));
        }

        self.modules.push(ModuleScope {
            parent: Some(template_parent),
            name: &decl.name,
            associated_type: None,
            qualified_name,
            declared_files: HashSet::from([template_file]),
            declared_contracts: HashSet::new(),
            contract_funcs: HashMap::new(),
            items,
            private_items: HashSet::new(),
            template: Some(pid),
            instantiation_depth: next_depth,
        });
        // Register before populating body to support recursive references (e.g. Node(T)).
        self.param_instantiations.insert(key, inst_mod);

        self.active_instantiation_depth += 1;
        let populate_res = self.populate_instantiated_module(inst_mod, decl);
        self.active_instantiation_depth -= 1;
        populate_res?;

        self.flush_after_instantiation()?;
        Ok(inst_mod)
    }

    fn populate_instantiated_module(
        &mut self,
        inst_mod: ModuleId,
        decl: &'a ModuleDecl,
    ) -> Result<(), CompileError> {
        let start_uses = self.use_entries.len();
        let start_aliases = self.module_alias_entries.len();
        self.collect_contracts(inst_mod, &decl.contracts)?;
        self.collect_module_decls(
            inst_mod,
            &decl.uses,
            &decl.module_aliases,
            &decl.modules,
            &decl.types,
            &decl.extern_functions,
            &decl.functions,
        )?;
        if !self.resolving_uses
            && (start_uses < self.use_entries.len()
                || start_aliases < self.module_alias_entries.len())
        {
            self.resolve_uses_and_aliases(start_uses, start_aliases)?;
        }
        Ok(())
    }

    fn flush_after_instantiation(&mut self) -> Result<(), CompileError> {
        if self.active_instantiation_depth > 0 || self.resolving_uses || self.flushing_layouts {
            return Ok(());
        }
        if self.layouts_finalized {
            self.flush_type_layouts()?;
        }
        if self.externs_finalized && !self.flushing_externs {
            self.flush_extern_sigs()?;
        }
        if self.funcs_finalized && !self.flushing_externs && !self.flushing_funcs {
            self.flush_func_sigs()?;
            self.flush_contracts()?;
        }
        Ok(())
    }

    fn qualify_name(&self, module: ModuleId, name: &str) -> String {
        let prefix = &self.modules[module.index()].qualified_name;
        if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}.{name}")
        }
    }

    fn check_decl_name(
        &self,
        module: ModuleId,
        name: &str,
        name_span: Span,
        kind: DeclKind,
    ) -> Result<(), CompileError> {
        let kind_label = match kind {
            DeclKind::Module => "module",
            DeclKind::Type => "type",
            DeclKind::Func => "function",
        };
        if self.types.lookup_primitive(name).is_some() {
            return Err(CompileError::new(
                format!("cannot define {kind_label} with primitive type name `{name}`"),
                name_span,
            ));
        }
        if name == "Any" {
            return Err(CompileError::new(
                format!("cannot define {kind_label} with built-in name `Any`"),
                name_span,
            ));
        }
        if let Some(&existing) = self.modules[module.index()].items.get(name) {
            let msg = match (existing, kind) {
                (DeclItem::Module(_) | DeclItem::ParamModule(_), DeclKind::Module) => {
                    format!("duplicate module `{name}`")
                }
                (DeclItem::Type(_), DeclKind::Type) => format!("duplicate type `{name}`"),
                (DeclItem::Func(_), DeclKind::Func) => format!("duplicate function `{name}`"),
                (DeclItem::Module(_) | DeclItem::ParamModule(_), _) => {
                    format!("cannot define {kind_label} with module name `{name}`")
                }
                (DeclItem::Type(_), _) => {
                    format!("cannot define {kind_label} with type name `{name}`")
                }
                (DeclItem::Func(_), _) => {
                    format!("cannot define {kind_label} with function name `{name}`")
                }
            };
            return Err(CompileError::new(msg, name_span));
        }
        Ok(())
    }

    pub(super) fn lookup_unqualified(&self, scope: ScopeCtx, name: &str) -> Option<DeclItem> {
        self.lookup_with_args(scope, name, &[])
    }

    fn lookup_with_args(&self, scope: ScopeCtx, name: &str, args: &[TypeName]) -> Option<DeclItem> {
        if let Some(ty) = self.lookup_type_parameter(scope, name) {
            return Some(DeclItem::Type(ty));
        }
        let mut cur = Some(scope.module);
        while let Some(mod_id) = cur {
            let mod_scope = &self.modules[mod_id.index()];
            if let Some(item) = mod_scope.lexical_item(mod_id, name, args) {
                return Some(item);
            }
            if let Some(&used) = self
                .file_uses
                .get(&ScopeCtx::new(mod_id, scope.file))
                .and_then(|uses| uses.get(name))
            {
                return Some(used.as_decl_item());
            }
            cur = mod_scope.parent;
        }
        None
    }

    fn resolve_type_args(
        &mut self,
        scope: ScopeCtx,
        type_args: &[TypeName],
    ) -> Result<Vec<TypeId>, CompileError> {
        let mut resolved = Vec::with_capacity(type_args.len());
        for arg in type_args {
            resolved.push(self.resolve_type(scope, arg)?);
        }
        Ok(resolved)
    }

    fn resolve_item_type_args(
        &mut self,
        scope: ScopeCtx,
        qualifier: Option<ModuleId>,
        seg: &PathSegment,
        item: DeclItem,
    ) -> Result<DeclItem, CompileError> {
        if let DeclItem::ParamModule(pid) = item
            && !seg.type_args.is_empty()
        {
            let type_args = self.resolve_type_args(scope, &seg.type_args)?;
            let inst_mod = self.instantiate_param_module(scope, pid, type_args, seg.span)?;
            return Ok(DeclItem::Module(inst_mod));
        }
        self.reject_item_type_args(qualifier, seg, item)?;
        Ok(item)
    }

    fn reject_item_type_args(
        &self,
        qualifier: Option<ModuleId>,
        seg: &PathSegment,
        item: DeclItem,
    ) -> Result<(), CompileError> {
        if seg.type_args.is_empty() {
            return Ok(());
        }
        let kind = match item {
            DeclItem::Module(_) | DeclItem::ParamModule(_) => "module",
            DeclItem::Type(_) => "type",
            DeclItem::Func(_) => "function",
        };
        let name = match qualifier {
            Some(module) => self.qualify_name(module, &seg.name),
            None => seg.name.clone(),
        };
        Err(CompileError::new(
            format!("{kind} `{name}` does not take type arguments"),
            seg.span,
        ))
    }

    pub(super) fn resolve_qualified_path(
        &mut self,
        scope: ScopeCtx,
        path: &Path,
    ) -> Result<DeclItem, CompileError> {
        debug_assert!(path.segments.len() >= 2);
        let first = &path.segments[0];
        let mut cur_mod = match self.lookup_with_args(scope, &first.name, &first.type_args) {
            Some(DeclItem::Module(id)) => {
                if !first.type_args.is_empty() {
                    return Err(CompileError::new(
                        format!("module `{}` does not take type arguments", first.name),
                        first.span,
                    ));
                }
                id
            }
            Some(DeclItem::ParamModule(pid)) => {
                if first.type_args.is_empty() {
                    return Err(CompileError::new(
                        format!("module `{}` requires type arguments", first.name),
                        first.span,
                    ));
                }
                let type_args = self.resolve_type_args(scope, &first.type_args)?;
                self.instantiate_param_module(scope, pid, type_args, first.span)?
            }
            Some(DeclItem::Type(ty_id)) => {
                return Err(CompileError::new(
                    format!("`{}` is a type, not a module", self.types.display(ty_id)),
                    first.span,
                ));
            }
            Some(DeclItem::Func(_)) => {
                return Err(CompileError::new(
                    format!("`{}` is a function, not a module", first.name),
                    first.span,
                ));
            }
            None => {
                if self.types.lookup_primitive(&first.name).is_some() {
                    return Err(CompileError::new(
                        format!("primitive type `{}` is not a module", first.name),
                        first.span,
                    ));
                }
                return Err(CompileError::new(
                    format!("unknown module `{}`", first.name),
                    first.span,
                ));
            }
        };

        for seg in &path.segments[1..path.segments.len() - 1] {
            self.check_item_access(scope, cur_mod, &seg.name, seg.span)?;
            let cur_qname = self.modules[cur_mod.index()].qualified_name.clone();
            match self.modules[cur_mod.index()].items.get(&seg.name).copied() {
                Some(DeclItem::Module(next_mod)) => {
                    if !seg.type_args.is_empty() {
                        return Err(CompileError::new(
                            format!(
                                "module `{cur_qname}.{}` does not take type arguments",
                                seg.name
                            ),
                            seg.span,
                        ));
                    }
                    cur_mod = next_mod;
                }
                Some(DeclItem::ParamModule(pid)) => {
                    if seg.type_args.is_empty() {
                        return Err(CompileError::new(
                            format!("module `{cur_qname}.{}` requires type arguments", seg.name),
                            seg.span,
                        ));
                    }
                    let type_args = self.resolve_type_args(scope, &seg.type_args)?;
                    cur_mod = self.instantiate_param_module(scope, pid, type_args, seg.span)?;
                }
                Some(DeclItem::Type(ty_id)) => {
                    return Err(CompileError::new(
                        format!("`{}` is a type, not a module", self.types.display(ty_id)),
                        seg.span,
                    ));
                }
                Some(DeclItem::Func(_)) => {
                    return Err(CompileError::new(
                        format!("`{cur_qname}.{}` is a function, not a module", seg.name),
                        seg.span,
                    ));
                }
                None => {
                    return Err(CompileError::new(
                        format!("no module `{}` in module `{cur_qname}`", seg.name),
                        seg.span,
                    ));
                }
            }
        }

        let last = path.segments.last().unwrap();
        self.check_item_access(scope, cur_mod, &last.name, last.span)?;
        let cur_qname = self.modules[cur_mod.index()].qualified_name.clone();
        let item = self.modules[cur_mod.index()]
            .items
            .get(&last.name)
            .copied()
            .ok_or_else(|| {
                CompileError::new(
                    format!("no item `{}` in module `{cur_qname}`", last.name),
                    last.span,
                )
            })?;

        self.resolve_item_type_args(scope, Some(cur_mod), last, item)
    }

    fn resolve_local_or_module_err(
        &self,
        fn_scope: &FunctionScope,
        name: &str,
        span: Span,
    ) -> Result<(LocalId, TypeId), CompileError> {
        if let Some(found) = fn_scope.lookup_local(name) {
            return Ok(found);
        }
        if matches!(
            self.lookup_unqualified(fn_scope.scope, name),
            Some(DeclItem::Module(_) | DeclItem::ParamModule(_))
        ) {
            return Err(CompileError::new(
                format!("cannot use module `{name}` as a value"),
                span,
            ));
        }
        fn_scope.resolve_local(name, span)
    }

    fn resolve_params<'param>(
        &mut self,
        scope: ScopeCtx,
        func_name: &str,
        params: impl Iterator<Item = &'param Param>,
    ) -> Result<Vec<(String, TypeId)>, CompileError> {
        let mut seen_params = HashSet::new();
        let mut resolved = Vec::new();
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
            let inner_ty = self.resolve_type(scope, &param.ty)?;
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

    fn resolve_return_type(
        &mut self,
        scope: ScopeCtx,
        ret: Option<&ReturnType>,
    ) -> Result<TypeId, CompileError> {
        match ret {
            Some(ret) => {
                let inner_ty = self.resolve_type(scope, &ret.ty)?;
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
            | Type::Chr
            | Type::Ref(_) => Ok(()),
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
            | Type::Unit
            | Type::Ref(_) => Ok(()),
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
        let scope = self.func_entries[idx].scope;
        let qualified_name = self.func_entries[idx].qualified_name.clone();
        let func = self.func_entries[idx].decl;
        let return_type = self.functions[idx].return_type;
        let mut fn_scope = FunctionScope::new(scope, return_type);
        fn_scope.push_scope();

        let param_count = self.functions[idx].params.len();
        for ((name, ty), param) in self.functions[idx].params.iter().zip(func.value_params()) {
            fn_scope.define_local(name, *ty, param.name_span)?;
        }

        let body = if return_type == TypeId::UNIT {
            let mut block = self.check_discarded_block_body(&mut fn_scope, &func.body, true)?;
            if let Some(tail) = block.tail.take() {
                block.stmts.push(TypedStmt::Expr(*tail));
            }
            if block.ty != TypeId::NEVER {
                block.ty = TypeId::UNIT;
            }
            block
        } else {
            self.check_block_body(&mut fn_scope, &func.body, Some(return_type), true)?
        };
        fn_scope.pop_scope();

        if body.ty != return_type && body.ty != TypeId::NEVER {
            return Err(CompileError::new(
                format!(
                    "function `{qualified_name}` expects return type `{}`, got `{}`",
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
            name: qualified_name,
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

fn use_binding(decl: &UseDecl) -> (&str, Span) {
    match &decl.alias {
        Some((name, span)) => (name.as_str(), *span),
        None => {
            let last = decl.path.segments.last().expect("non-empty use path");
            (last.name.as_str(), last.span)
        }
    }
}
