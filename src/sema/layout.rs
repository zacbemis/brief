use std::collections::{HashMap, HashSet};

use crate::diag::{CompileError, Span};
use crate::sema::Checker;
use crate::syntax::ast::TypeName;
use crate::types::{StructField, Type, TypeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LayoutState {
    Unvisited,
    Visiting,
    Done,
}

impl Checker<'_> {
    /// Registers all top-level struct declarations, resolves field types,
    /// detects recursive value-type cycles, and computes field layouts.
    pub(super) fn register_types(&mut self) -> Result<(), CompileError> {
        let mut struct_ids = Vec::with_capacity(self.program.types.len());
        for decl in &self.program.types {
            if self.types.lookup_primitive(&decl.name).is_some() {
                return Err(CompileError::new(
                    format!(
                        "cannot define type with primitive type name `{}`",
                        decl.name
                    ),
                    decl.name_span,
                ));
            }
            if self.types_by_name.contains_key(&decl.name) {
                return Err(CompileError::new(
                    format!("duplicate type `{}`", decl.name),
                    decl.name_span,
                ));
            }
            let id = self.types.add_struct(decl.name.clone());
            self.types_by_name.insert(decl.name.clone(), id);
            struct_ids.push(id);
        }

        let mut raw_fields: Vec<Vec<(String, TypeId, Span)>> =
            Vec::with_capacity(self.program.types.len());
        for decl in &self.program.types {
            let mut seen_fields = HashSet::new();
            let mut fields = Vec::with_capacity(decl.fields.len());
            for field in &decl.fields {
                if field.name == "adr" {
                    return Err(CompileError::new(
                        format!(
                            "cannot name field `adr` in type `{}`; `.adr` is reserved",
                            decl.name
                        ),
                        field.name_span,
                    ));
                }
                if !seen_fields.insert(field.name.as_str()) {
                    return Err(CompileError::new(
                        format!("duplicate field `{}` in type `{}`", field.name, decl.name),
                        field.name_span,
                    ));
                }
                let inner_ty = self.resolve_type(&field.ty)?;
                let field_ty = if field.is_ref {
                    self.types.ref_of(inner_ty)
                } else {
                    inner_ty
                };
                fields.push((field.name.clone(), field_ty, field.ty.span));
            }
            raw_fields.push(fields);
        }

        let struct_index_by_id: HashMap<TypeId, usize> = struct_ids
            .iter()
            .enumerate()
            .map(|(idx, &id)| (id, idx))
            .collect();
        let mut layout_states = vec![LayoutState::Unvisited; self.program.types.len()];
        for idx in 0..self.program.types.len() {
            self.compute_struct_layout(
                idx,
                &struct_ids,
                &raw_fields,
                &struct_index_by_id,
                &mut layout_states,
            )?;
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
        struct_ids: &[TypeId],
        raw_fields: &[Vec<(String, TypeId, Span)>],
        struct_index_by_id: &HashMap<TypeId, usize>,
        states: &mut [LayoutState],
    ) -> Result<(), CompileError> {
        match states[idx] {
            LayoutState::Done => return Ok(()),
            LayoutState::Visiting => {
                let decl = &self.program.types[idx];
                return Err(CompileError::new(
                    format!("recursive type `{}` has infinite size", decl.name),
                    decl.name_span,
                ));
            }
            LayoutState::Unvisited => {}
        }

        states[idx] = LayoutState::Visiting;
        for &(_, field_ty, _) in &raw_fields[idx] {
            if let Some(&dep_idx) = struct_index_by_id.get(&field_ty) {
                self.compute_struct_layout(
                    dep_idx,
                    struct_ids,
                    raw_fields,
                    struct_index_by_id,
                    states,
                )?;
            }
        }

        let decl = &self.program.types[idx];
        let mut offset = 0u32;
        let mut max_align = 1u32;
        let mut layout_fields = Vec::with_capacity(raw_fields[idx].len());
        for (name, field_ty, _) in &raw_fields[idx] {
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
                    format!("type `{}` exceeds maximum size", decl.name),
                    decl.span,
                )
            })?;
            let field_offset = offset;
            offset = offset.checked_add(f_size).ok_or_else(|| {
                CompileError::new(
                    format!("type `{}` exceeds maximum size", decl.name),
                    decl.span,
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
                    format!("type `{}` exceeds maximum size", decl.name),
                    decl.span,
                )
            })?;
            (total, max_align)
        };

        self.types
            .set_struct_layout(struct_ids[idx], layout_fields, size, align);
        states[idx] = LayoutState::Done;
        Ok(())
    }

    pub(super) fn resolve_type(&self, ty: &TypeName) -> Result<TypeId, CompileError> {
        self.types
            .lookup_primitive(&ty.name)
            .or_else(|| self.types_by_name.get(&ty.name).copied())
            .ok_or_else(|| CompileError::new(format!("unknown type `{}`", ty.name), ty.span))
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
        field: &str,
        field_span: Span,
    ) -> Result<(TypeId, u32), CompileError> {
        match self.types.get(ty) {
            Type::Struct(st) => match st.find_field(field) {
                Some(f) => Ok((f.ty, f.offset)),
                None => Err(CompileError::new(
                    format!("no field `{field}` on type `{}`", st.name),
                    field_span,
                )),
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
