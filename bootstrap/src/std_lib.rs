use std::collections::HashSet;

use crate::syntax::ast::{
    Block, BuiltinArg, Expr, ExprKind, FieldKey, ForKind, Function, ModuleDecl, Path, Program,
    Stmt, TypeName, TypeNameKind,
};

type ModulePath = &'static [&'static str];

struct StdSource {
    virtual_path: &'static str,
    mod_paths: &'static [ModulePath],
    deps: &'static [ModulePath],
    source: &'static str,
}

const STD_SOURCES: &[StdSource] = &[
    StdSource {
        virtual_path: "<std>/mem/memory.brf",
        mod_paths: &[&["std", "memory"]],
        deps: &[],
        source: include_str!("../../std/mem/memory.brf"),
    },
    StdSource {
        virtual_path: "<std>/collections/arr.brf",
        mod_paths: &[&["std", "Arr"]],
        deps: &[],
        source: include_str!("../../std/collections/arr.brf"),
    },
    StdSource {
        virtual_path: "<std>/collections/vec.brf",
        mod_paths: &[&["std", "Vec"]],
        deps: &[&["std", "Arr"], &["std", "memory"]],
        source: include_str!("../../std/collections/vec.brf"),
    },
    StdSource {
        virtual_path: "<std>/collections/hash.brf",
        mod_paths: &[&["std", "Map"], &["std", "Set"], &["std", "HashTable"]],
        deps: &[
            &["std", "Arr"],
            &["std", "Vec"],
            &["std", "memory"],
            &["std", "HashTable"],
        ],
        source: include_str!("../../std/collections/hash.brf"),
    },
    StdSource {
        virtual_path: "<std>/mem/arena.brf",
        mod_paths: &[&["std", "Arena"]],
        deps: &[&["std", "Arr"], &["std", "memory"]],
        source: include_str!("../../std/mem/arena.brf"),
    },
    StdSource {
        virtual_path: "<std>/str.brf",
        mod_paths: &[&["std", "Str"]],
        deps: &[],
        source: include_str!("../../std/str.brf"),
    },
    StdSource {
        virtual_path: "<std>/sys/libc.brf",
        mod_paths: &[&["std", "Sys", "LibC"]],
        deps: &[],
        source: include_str!("../../std/sys/libc.brf"),
    },
    StdSource {
        virtual_path: "<std>/sys/c_string.brf",
        mod_paths: &[&["std", "Sys", "CString"]],
        deps: &[&["std", "Str"], &["std", "memory"]],
        source: include_str!("../../std/sys/c_string.brf"),
    },
    #[cfg(target_os = "linux")]
    StdSource {
        virtual_path: "<std>/sys/errno_linux.brf",
        mod_paths: &[&["std", "Sys", "Errno"]],
        deps: &[],
        source: include_str!("../../std/sys/errno_linux.brf"),
    },
    #[cfg(any(target_os = "macos", target_os = "freebsd"))]
    StdSource {
        virtual_path: "<std>/sys/errno_bsd.brf",
        mod_paths: &[&["std", "Sys", "Errno"]],
        deps: &[],
        source: include_str!("../../std/sys/errno_bsd.brf"),
    },
    StdSource {
        virtual_path: "<std>/io/io.brf",
        mod_paths: &[&["std", "IO"]],
        deps: &[
            &["std", "Str"],
            &["std", "Sys", "LibC"],
            &["std", "Sys", "Errno"],
        ],
        source: include_str!("../../std/io/io.brf"),
    },
    StdSource {
        virtual_path: "<std>/io/file.brf",
        mod_paths: &[&["std", "File"]],
        deps: &[
            &["std", "Arr"],
            &["std", "Vec"],
            &["std", "Str"],
            &["std", "memory"],
            &["std", "Sys", "LibC"],
            &["std", "Sys", "CString"],
        ],
        source: include_str!("../../std/io/file.brf"),
    },
    StdSource {
        virtual_path: "<std>/num.brf",
        mod_paths: &[
            &["std", "num"],
            &["std", "Byt"],
            &["std", "Sht"],
            &["std", "Usht"],
            &["std", "Int"],
            &["std", "Uint"],
            &["std", "Lng"],
            &["std", "Ulng"],
            &["std", "Flt"],
            &["std", "Dbl"],
        ],
        deps: &[
            &["std", "num"],
            &["std", "Arr"],
            &["std", "Str"],
            &["std", "memory"],
            &["std", "Sys", "LibC"],
        ],
        source: include_str!("../../std/num.brf"),
    },
    StdSource {
        virtual_path: "<std>/sys/process.brf",
        mod_paths: &[&["std", "Process"]],
        deps: &[
            &["std", "Arr"],
            &["std", "Str"],
            &["std", "memory"],
            &["std", "Sys", "LibC"],
            &["std", "Sys", "CString"],
            &["std", "Sys", "Errno"],
        ],
        source: include_str!("../../std/sys/process.brf"),
    },
];

pub(crate) struct StdSelection {
    pub(crate) virtual_path: &'static str,
    pub(crate) source: &'static str,
    modules: Vec<ModulePath>,
}

impl StdSelection {
    pub(crate) fn retain_selected_modules(&self, program: &mut Program) {
        retain_modules(&mut program.modules, &[], &self.modules);
    }
}

fn retain_modules(modules: &mut Vec<ModuleDecl>, parent: &[&str], selected: &[ModulePath]) {
    modules.retain_mut(|module| {
        let path = [parent, &[module.name.as_str()]].concat();
        if selected.contains(&path.as_slice()) {
            return true;
        }
        retain_modules(&mut module.modules, &path, selected);
        !module.modules.is_empty()
    });
}

pub(crate) fn resolve_needed_std(programs: &[Program]) -> Vec<StdSelection> {
    let mut collector = StdCollector::default();
    for program in programs {
        collector.visit_program(program);
    }

    loop {
        let mut changed = false;
        for source in STD_SOURCES {
            if !source
                .mod_paths
                .iter()
                .any(|&path| collector.should_load(path))
            {
                continue;
            }
            for &dep in source.deps {
                changed |= collector.needed.insert(dep);
            }
        }
        if !changed {
            break;
        }
    }

    STD_SOURCES
        .iter()
        .filter_map(|source| {
            let modules: Vec<_> = source
                .mod_paths
                .iter()
                .copied()
                .filter(|&path| collector.should_load(path))
                .collect();
            (!modules.is_empty()).then_some(StdSelection {
                virtual_path: source.virtual_path,
                source: source.source,
                modules,
            })
        })
        .collect()
}

#[derive(Default)]
struct StdCollector {
    defined: HashSet<Vec<String>>,
    needed: HashSet<ModulePath>,
    module_stack: Vec<String>,
}

impl StdCollector {
    fn should_load(&self, mod_path: ModulePath) -> bool {
        if !self.needed.contains(mod_path) {
            return false;
        }
        let key: Vec<String> = mod_path.iter().map(|s| (*s).to_string()).collect();
        !self.defined.contains(&key)
    }

    fn in_std_module(&self) -> bool {
        self.module_stack.first().map(String::as_str) == Some("std")
    }

    fn mark_segments(&mut self, segs: &[&str], allow_root_std: bool) {
        if segs.is_empty() {
            return;
        }
        if segs[0] == "std" {
            if segs.len() == 1 && !allow_root_std {
                return;
            }
            self.mark_std_prefixed(segs);
        } else if self.in_std_module() && (allow_root_std || segs.len() >= 2) {
            let mut prefixed = Vec::with_capacity(segs.len() + 1);
            prefixed.push("std");
            prefixed.extend_from_slice(segs);
            self.mark_std_prefixed(&prefixed);
        }
    }

    fn mark_std_prefixed(&mut self, segs: &[&str]) {
        for source in STD_SOURCES {
            for &path in source.mod_paths {
                if segs.starts_with(path) || path.starts_with(segs) {
                    self.needed.insert(path);
                }
            }
        }
    }

    fn visit_program(&mut self, program: &Program) {
        for use_decl in &program.uses {
            self.visit_path(&use_decl.path, true);
        }
        for alias in &program.module_aliases {
            self.visit_path(&alias.path, true);
        }
        for module in &program.modules {
            self.visit_module(module);
        }
        for ty in &program.types {
            for field in &ty.fields {
                self.visit_type_name(&field.ty);
            }
        }
        for ext in &program.extern_functions {
            for param in &ext.params {
                self.visit_type_name(&param.ty);
            }
            if let Some(ret) = &ext.return_type {
                self.visit_type_name(&ret.ty);
            }
        }
        for func in &program.functions {
            self.visit_function(func);
        }
    }

    fn visit_module(&mut self, module: &ModuleDecl) {
        self.module_stack.push(module.name.clone());
        if self.in_std_module() && self.module_stack.len() >= 2 {
            self.defined.insert(self.module_stack.clone());
        }
        for contract in &module.contracts {
            for arg in &contract.type_args {
                self.visit_type_name(arg);
            }
        }
        for use_decl in &module.uses {
            self.visit_path(&use_decl.path, true);
        }
        for alias in &module.module_aliases {
            if self.in_std_module() {
                let mut path = self.module_stack.clone();
                path.push(alias.name.clone());
                self.defined.insert(path);
            }
            self.visit_path(&alias.path, true);
        }
        for child in &module.modules {
            self.visit_module(child);
        }
        for ty in &module.types {
            for field in &ty.fields {
                self.visit_type_name(&field.ty);
            }
        }
        for ext in &module.extern_functions {
            for param in &ext.params {
                self.visit_type_name(&param.ty);
            }
            if let Some(ret) = &ext.return_type {
                self.visit_type_name(&ret.ty);
            }
        }
        for func in &module.functions {
            self.visit_function(func);
        }
        self.module_stack.pop();
    }

    fn visit_function(&mut self, func: &Function) {
        for param in func.value_params() {
            self.visit_type_name(&param.ty);
        }
        if let Some(ret) = &func.return_type {
            self.visit_type_name(&ret.ty);
        }
        self.visit_block(&func.body);
    }

    fn visit_path(&mut self, path: &Path, allow_root_std: bool) {
        let segs: Vec<&str> = path.segments.iter().map(|s| s.name.as_str()).collect();
        self.mark_segments(&segs, allow_root_std);
        for seg in &path.segments {
            for arg in &seg.type_args {
                self.visit_type_name(arg);
            }
        }
    }

    fn visit_type_name(&mut self, ty: &TypeName) {
        if let TypeNameKind::Path(path) = &ty.kind {
            self.visit_path(path, false);
        }
    }

    fn visit_block(&mut self, block: &Block) {
        for stmt in &block.stmts {
            self.visit_stmt(stmt);
        }
        if let Some(tail) = &block.tail {
            self.visit_expr(tail);
        }
    }

    fn visit_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let { ty, value, .. } => {
                self.visit_type_name(ty);
                self.visit_expr(value);
            }
            Stmt::Assign { target, value, .. } => {
                self.visit_expr(target);
                self.visit_expr(value);
            }
            Stmt::For { kind, body, .. } => {
                match kind {
                    ForKind::Infinite => {}
                    ForKind::Cond(cond) => self.visit_expr(cond),
                    ForKind::Range {
                        binding,
                        start,
                        end,
                        ..
                    } => {
                        if let Some(binding) = binding {
                            self.visit_type_name(&binding.ty);
                        }
                        self.visit_expr(start);
                        self.visit_expr(end);
                    }
                }
                self.visit_block(body);
            }
            Stmt::Break { .. } | Stmt::Cont { .. } => {}
            Stmt::Ret { value, .. } => {
                if let Some(value) = value {
                    self.visit_expr(value);
                }
            }
            Stmt::Expr(expr) => self.visit_expr(expr),
        }
    }

    fn visit_expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::StrLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::UnitLit
            | ExprKind::NullLit
            | ExprKind::Ident(_) => {}
            ExprKind::ListLit(items) => {
                for item in items {
                    self.visit_expr(item);
                }
            }
            ExprKind::Builtin { args, .. } => {
                for arg in args {
                    match arg {
                        BuiltinArg::Expr(e) => self.visit_expr(e),
                        BuiltinArg::RefType { ty, .. } => self.visit_type_name(ty),
                    }
                }
            }
            ExprKind::Call { callee, groups } => {
                self.visit_path(callee, false);
                for arg in groups.iter().flat_map(|group| &group.args) {
                    self.visit_expr(arg);
                }
            }
            ExprKind::MethodCall {
                receiver,
                method,
                groups,
                ..
            } => {
                if let Some(mut chain) = extract_field_chain(receiver) {
                    chain.push(method.as_str());
                    self.mark_segments(&chain, false);
                }
                self.visit_expr(receiver);
                for arg in groups.iter().flat_map(|group| &group.args) {
                    self.visit_expr(arg);
                }
            }
            ExprKind::StructLit { path, args } => {
                self.visit_path(path, false);
                for arg in args {
                    self.visit_expr(arg);
                }
            }
            ExprKind::FieldAccess { target, .. } => {
                if let Some(chain) = extract_field_chain(expr) {
                    self.mark_segments(&chain, false);
                }
                self.visit_expr(target);
            }
            ExprKind::Index { target, index } => {
                self.visit_expr(target);
                self.visit_expr(index);
            }
            ExprKind::Unary { operand, .. } => self.visit_expr(operand),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.visit_expr(lhs);
                self.visit_expr(rhs);
            }
            ExprKind::Grouping(inner) => self.visit_expr(inner),
            ExprKind::Block(block) => self.visit_block(block),
            ExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.visit_expr(condition);
                self.visit_block(then_branch);
                if let Some(else_expr) = else_branch {
                    self.visit_expr(else_expr);
                }
            }
        }
    }
}

fn extract_field_chain(expr: &Expr) -> Option<Vec<&str>> {
    let mut rev = Vec::new();
    let mut cur = expr;
    loop {
        match &cur.kind {
            ExprKind::Ident(name) => {
                rev.push(name.as_str());
                rev.reverse();
                return Some(rev);
            }
            ExprKind::FieldAccess {
                target,
                field: FieldKey::Named(name),
                ..
            } => {
                rev.push(name.as_str());
                cur = target;
            }
            _ => return None,
        }
    }
}
