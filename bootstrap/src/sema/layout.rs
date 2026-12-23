use std::collections::HashSet;

use crate::diag::{CompileError, Span};
use crate::sema::place::ConstFieldOrigin;
use crate::sema::{Checker, DeclItem, ModuleId, ScopeCtx};
use crate::syntax::ast::{FieldKey, Path, TypeName, TypeNameKind};
use crate::types::{StructField, Type, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutState {
    Unvisited,
    Visiting,
    Done,
}

struct RawField {
    name: Option<String>,
    ty: TypeId,
    is_const: bool,
    is_private: bool,
    ty_span: Span,
}

impl Checker<'_> {
    /// Resolves field types for newly registered struct declarations across all modules,
    /// detects recursive value-type cycles, and computes field layouts incrementally.
    pub(super) fn flush_type_layouts(&mut self) -> Result<(), CompileError> {
        self.flushing_layouts = true;
        let res = self.flush_type_layouts_inner();
        self.flushing_layouts = false;
        res
    }

    fn flush_type_layouts_inner(&mut self) -> Result<(), CompileError> {
        let start = self.next_layout_idx;
        if start == self.type_entries.len() {
            return Ok(());
        }

        let mut raw_fields: Vec<Vec<RawField>> = Vec::new();
        let mut idx = start;
        while idx < self.type_entries.len() {
            let scope = self.type_entries[idx].scope;
            let qualified_name = self.type_entries[idx].qualified_name.clone();
            let decl = self.type_entries[idx].decl;
            let mut seen_fields = HashSet::new();
            let mut fields = Vec::with_capacity(decl.fields.len());
            for field in &decl.fields {
                let field_name = if let Some((ref name, name_span)) = field.name {
                    if name == "adr" {
                        return Err(CompileError::new(
                            format!(
                                "cannot name field `adr` in type `{qualified_name}`; `.adr` is reserved",
                            ),
                            name_span,
                        ));
                    }
                    if !seen_fields.insert(name.as_str()) {
                        return Err(CompileError::new(
                            format!("duplicate field `{name}` in type `{qualified_name}`"),
                            name_span,
                        ));
                    }
                    Some(name.clone())
                } else {
                    None
                };
                let inner_ty = self.resolve_type(scope, &field.ty)?;
                let field_ty = if field.is_ref {
                    self.types.ref_of(inner_ty)
                } else {
                    inner_ty
                };
                fields.push(RawField {
                    name: field_name,
                    ty: field_ty,
                    is_const: field.is_const,
                    is_private: field.visibility.private_in(scope.module)?,
                    ty_span: field.ty.span,
                });
            }
            raw_fields.push(fields);
            idx += 1;
        }

        let end = self.type_entries.len();
        self.next_layout_idx = end;

        let mut layout_states = vec![LayoutState::Unvisited; end - start];
        for entry_idx in start..end {
            self.compute_struct_layout(entry_idx, start, &raw_fields, &mut layout_states)?;
        }

        for fields in &raw_fields {
            for field in fields {
                if let Some(inner) = self.types.as_ref(field.ty)
                    && self.types.is_zero_sized(inner)
                {
                    return Err(CompileError::new(
                        format!(
                            "cannot create reference to zero-sized type `{}`",
                            self.types.display(inner)
                        ),
                        field.ty_span,
                    ));
                }
            }
        }

        Ok(())
    }

    fn compute_struct_layout(
        &mut self,
        idx: usize,
        start: usize,
        raw_fields: &[Vec<RawField>],
        states: &mut [LayoutState],
    ) -> Result<(), CompileError> {
        let local_idx = idx - start;
        match states[local_idx] {
            LayoutState::Done => return Ok(()),
            LayoutState::Visiting => {
                let entry = &self.type_entries[idx];
                return Err(CompileError::new(
                    format!(
                        "recursive type `{}` has infinite size",
                        entry.qualified_name
                    ),
                    entry.decl.name_span,
                ));
            }
            LayoutState::Unvisited => {}
        }

        states[local_idx] = LayoutState::Visiting;
        for field in &raw_fields[local_idx] {
            let dep_idx = self.struct_index_by_id.get(&field.ty).copied();
            if let Some(dep_idx) = dep_idx
                && dep_idx >= start
            {
                self.compute_struct_layout(dep_idx, start, raw_fields, states)?;
            }
        }

        let entry = &self.type_entries[idx];
        let mut offset = 0u32;
        let mut max_align = 1u32;
        let mut layout_fields = Vec::with_capacity(raw_fields[local_idx].len());
        for field in &raw_fields[local_idx] {
            let f_ty = self.types.get(field.ty);
            let f_size = f_ty.size();
            let f_align = f_ty.align();
            if f_size == 0 {
                layout_fields.push(StructField {
                    name: field.name.clone(),
                    ty: field.ty,
                    offset,
                    is_const: field.is_const,
                    is_private: field.is_private,
                });
                continue;
            }
            max_align = max_align.max(f_align);
            offset = align_up_checked(offset, f_align).ok_or_else(|| {
                CompileError::new(
                    format!("type `{}` exceeds maximum size", entry.qualified_name),
                    entry.decl.span,
                )
            })?;
            let field_offset = offset;
            offset = offset.checked_add(f_size).ok_or_else(|| {
                CompileError::new(
                    format!("type `{}` exceeds maximum size", entry.qualified_name),
                    entry.decl.span,
                )
            })?;
            layout_fields.push(StructField {
                name: field.name.clone(),
                ty: field.ty,
                offset: field_offset,
                is_const: field.is_const,
                is_private: field.is_private,
            });
        }

        let (size, align) = if offset == 0 {
            (0, 1)
        } else {
            let total = align_up_checked(offset, max_align).ok_or_else(|| {
                CompileError::new(
                    format!("type `{}` exceeds maximum size", entry.qualified_name),
                    entry.decl.span,
                )
            })?;
            (total, max_align)
        };

        let struct_id = self.type_entries[idx].id;
        self.types
            .set_struct_layout(struct_id, layout_fields, size, align);
        states[local_idx] = LayoutState::Done;
        Ok(())
    }

    pub(super) fn resolve_type(
        &mut self,
        scope: ScopeCtx,
        ty: &TypeName,
    ) -> Result<TypeId, CompileError> {
        match &ty.kind {
            TypeNameKind::Unit => Ok(TypeId::UNIT),
            TypeNameKind::Path(path) => {
                if let [seg] = path.segments.as_slice() {
                    let name = &seg.name;
                    if let Some(prim) = self.types.lookup_primitive(name) {
                        if !seg.type_args.is_empty() {
                            return Err(CompileError::new(
                                format!("primitive type `{name}` does not take type arguments"),
                                seg.span,
                            ));
                        }
                        return Ok(prim);
                    }
                    if name == "Any" {
                        return Err(CompileError::new(
                            "`Any` can only be used as a type parameter constraint",
                            ty.span,
                        ));
                    }
                }
                let item = self.resolve_type_path_item(scope, path)?;
                self.type_from_item(scope, item, path, ty.span, "")
            }
        }
    }

    pub(super) fn resolve_type_path_item(
        &mut self,
        scope: ScopeCtx,
        path: &Path,
    ) -> Result<DeclItem, CompileError> {
        let [seg] = path.segments.as_slice() else {
            return self.resolve_qualified_path(scope, path);
        };
        let item = self
            .lookup_with_args(scope, &seg.name, &seg.type_args)
            .ok_or_else(|| CompileError::new(format!("unknown type `{}`", seg.name), path.span))?;
        self.resolve_item_type_args(scope, None, seg, item)
    }

    pub(super) fn module_type(
        &self,
        scope: ScopeCtx,
        module: ModuleId,
        span: Span,
    ) -> Result<Option<TypeId>, CompileError> {
        let owner = &self.modules[module.index()];
        if owner.associated_type.is_some() {
            self.check_item_access(scope, module, owner.name, span)?;
        }
        Ok(owner.associated_type)
    }

    pub(super) fn type_from_item(
        &self,
        scope: ScopeCtx,
        item: DeclItem,
        path: &Path,
        span: Span,
        diagnostic_suffix: &str,
    ) -> Result<TypeId, CompileError> {
        let kind = match item {
            DeclItem::Type(id) => return Ok(id),
            DeclItem::Module(module) => {
                if let Some(id) = self.module_type(scope, module, span)? {
                    return Ok(id);
                }
                "module"
            }
            DeclItem::ParamModule(_) => "module",
            DeclItem::Func(_) => "function",
        };
        Err(CompileError::new(
            format!(
                "`{}` is a {kind}, not a type{diagnostic_suffix}",
                path.display_name()
            ),
            span,
        ))
    }

    pub(super) fn require_ref_pointee(
        &self,
        inner: TypeId,
        span: Span,
    ) -> Result<(), CompileError> {
        if self.types.is_zero_sized(inner) {
            return Err(CompileError::new(
                format!(
                    "cannot create reference to zero-sized type `{}`",
                    self.types.display(inner)
                ),
                span,
            ));
        }
        Ok(())
    }

    pub(super) fn lookup_struct_field(
        &self,
        scope: ScopeCtx,
        ty: TypeId,
        field: &FieldKey,
        field_span: Span,
    ) -> Result<(TypeId, u32, Option<ConstFieldOrigin>), CompileError> {
        let Type::Struct(st) = self.types.get(ty) else {
            return Err(CompileError::new(
                format!(
                    "cannot access field `{field}` on type `{}`",
                    self.types.display(ty)
                ),
                field_span,
            ));
        };
        let found = match field {
            FieldKey::Named(name) => st.find_field(name).ok_or_else(|| {
                CompileError::new(
                    format!("no field `{name}` on type `{}`", st.name),
                    field_span,
                )
            })?,
            FieldKey::Index(index) => {
                let found = usize::try_from(*index)
                    .ok()
                    .and_then(|idx| st.fields.get(idx))
                    .ok_or_else(|| {
                        CompileError::new(
                            format!("no field `{index}` on type `{}`", st.name),
                            field_span,
                        )
                    })?;
                if let Some(name) = &found.name {
                    return Err(CompileError::new(
                        format!(
                            "field `{index}` on type `{}` is named `{name}`; access it by name",
                            st.name
                        ),
                        field_span,
                    ));
                }
                found
            }
        };
        self.check_field_access(scope, ty, &field.to_string(), found.is_private, field_span)?;
        let const_origin = found.is_const.then(|| ConstFieldOrigin {
            struct_name: st.name.clone(),
            field: field.clone(),
        });
        Ok((found.ty, found.offset, const_origin))
    }
}

fn align_up_checked(offset: u32, align: u32) -> Option<u32> {
    let rem = offset % align;
    if rem == 0 {
        Some(offset)
    } else {
        offset.checked_add(align - rem)
    }
}
