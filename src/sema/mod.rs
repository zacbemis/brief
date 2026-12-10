mod builtin;
mod expr;
mod layout;
mod place;
mod scope;
mod stmt;
pub mod typed;

use std::collections::{HashMap, HashSet};

use crate::diag::{CompileError, FileId, Span};
use crate::sema::scope::FunctionScope;
use crate::syntax::ast::{
    ExternFunction, Function, ModuleDecl, Param, Path, Program, ReturnType, TypeDecl, UseDecl,
};
use crate::types::{Callee, ExternFuncId, FuncId, LocalId, Type, TypeId, TypeTable};

pub use typed::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ModuleId(u32);

impl ModuleId {
    pub(super) const ROOT: Self = Self(0);

    pub(super) fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ScopeCtx {
    pub(super) module: ModuleId,
    pub(super) file: FileId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DeclItem {
    Module(ModuleId),
    Type(TypeId),
    Func(Callee),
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
    Resolved(ModuleId),
    Pending,
}

pub(super) struct ModuleScope {
    pub(super) parent: Option<ModuleId>,
    pub(super) qualified_name: String,
    declared_files: HashSet<FileId>,
    pub(super) items: HashMap<String, DeclItem>,
}

struct UseEntry<'a> {
    scope: ScopeCtx,
    decl: &'a UseDecl,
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
    pub(super) modules: Vec<ModuleScope>,
    use_entries: Vec<UseEntry<'a>>,
    file_uses: HashMap<ScopeCtx, HashMap<String, ModuleId>>,
    pub(super) type_entries: Vec<TypeEntry<'a>>,
    extern_entries: Vec<ExternEntry<'a>>,
    func_entries: Vec<FuncEntry<'a>>,
    pub(super) extern_functions: Vec<FuncSig>,
    pub(super) functions: Vec<FuncSig>,
}

impl<'a> Checker<'a> {
    fn new(programs: &'a [Program]) -> Self {
        Self {
            programs,
            types: TypeTable::new(),
            modules: vec![ModuleScope {
                parent: None,
                qualified_name: String::new(),
                declared_files: HashSet::new(),
                items: HashMap::new(),
            }],
            use_entries: Vec::new(),
            file_uses: HashMap::new(),
            type_entries: Vec::new(),
            extern_entries: Vec::new(),
            func_entries: Vec::new(),
            extern_functions: Vec::new(),
            functions: Vec::new(),
        }
    }

    fn check_program(mut self) -> Result<TypedProgram, CompileError> {
        // Pass 0a: build the module tree and register all declarations across all files and modules.
        for program in self.programs {
            self.collect_module_decls(
                ModuleId::ROOT,
                &program.uses,
                &program.modules,
                &program.types,
                &program.extern_functions,
                &program.functions,
            )?;
        }

        // Pass 0a.5: validate and resolve module `use` bindings into per-(module, file) scopes.
        self.resolve_uses()?;

        // Pass 0b: resolve struct field types, detect cycles, and compute layouts.
        self.register_type_layouts()?;

        // Pass 1a: resolve all `extern fn` signatures and validate C FFI types.
        let mut typed_externs = Vec::with_capacity(self.extern_entries.len());
        let mut extern_sigs_by_symbol: HashMap<String, (Vec<TypeId>, TypeId)> = HashMap::new();
        self.extern_functions.reserve(self.extern_entries.len());
        for idx in 0..self.extern_entries.len() {
            let scope = self.extern_entries[idx].scope;
            let id = self.extern_entries[idx].id;
            let qualified_name = self.extern_entries[idx].qualified_name.clone();
            let ext = self.extern_entries[idx].decl;

            let params = self.resolve_params(scope, &qualified_name, &ext.params)?;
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
            if let Some((prev_params, prev_ret)) = extern_sigs_by_symbol.get(&ext.name) {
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
                extern_sigs_by_symbol.insert(ext.name.clone(), (param_types.clone(), return_type));
            }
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

        // Pass 1b: resolve all function signatures and validate parameter lists.
        self.functions.reserve(self.func_entries.len());
        for idx in 0..self.func_entries.len() {
            let scope = self.func_entries[idx].scope;
            let qualified_name = self.func_entries[idx].qualified_name.clone();
            let func = self.func_entries[idx].decl;

            if scope.module == ModuleId::ROOT && func.name == "main" && !func.params.is_empty() {
                return Err(CompileError::new(
                    "`main` function cannot take parameters",
                    func.params[0].span,
                ));
            }

            let params = self.resolve_params(scope, &qualified_name, &func.params)?;
            let return_type = self.resolve_return_type(scope, func.return_type.as_ref())?;
            self.functions.push(FuncSig {
                params,
                return_type,
            });
        }

        let main_id = match self.modules[ModuleId::ROOT.index()]
            .items
            .get("main")
            .copied()
        {
            Some(DeclItem::Func(Callee::Defined(id))) => id,
            Some(DeclItem::Func(Callee::Extern(_))) => {
                unreachable!("extern `main` rejected in pass 0a")
            }
            Some(DeclItem::Module(_) | DeclItem::Type(_)) | None => {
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

        // Pass 2: check all function bodies.
        let mut functions = Vec::with_capacity(self.func_entries.len());
        for idx in 0..self.func_entries.len() {
            let id = FuncId::new(idx as u32);
            functions.push(self.check_function_body(id)?);
        }

        Ok(TypedProgram {
            types: self.types,
            extern_functions: typed_externs,
            functions,
            main_id,
        })
    }

    fn collect_module_decls(
        &mut self,
        module: ModuleId,
        uses: &'a [UseDecl],
        submodules: &'a [ModuleDecl],
        types: &'a [TypeDecl],
        extern_functions: &'a [ExternFunction],
        functions: &'a [Function],
    ) -> Result<(), CompileError> {
        for use_decl in uses {
            self.use_entries.push(UseEntry {
                scope: ScopeCtx {
                    module,
                    file: use_decl.span.file,
                },
                decl: use_decl,
            });
        }

        for sub in submodules {
            let child_id = match self.modules[module.index()].items.get(&sub.name).copied() {
                Some(DeclItem::Module(existing_id)) => {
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
                    let qualified_name = self.qualify_name(module, &sub.name);
                    let child_id = ModuleId(self.modules.len() as u32);
                    self.modules.push(ModuleScope {
                        parent: Some(module),
                        qualified_name,
                        declared_files: HashSet::from([sub.name_span.file]),
                        items: HashMap::new(),
                    });
                    self.modules[module.index()]
                        .items
                        .insert(sub.name.clone(), DeclItem::Module(child_id));
                    child_id
                }
            };
            self.collect_module_decls(
                child_id,
                &sub.uses,
                &sub.modules,
                &sub.types,
                &sub.extern_functions,
                &sub.functions,
            )?;
        }

        for decl in types {
            self.check_decl_name(module, &decl.name, decl.name_span, DeclKind::Type)?;
            let qualified_name = self.qualify_name(module, &decl.name);
            let id = self.types.add_struct(qualified_name.clone());
            self.modules[module.index()]
                .items
                .insert(decl.name.clone(), DeclItem::Type(id));
            self.type_entries.push(TypeEntry {
                scope: ScopeCtx {
                    module,
                    file: decl.name_span.file,
                },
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
            let qualified_name = self.qualify_name(module, &ext.name);
            let id = ExternFuncId::new(self.extern_entries.len() as u32);
            self.modules[module.index()]
                .items
                .insert(ext.name.clone(), DeclItem::Func(Callee::Extern(id)));
            self.extern_entries.push(ExternEntry {
                scope: ScopeCtx {
                    module,
                    file: ext.name_span.file,
                },
                id,
                qualified_name,
                decl: ext,
            });
        }

        for func in functions {
            self.check_decl_name(module, &func.name, func.name_span, DeclKind::Func)?;
            let qualified_name = self.qualify_name(module, &func.name);
            let id = FuncId::new(self.func_entries.len() as u32);
            self.modules[module.index()]
                .items
                .insert(func.name.clone(), DeclItem::Func(Callee::Defined(id)));
            self.func_entries.push(FuncEntry {
                scope: ScopeCtx {
                    module,
                    file: func.name_span.file,
                },
                qualified_name,
                decl: func,
            });
        }

        Ok(())
    }

    fn resolve_uses(&mut self) -> Result<(), CompileError> {
        let mut pending_names: HashMap<ScopeCtx, HashSet<String>> = HashMap::new();

        for entry in &self.use_entries {
            let (bind_name, bind_span) = use_binding(entry.decl);
            if self.types.lookup_primitive(bind_name).is_some() {
                return Err(CompileError::new(
                    format!("cannot bind `use` alias with primitive type name `{bind_name}`"),
                    bind_span,
                ));
            }
            if let Some(&existing) = self.modules[entry.scope.module.index()]
                .items
                .get(bind_name)
            {
                let existing_kind = match existing {
                    DeclItem::Module(_) => "module",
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
            if !pending_names
                .entry(entry.scope)
                .or_default()
                .insert(bind_name.to_string())
            {
                return Err(CompileError::new(
                    format!("duplicate `use` binding `{bind_name}`"),
                    bind_span,
                ));
            }
        }

        let mut unresolved: Vec<usize> = (0..self.use_entries.len()).collect();
        while !unresolved.is_empty() {
            let mut next_unresolved = Vec::new();
            let mut made_progress = false;

            for idx in unresolved {
                let scope = self.use_entries[idx].scope;
                let decl = self.use_entries[idx].decl;
                match self.try_resolve_use_path(scope, &decl.path, &pending_names)? {
                    UseResolution::Resolved(target_mod) => {
                        let (bind_name, _) = use_binding(decl);
                        pending_names
                            .get_mut(&scope)
                            .expect("registered pending scope")
                            .remove(bind_name);
                        self.file_uses
                            .entry(scope)
                            .or_default()
                            .insert(bind_name.to_string(), target_mod);
                        made_progress = true;
                    }
                    UseResolution::Pending => {
                        next_unresolved.push(idx);
                    }
                }
            }

            if !made_progress {
                let first_idx = next_unresolved[0];
                let first_seg = &self.use_entries[first_idx].decl.path.segments[0];
                return Err(CompileError::new(
                    format!("cyclic `use` declaration involving `{}`", first_seg.name),
                    first_seg.span,
                ));
            }

            unresolved = next_unresolved;
        }

        Ok(())
    }

    fn lookup_for_use(
        &self,
        scope: ScopeCtx,
        name: &str,
        pending_names: &HashMap<ScopeCtx, HashSet<String>>,
    ) -> UseLookup {
        let mut cur = Some(scope.module);
        while let Some(mod_id) = cur {
            let cur_scope = ScopeCtx {
                module: mod_id,
                file: scope.file,
            };
            if let Some(&item) = self.modules[mod_id.index()].items.get(name) {
                return UseLookup::Found(item);
            }
            if let Some(&used_mod) = self
                .file_uses
                .get(&cur_scope)
                .and_then(|uses| uses.get(name))
            {
                return UseLookup::Found(DeclItem::Module(used_mod));
            }
            if pending_names
                .get(&cur_scope)
                .is_some_and(|pending| pending.contains(name))
            {
                return UseLookup::Pending;
            }
            cur = self.modules[mod_id.index()].parent;
        }
        UseLookup::NotFound
    }

    fn try_resolve_use_path(
        &self,
        scope: ScopeCtx,
        path: &Path,
        pending_names: &HashMap<ScopeCtx, HashSet<String>>,
    ) -> Result<UseResolution, CompileError> {
        let first = &path.segments[0];
        let is_single = path.segments.len() == 1;
        let mut cur_mod = match self.lookup_for_use(scope, &first.name, pending_names) {
            UseLookup::Pending => return Ok(UseResolution::Pending),
            UseLookup::Found(DeclItem::Module(id)) => id,
            UseLookup::Found(DeclItem::Type(ty_id)) => {
                let msg = if is_single {
                    format!(
                        "cannot `use` type `{}`; `use` only binds modules",
                        self.types.display(ty_id)
                    )
                } else {
                    format!("`{}` is a type, not a module", self.types.display(ty_id))
                };
                return Err(CompileError::new(msg, first.span));
            }
            UseLookup::Found(DeclItem::Func(_)) => {
                let msg = if is_single {
                    format!(
                        "cannot `use` function `{}`; `use` only binds modules",
                        first.name
                    )
                } else {
                    format!("`{}` is a function, not a module", first.name)
                };
                return Err(CompileError::new(msg, first.span));
            }
            UseLookup::NotFound => {
                if self.types.lookup_primitive(&first.name).is_some() {
                    let msg = if is_single {
                        format!(
                            "cannot `use` primitive type `{}`; `use` only binds modules",
                            first.name
                        )
                    } else {
                        format!("primitive type `{}` is not a module", first.name)
                    };
                    return Err(CompileError::new(msg, first.span));
                }
                return Err(CompileError::new(
                    format!("unknown module `{}`", first.name),
                    first.span,
                ));
            }
        };

        for (idx, seg) in path.segments[1..].iter().enumerate() {
            let is_last = idx + 1 == path.segments.len() - 1;
            let cur_scope = &self.modules[cur_mod.index()];
            match cur_scope.items.get(&seg.name).copied() {
                Some(DeclItem::Module(next_mod)) => cur_mod = next_mod,
                Some(DeclItem::Type(ty_id)) => {
                    let msg = if is_last {
                        format!(
                            "cannot `use` type `{}`; `use` only binds modules",
                            self.types.display(ty_id)
                        )
                    } else {
                        format!("`{}` is a type, not a module", self.types.display(ty_id))
                    };
                    return Err(CompileError::new(msg, seg.span));
                }
                Some(DeclItem::Func(_)) => {
                    let qual = format!("{}.{}", cur_scope.qualified_name, seg.name);
                    let msg = if is_last {
                        format!("cannot `use` function `{qual}`; `use` only binds modules")
                    } else {
                        format!("`{qual}` is a function, not a module")
                    };
                    return Err(CompileError::new(msg, seg.span));
                }
                None => {
                    return Err(CompileError::new(
                        format!(
                            "no module `{}` in module `{}`",
                            seg.name, cur_scope.qualified_name
                        ),
                        seg.span,
                    ));
                }
            }
        }

        Ok(UseResolution::Resolved(cur_mod))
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
        if let Some(&existing) = self.modules[module.index()].items.get(name) {
            let msg = match (existing, kind) {
                (DeclItem::Module(_), DeclKind::Module) => format!("duplicate module `{name}`"),
                (DeclItem::Type(_), DeclKind::Type) => format!("duplicate type `{name}`"),
                (DeclItem::Func(_), DeclKind::Func) => format!("duplicate function `{name}`"),
                (DeclItem::Module(_), _) => {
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
        let mut cur = Some(scope.module);
        while let Some(mod_id) = cur {
            let mod_scope = &self.modules[mod_id.index()];
            if let Some(&item) = mod_scope.items.get(name) {
                return Some(item);
            }
            if let Some(&used_mod) = self
                .file_uses
                .get(&ScopeCtx {
                    module: mod_id,
                    file: scope.file,
                })
                .and_then(|uses| uses.get(name))
            {
                return Some(DeclItem::Module(used_mod));
            }
            cur = mod_scope.parent;
        }
        None
    }

    pub(super) fn resolve_qualified_path(
        &self,
        scope: ScopeCtx,
        path: &Path,
    ) -> Result<DeclItem, CompileError> {
        debug_assert!(path.segments.len() >= 2);
        let first = &path.segments[0];
        let mut cur_mod = match self.lookup_unqualified(scope, &first.name) {
            Some(DeclItem::Module(id)) => id,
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
            let cur_scope = &self.modules[cur_mod.index()];
            match cur_scope.items.get(&seg.name).copied() {
                Some(DeclItem::Module(next_mod)) => cur_mod = next_mod,
                Some(DeclItem::Type(ty_id)) => {
                    return Err(CompileError::new(
                        format!("`{}` is a type, not a module", self.types.display(ty_id)),
                        seg.span,
                    ));
                }
                Some(DeclItem::Func(_)) => {
                    return Err(CompileError::new(
                        format!(
                            "`{}.{}` is a function, not a module",
                            cur_scope.qualified_name, seg.name
                        ),
                        seg.span,
                    ));
                }
                None => {
                    return Err(CompileError::new(
                        format!(
                            "no module `{}` in module `{}`",
                            seg.name, cur_scope.qualified_name
                        ),
                        seg.span,
                    ));
                }
            }
        }

        let last = path.segments.last().unwrap();
        let cur_scope = &self.modules[cur_mod.index()];
        cur_scope.items.get(&last.name).copied().ok_or_else(|| {
            CompileError::new(
                format!(
                    "no item `{}` in module `{}`",
                    last.name, cur_scope.qualified_name
                ),
                last.span,
            )
        })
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
            Some(DeclItem::Module(_))
        ) {
            return Err(CompileError::new(
                format!("cannot use module `{name}` as a value"),
                span,
            ));
        }
        fn_scope.resolve_local(name, span)
    }

    fn resolve_params(
        &mut self,
        scope: ScopeCtx,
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
        let scope = self.func_entries[idx].scope;
        let qualified_name = self.func_entries[idx].qualified_name.clone();
        let func = self.func_entries[idx].decl;
        let return_type = self.functions[idx].return_type;
        let mut fn_scope = FunctionScope::new(scope, return_type);
        fn_scope.push_scope();

        let param_count = self.functions[idx].params.len();
        for (p_idx, (name, ty)) in self.functions[idx].params.iter().enumerate() {
            let span = func.params[p_idx].name_span;
            fn_scope.define_local(name, *ty, span)?;
        }

        let body = self.check_block_body(&mut fn_scope, &func.body, Some(return_type), true)?;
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
