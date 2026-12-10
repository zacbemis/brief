use std::collections::HashSet;

use crate::diag::{CompileError, Span};
use crate::sema::{Checker, DeclItem, ScopeCtx};
use crate::syntax::ast::{FieldKey, TypeName, TypeNameKind};
use crate::types::{StructField, Type, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutState {
    Unvisited,
    Visiting,
    Done,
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

        let mut raw_fields: Vec<Vec<(Option<String>, TypeId, Span)>> = Vec::new();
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
                fields.push((field_name, field_ty, field.ty.span));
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
            for &(_, field_ty, ty_span) in fields {
                if let Some(inner) = self.types.as_ref(field_ty)
                    && self.types.is_zero_sized(inner)
                {
                    return Err(CompileError::new(
                        format!(
                            "cannot create reference to zero-sized type `{}`",
                            self.types.display(inner)
                        ),
                        ty_span,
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
        raw_fields: &[Vec<(Option<String>, TypeId, Span)>],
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
        for &(_, field_ty, _) in &raw_fields[local_idx] {
            let dep_idx = self.struct_index_by_id.get(&field_ty).copied();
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
        for (name, field_ty, _) in &raw_fields[local_idx] {
            let f_ty = self.types.get(*field_ty);
            let f_size = f_ty.size();
            let f_align = f_ty.align();
            if f_size == 0 {
                layout_fields.push(StructField {
                    name: name.clone(),
                    ty: *field_ty,
                    offset,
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
                name: name.clone(),
                ty: *field_ty,
                offset: field_offset,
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
                if path.segments.len() == 1 {
                    let seg = &path.segments[0];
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
                    match self.lookup_unqualified(scope, name) {
                        Some(DeclItem::Type(id)) => {
                            if !seg.type_args.is_empty() {
                                return Err(CompileError::new(
                                    format!("type `{name}` does not take type arguments"),
                                    seg.span,
                                ));
                            }
                            Ok(id)
                        }
                        Some(DeclItem::Module(_) | DeclItem::ParamModule(_)) => {
                            Err(CompileError::new(
                                format!("`{}` is a module, not a type", path.display_name()),
                                ty.span,
                            ))
                        }
                        Some(DeclItem::Func(_)) => Err(CompileError::new(
                            format!("`{name}` is a function, not a type"),
                            ty.span,
                        )),
                        None => Err(CompileError::new(format!("unknown type `{name}`"), ty.span)),
                    }
                } else {
                    match self.resolve_qualified_path(scope, path)? {
                        DeclItem::Type(id) => Ok(id),
                        DeclItem::Module(_) | DeclItem::ParamModule(_) => Err(CompileError::new(
                            format!("`{}` is a module, not a type", path.display_name()),
                            ty.span,
                        )),
                        DeclItem::Func(_) => Err(CompileError::new(
                            format!("`{}` is a function, not a type", path.display_name()),
                            ty.span,
                        )),
                    }
                }
            }
        }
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
        ty: TypeId,
        field: &FieldKey,
        field_span: Span,
    ) -> Result<(TypeId, u32), CompileError> {
        match self.types.get(ty) {
            Type::Struct(st) => match field {
                FieldKey::Named(name) => match st.find_field(name) {
                    Some(f) => Ok((f.ty, f.offset)),
                    None => Err(CompileError::new(
                        format!("no field `{name}` on type `{}`", st.name),
                        field_span,
                    )),
                },
                FieldKey::Index(index) => {
                    let found = usize::try_from(*index)
                        .ok()
                        .and_then(|idx| st.fields.get(idx));
                    match found {
                        Some(f) => match &f.name {
                            None => Ok((f.ty, f.offset)),
                            Some(name) => Err(CompileError::new(
                                format!(
                                    "field `{index}` on type `{}` is named `{name}`; access it by name",
                                    st.name
                                ),
                                field_span,
                            )),
                        },
                        None => Err(CompileError::new(
                            format!("no field `{index}` on type `{}`", st.name),
                            field_span,
                        )),
                    }
                }
            },
            _ => Err(CompileError::new(
                format!(
                    "cannot access field `{field}` on type `{}`",
                    self.types.display(ty)
                ),
                field_span,
            )),
        }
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
