use std::collections::HashSet;

use crate::diag::CompileError;
use crate::sema::{Checker, DeclItem, ModuleId, ScopeCtx};
use crate::syntax::ast::{ContractDecl, ModuleDecl};
use crate::types::{Callee, TypeId};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum ContractKind {
    Sequence,
    StrLiteral,
    Index,
    Eq,
    Ord,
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
}

#[derive(Default)]
pub(super) struct TypeContracts {
    pub(super) sequence: Option<(TypeId, Callee)>,
    pub(super) str_literal: Option<Callee>,
    pub(super) index: Option<(TypeId, TypeId, Callee)>,
    pub(super) eq: Option<Callee>,
    pub(super) ord: Option<Callee>,
}

#[derive(Clone, Copy)]
pub(super) struct ContractEntry<'a> {
    module: ModuleId,
    kind: ContractKind,
    decl: &'a ContractDecl,
}

fn duplicate(module: &str, decl: &ContractDecl) -> CompileError {
    CompileError::new(
        format!("duplicate contract `@{}` on module `{module}`", decl.name),
        decl.span,
    )
}

fn missing_type(module: &str, decl: &ContractDecl) -> CompileError {
    CompileError::new(
        format!(
            "module `{module}` declaring contract `@{}` must define `type t`",
            decl.name
        ),
        decl.span,
    )
}

impl<'a> Checker<'a> {
    pub(super) fn validate_template_contracts(
        &self,
        module: &ModuleDecl,
    ) -> Result<(), CompileError> {
        let mut seen = HashSet::new();
        for decl in &module.contracts {
            if !seen.insert(ContractKind::parse(decl)?) {
                return Err(duplicate(&module.name, decl));
            }
        }
        if let Some(decl) = module.contracts.first()
            && !module.types.iter().any(|ty| ty.name == "t")
        {
            return Err(missing_type(&module.name, decl));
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
        while let Some(&entry) = self.contract_entries.get(self.next_contract_idx) {
            self.next_contract_idx += 1;
            self.check_contract(entry)?;
        }
        Ok(())
    }

    fn check_contract(&mut self, entry: ContractEntry<'_>) -> Result<(), CompileError> {
        use ContractKind::*;
        let ContractEntry { module, kind, decl } = entry;
        let scope = ScopeCtx {
            module,
            file: decl.span.file,
        };
        let Some(&DeclItem::Type(ty)) = self.modules[module.index()].items.get("t") else {
            return Err(missing_type(
                &self.modules[module.index()].qualified_name,
                decl,
            ));
        };
        let args = self.resolve_type_args(scope, &decl.type_args)?;
        let module = &self.modules[module.index()];
        let name = &module.qualified_name;

        let (function, expected) = match kind {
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
                (
                    "from_seq",
                    format!("fn from_seq(ref data: {elem}, length: ulng): t"),
                )
            }
            StrLiteral => (
                "from_str",
                "fn from_str(ref data: byt, length: ulng): t".into(),
            ),
            Index => {
                let key = self.types.display(args[0]);
                let elem = self.types.display(args[1]);
                (
                    "at",
                    format!("fn at(self: t or ref t, key: {key}): {elem} or ref {elem}"),
                )
            }
            Eq => ("eq", "fn eq(self: t, other: t): bln".into()),
            Ord => ("cmp", "fn cmp(self: t, other: t): int".into()),
        };
        let signature_error = || {
            CompileError::new(
                format!(
                    "module `{name}` contract `@{}` requires `{expected}`",
                    decl.name
                ),
                decl.span,
            )
        };
        let Some(&DeclItem::Func(callee)) = module.items.get(function) else {
            return Err(signature_error());
        };
        let sig = self.callee_sig(callee);
        let [(_, a), (_, b)] = sig.params.as_slice() else {
            return Err(signature_error());
        };
        let (a, b, ret) = (*a, *b, sig.return_type);
        let valid = match kind {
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
        }
        Ok(())
    }
}
