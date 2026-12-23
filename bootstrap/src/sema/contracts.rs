use std::collections::HashSet;

use crate::diag::{CompileError, Span};
use crate::sema::{Checker, ModuleId, ScopeCtx};
use crate::syntax::ast::{ContractDecl, ModuleDecl};
use crate::types::{Callee, Type, TypeId};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ContractKind {
    Sequence,
    StrLiteral,
    Index,
    Eq,
    Ord,
    Hash,
}

impl ContractKind {
    fn parse(decl: &ContractDecl) -> Result<Self, CompileError> {
        let name = &decl.name;
        let (kind, arity) = match name.as_str() {
            "Sequence" => (Self::Sequence, 1),
            "StrLiteral" => (Self::StrLiteral, 0),
            "Index" => (Self::Index, 2),
            "Eq" => (Self::Eq, 0),
            "Ord" => (Self::Ord, 0),
            "Hash" => (Self::Hash, 0),
            _ => {
                return Err(CompileError::new(
                    format!("unknown contract `@{name}`"),
                    decl.name_span,
                ));
            }
        };
        let got = decl.type_args.len();
        if arity != got {
            return Err(CompileError::new(
                format!("contract `@{name}` expects {arity} type argument(s), got {got}"),
                decl.span,
            ));
        }
        Ok(kind)
    }

    pub(super) fn from_fn_name(name: &str) -> Option<Self> {
        match name {
            "sequence" => Some(Self::Sequence),
            "str_literal" => Some(Self::StrLiteral),
            "index" => Some(Self::Index),
            "eq" => Some(Self::Eq),
            "ord" => Some(Self::Ord),
            "hash" => Some(Self::Hash),
            _ => None,
        }
    }

    /// Contracts usable as module type parameter bounds (`K: @Hash`).
    pub(super) fn parse_bound(decl: &ContractDecl) -> Result<Self, CompileError> {
        let kind = Self::parse(decl)?;
        if matches!(kind, Self::Eq | Self::Ord | Self::Hash) {
            return Ok(kind);
        }
        Err(CompileError::new(
            format!(
                "`@{}` cannot bound a type parameter; use `@Eq`, `@Ord`, or `@Hash`",
                decl.name
            ),
            decl.span,
        ))
    }

    pub(super) fn contract_name(self) -> &'static str {
        match self {
            Self::Sequence => "Sequence",
            Self::StrLiteral => "StrLiteral",
            Self::Index => "Index",
            Self::Eq => "Eq",
            Self::Ord => "Ord",
            Self::Hash => "Hash",
        }
    }

    pub(super) fn fn_name(self) -> &'static str {
        match self {
            Self::Sequence => "sequence",
            Self::StrLiteral => "str_literal",
            Self::Index => "index",
            Self::Eq => "eq",
            Self::Ord => "ord",
            Self::Hash => "hash",
        }
    }
}

#[derive(Default)]
pub(super) struct TypeContracts {
    pub(super) sequence: Option<(TypeId, Callee)>,
    pub(super) str_literal: Option<Callee>,
    pub(super) index: Option<(TypeId, TypeId, Callee)>,
    pub(super) eq: Option<Callee>,
    pub(super) ord: Option<Callee>,
    pub(super) hash: Option<Callee>,
}

#[derive(Clone, Copy)]
pub(super) struct ContractEntry<'a> {
    module: ModuleId,
    kind: ContractKind,
    decl: &'a ContractDecl,
}

#[derive(Clone, Copy)]
pub(super) struct ContractFuncEntry {
    pub(super) module: ModuleId,
    pub(super) kind: ContractKind,
    pub(super) span: Span,
}

fn duplicate(module: &str, decl: &ContractDecl) -> CompileError {
    CompileError::new(
        format!("duplicate contract `@{}` on module `{module}`", decl.name),
        decl.span,
    )
}

fn missing_type(module: &str, name: &str, decl: &ContractDecl) -> CompileError {
    CompileError::new(
        format!(
            "module `{module}` declaring contract `@{}` must define `type {name}`",
            decl.name
        ),
        decl.span,
    )
}

fn undeclared_contract_func(module: &str, kind: ContractKind, span: Span) -> CompileError {
    CompileError::new(
        format!(
            "contract function `@{}` requires module `{module}` to declare `@{}`",
            kind.fn_name(),
            kind.contract_name(),
        ),
        span,
    )
}

impl<'a> Checker<'a> {
    /// Whether values of `ty` support the operation a bound promises: built-in for
    /// primitives, otherwise the contract declared by the module with the same name as `ty`.
    /// Declarations suffice here; their signatures are validated with the module itself.
    pub(super) fn satisfies_bound(&self, ty: TypeId, kind: ContractKind) -> bool {
        let builtin = match kind {
            ContractKind::Eq => !matches!(self.types.get(ty), Type::Unit | Type::Struct(_)),
            ContractKind::Ord => {
                self.types.get(ty).is_numeric()
                    || ty == TypeId::CHR
                    || self.types.as_adr(ty).is_some()
            }
            ContractKind::Hash => is_hashable_primitive(ty),
            _ => unreachable!("not a bound contract"),
        };
        builtin
            || self.type_owner.get(&ty).is_some_and(|&owner| {
                let scope = &self.modules[owner.index()];
                scope.associated_type == Some(ty) && scope.declared_contracts.contains(&kind)
            })
    }

    pub(super) fn validate_template_contracts(
        &self,
        module: &ModuleDecl,
    ) -> Result<(), CompileError> {
        let mut declared = HashSet::new();
        for decl in &module.contracts {
            if !declared.insert(ContractKind::parse(decl)?) {
                return Err(duplicate(&module.name, decl));
            }
        }
        if let Some(decl) = module.contracts.first()
            && !module.types.iter().any(|ty| ty.name == module.name)
        {
            return Err(missing_type(&module.name, &module.name, decl));
        }
        let mut defined_funcs = HashSet::new();
        for func in &module.functions {
            if !func.is_contract {
                continue;
            }
            let Some(kind) = ContractKind::from_fn_name(&func.name) else {
                return Err(CompileError::new(
                    format!("unknown contract function `@{}`", func.name),
                    func.name_span,
                ));
            };
            if !defined_funcs.insert(kind) {
                return Err(CompileError::new(
                    format!(
                        "duplicate contract function `@{}` in module `{}`",
                        func.name, module.name
                    ),
                    func.name_span,
                ));
            }
            if !declared.contains(&kind) {
                return Err(undeclared_contract_func(&module.name, kind, func.name_span));
            }
        }
        Ok(())
    }

    pub(super) fn collect_contracts(
        &mut self,
        module: ModuleId,
        decls: &'a [ContractDecl],
    ) -> Result<(), CompileError> {
        for decl in decls {
            let kind = ContractKind::parse(decl)?;
            let scope = &mut self.modules[module.index()];
            if !scope.declared_contracts.insert(kind) {
                return Err(duplicate(&scope.qualified_name, decl));
            }
            self.contract_entries
                .push(ContractEntry { module, kind, decl });
        }
        Ok(())
    }

    pub(super) fn flush_contracts(&mut self) -> Result<(), CompileError> {
        if self.flushing_contracts {
            return Ok(());
        }
        self.flushing_contracts = true;
        // Resolving contract arguments can instantiate more modules. Their layouts and
        // signatures are flushed immediately, and their contracts join this same queue.
        let result = self.flush_contracts_inner();
        self.flushing_contracts = false;
        result
    }

    fn flush_contracts_inner(&mut self) -> Result<(), CompileError> {
        loop {
            if let Some(&func_entry) = self.contract_func_entries.get(self.next_contract_func_idx) {
                self.next_contract_func_idx += 1;
                let scope = &self.modules[func_entry.module.index()];
                if !scope.declared_contracts.contains(&func_entry.kind) {
                    return Err(undeclared_contract_func(
                        &scope.qualified_name,
                        func_entry.kind,
                        func_entry.span,
                    ));
                }
                continue;
            }
            if let Some(&entry) = self.contract_entries.get(self.next_contract_idx) {
                self.next_contract_idx += 1;
                self.check_contract(entry)?;
                continue;
            }
            break;
        }
        Ok(())
    }

    fn check_contract(&mut self, entry: ContractEntry<'_>) -> Result<(), CompileError> {
        use ContractKind::*;
        let ContractEntry { module, kind, decl } = entry;
        let scope = ScopeCtx::new(module, decl.span.file);
        let owner = &self.modules[module.index()];
        let Some(ty) = owner.associated_type else {
            return Err(missing_type(&owner.qualified_name, owner.name, decl));
        };
        let args = self.resolve_type_args(scope, &decl.type_args)?;
        let module = &self.modules[module.index()];
        let name = &module.qualified_name;
        let receiver = module.name;

        let expected = match kind {
            Sequence => {
                let elem = self.types.display(args[0]);
                if self.types.is_zero_sized(args[0]) {
                    return Err(CompileError::new(
                        format!(
                            "module `{name}` contract `@Sequence` cannot use zero-sized element type `{elem}`"
                        ),
                        decl.type_args[0].span,
                    ));
                }
                format!("fn @sequence(ref data: {elem}, length: ulng): {receiver}")
            }
            StrLiteral => format!("fn @str_literal(ref data: byt, length: ulng): {receiver}"),
            Index => {
                let key = self.types.display(args[0]);
                let elem = self.types.display(args[1]);
                format!(
                    "fn @index(self: {receiver} or ref {receiver}, key: {key}): {elem} or ref {elem}"
                )
            }
            Eq => format!("fn @eq(self: {receiver}, other: {receiver}): bln"),
            Ord => format!("fn @ord(self: {receiver}, other: {receiver}): int"),
            Hash => format!("fn @hash(self: {receiver}): ulng"),
        };
        // Hash tables compare keys with `==` after matching hashes.
        if kind == Hash && !module.declared_contracts.contains(&Eq) {
            return Err(CompileError::new(
                format!("module `{name}` contract `@Hash` requires `@Eq` as well"),
                decl.span,
            ));
        }
        let signature_error = || {
            CompileError::new(
                format!(
                    "module `{name}` contract `@{}` requires `pub {expected}`",
                    decl.name
                ),
                decl.span,
            )
        };
        let Some(&func_id) = module.contract_funcs.get(&kind) else {
            return Err(signature_error());
        };
        let callee = Callee::Defined(func_id);
        let sig = self.callee_sig(callee);
        let valid = match (kind, sig.params.as_slice()) {
            (Hash, [(_, a)]) => *a == ty && sig.return_type == TypeId::ULNG,
            (Hash, _) => false,
            (_, [(_, a), (_, b)]) => {
                self.binary_contract_sig_valid(kind, ty, &args, *a, *b, sig.return_type)
            }
            _ => false,
        };
        if !valid {
            return Err(signature_error());
        }

        let contracts = self.type_contracts.entry(ty).or_default();
        match kind {
            Sequence => contracts.sequence = Some((args[0], callee)),
            StrLiteral => contracts.str_literal = Some(callee),
            Index => contracts.index = Some((args[0], args[1], callee)),
            Eq => contracts.eq = Some(callee),
            Ord => contracts.ord = Some(callee),
            Hash => contracts.hash = Some(callee),
        }
        Ok(())
    }

    fn binary_contract_sig_valid(
        &self,
        kind: ContractKind,
        ty: TypeId,
        args: &[TypeId],
        a: TypeId,
        b: TypeId,
        ret: TypeId,
    ) -> bool {
        use ContractKind::*;
        match kind {
            Sequence | StrLiteral => {
                let elem = args.first().copied().unwrap_or(TypeId::BYT);
                self.types.as_ref(a) == Some(elem) && b == TypeId::ULNG && ret == ty
            }
            Index => {
                (a == ty || self.types.as_ref(a) == Some(ty))
                    && b == args[0]
                    && (ret == args[1] || self.types.as_ref(ret) == Some(args[1]))
            }
            Eq => a == ty && b == ty && ret == TypeId::BLN,
            Ord => a == ty && b == ty && ret == TypeId::INT,
            Hash => false,
        }
    }
}

pub(super) fn is_hashable_primitive(ty: TypeId) -> bool {
    matches!(
        ty,
        TypeId::BYT
            | TypeId::BLN
            | TypeId::CHR
            | TypeId::SHT
            | TypeId::USHT
            | TypeId::INT
            | TypeId::UINT
            | TypeId::LNG
            | TypeId::ULNG
    )
}
