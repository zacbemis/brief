use std::borrow::Cow;
use std::fmt::Write as _;

use crate::types::{StructType, Type, TypeId, TypeTable};

pub(super) fn emit_struct_type(out: &mut String, types: &TypeTable, st: &StructType) {
    let _ = write!(out, "type :__brief_ty_{} = {{ ", st.name);
    let mut first = true;
    for field in &st.fields {
        let field_ty = types.get(field.ty);
        if field_ty.is_zero_sized() {
            continue;
        }
        if !first {
            out.push_str(", ");
        }
        first = false;
        let qbe_field = qbe_struct_field_type(field_ty);
        out.push_str(&qbe_field);
    }
    out.push_str(" }\n");
}

fn qbe_struct_field_type(ty: &Type) -> Cow<'static, str> {
    match ty {
        Type::Byt | Type::Bln => Cow::Borrowed("b"),
        Type::Sht | Type::Usht => Cow::Borrowed("h"),
        Type::Int | Type::Uint | Type::Chr => Cow::Borrowed("w"),
        Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => Cow::Borrowed("l"),
        Type::Flt => Cow::Borrowed("s"),
        Type::Dbl => Cow::Borrowed("d"),
        Type::Str => Cow::Borrowed(":str"),
        Type::Struct(st) => Cow::Owned(format!(":__brief_ty_{}", st.name)),
        Type::Unit | Type::Never => unreachable!("zero-sized field skipped before QBE emission"),
    }
}

struct QbeTypeDesc {
    base: Cow<'static, str>,
    abi: Cow<'static, str>,
    load: Option<&'static str>,
    store: Option<&'static str>,
}

fn qbe_type_desc(types: &TypeTable, id: TypeId) -> QbeTypeDesc {
    match types.get(id) {
        Type::Byt | Type::Bln => QbeTypeDesc {
            base: Cow::Borrowed("w"),
            abi: Cow::Borrowed("ub"),
            load: Some("loadub"),
            store: Some("storeb"),
        },
        Type::Sht => QbeTypeDesc {
            base: Cow::Borrowed("w"),
            abi: Cow::Borrowed("sh"),
            load: Some("loadsh"),
            store: Some("storeh"),
        },
        Type::Usht => QbeTypeDesc {
            base: Cow::Borrowed("w"),
            abi: Cow::Borrowed("uh"),
            load: Some("loaduh"),
            store: Some("storeh"),
        },
        Type::Int | Type::Uint | Type::Chr => QbeTypeDesc {
            base: Cow::Borrowed("w"),
            abi: Cow::Borrowed("w"),
            load: Some("loadw"),
            store: Some("storew"),
        },
        Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => QbeTypeDesc {
            base: Cow::Borrowed("l"),
            abi: Cow::Borrowed("l"),
            load: Some("loadl"),
            store: Some("storel"),
        },
        Type::Flt => QbeTypeDesc {
            base: Cow::Borrowed("s"),
            abi: Cow::Borrowed("s"),
            load: Some("loads"),
            store: Some("stores"),
        },
        Type::Dbl => QbeTypeDesc {
            base: Cow::Borrowed("d"),
            abi: Cow::Borrowed("d"),
            load: Some("loadd"),
            store: Some("stored"),
        },
        Type::Str => QbeTypeDesc {
            base: Cow::Borrowed(":str"),
            abi: Cow::Borrowed(":str"),
            load: None,
            store: None,
        },
        Type::Struct(st) if st.size > 0 => {
            let name = format!(":__brief_ty_{}", st.name);
            QbeTypeDesc {
                base: Cow::Owned(name.clone()),
                abi: Cow::Owned(name),
                load: None,
                store: None,
            }
        }
        Type::Unit | Type::Never | Type::Struct(_) => {
            unreachable!("zero-sized type has no QBE representation")
        }
    }
}

pub(super) fn qbe_base_type(types: &TypeTable, id: TypeId) -> Cow<'static, str> {
    qbe_type_desc(types, id).base
}

pub(super) fn qbe_abi_type(types: &TypeTable, id: TypeId) -> Cow<'static, str> {
    qbe_type_desc(types, id).abi
}

pub(super) fn qbe_load_op(types: &TypeTable, id: TypeId) -> &'static str {
    qbe_type_desc(types, id)
        .load
        .expect("aggregate types are not loaded with scalar load ops")
}

pub(super) fn qbe_store_op(types: &TypeTable, id: TypeId) -> &'static str {
    qbe_type_desc(types, id)
        .store
        .expect("aggregate types are not stored with scalar store ops")
}
