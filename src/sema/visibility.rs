use crate::diag::{CompileError, Span};
use crate::sema::{Checker, ModuleId, ParamModuleId, ScopeCtx};
use crate::syntax::ast::Visibility;
use crate::types::{StructType, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModuleDefinition {
    Module(ModuleId),
    Template(ParamModuleId),
}

impl Checker<'_> {
    /// Private items are visible inside the declaring module and every module nested in it.
    /// All instantiations of a parameterized module share one definition.
    fn can_see_private_of(&self, owner: ModuleId, from: ModuleId) -> bool {
        let owner_def = self.module_definition(owner);
        let mut cur = Some(from);
        while let Some(module) = cur {
            if self.module_definition(module) == owner_def {
                return true;
            }
            cur = self.modules[module.index()].parent;
        }
        false
    }

    fn module_definition(&self, module: ModuleId) -> ModuleDefinition {
        match self.modules[module.index()].template {
            Some(pid) => ModuleDefinition::Template(pid),
            None => ModuleDefinition::Module(module),
        }
    }

    /// Records the visibility of an item declared in `module`. Top-level items are visible
    /// to the whole program, so `priv` there would be meaningless and is rejected.
    pub(super) fn declare_visibility(
        &mut self,
        module: ModuleId,
        name: &str,
        visibility: Visibility,
    ) -> Result<(), CompileError> {
        let Visibility::Private(span) = visibility else {
            return Ok(());
        };
        reject_top_level_priv(module, span)?;
        self.modules[module.index()]
            .private_items
            .insert(name.to_string());
        Ok(())
    }

    /// A module declared in several files must use the same visibility everywhere.
    pub(super) fn check_redeclared_module_visibility(
        &self,
        parent: ModuleId,
        name: &str,
        visibility: Visibility,
        span: Span,
    ) -> Result<(), CompileError> {
        let was_private = self.modules[parent.index()].private_items.contains(name);
        if was_private == visibility.is_private() {
            return Ok(());
        }
        Err(CompileError::new(
            format!("module `{name}` must be declared `priv` in every file or in none"),
            span,
        ))
    }

    pub(super) fn check_private_fields_allowed(
        &self,
        module: ModuleId,
        fields: impl IntoIterator<Item = Visibility>,
    ) -> Result<(), CompileError> {
        for visibility in fields {
            if let Visibility::Private(span) = visibility {
                reject_top_level_priv(module, span)?;
            }
        }
        Ok(())
    }

    pub(super) fn check_item_access(
        &self,
        scope: ScopeCtx,
        module: ModuleId,
        name: &str,
        span: Span,
    ) -> Result<(), CompileError> {
        if !self.modules[module.index()].private_items.contains(name)
            || self.can_see_private_of(module, scope.module)
        {
            return Ok(());
        }
        let owner = &self.modules[module.index()];
        let qualified_name = if owner.name == name && owner.associated_type.is_some() {
            owner.qualified_name.clone()
        } else {
            self.qualify_name(module, name)
        };
        Err(CompileError::new(
            format!("`{qualified_name}` is private"),
            span,
        ))
    }

    fn can_see_private_fields(&self, scope: ScopeCtx, ty: TypeId) -> bool {
        self.type_owner
            .get(&ty)
            .is_none_or(|&owner| self.can_see_private_of(owner, scope.module))
    }

    pub(super) fn check_field_access(
        &self,
        scope: ScopeCtx,
        ty: TypeId,
        field: &str,
        is_private: bool,
        span: Span,
    ) -> Result<(), CompileError> {
        if !is_private || self.can_see_private_fields(scope, ty) {
            return Ok(());
        }
        Err(CompileError::new(
            format!("field `{field}` of `{}` is private", self.types.display(ty)),
            span,
        ))
    }

    /// Construction assigns every field, so it requires access to all of them.
    pub(super) fn check_construction_access(
        &self,
        scope: ScopeCtx,
        ty: TypeId,
        st: &StructType,
        span: Span,
    ) -> Result<(), CompileError> {
        if self.can_see_private_fields(scope, ty) {
            return Ok(());
        }
        let Some((index, field)) = st.fields.iter().enumerate().find(|(_, f)| f.is_private) else {
            return Ok(());
        };
        let field_name = field.name.clone().unwrap_or_else(|| index.to_string());
        Err(CompileError::new(
            format!(
                "cannot construct `{}` here because field `{field_name}` is private",
                self.types.display(ty)
            ),
            span,
        ))
    }
}

fn reject_top_level_priv(module: ModuleId, span: Span) -> Result<(), CompileError> {
    if module == ModuleId::ROOT {
        return Err(CompileError::new(
            "`priv` has no effect at the top level; declare the item inside a module",
            span,
        ));
    }
    Ok(())
}
