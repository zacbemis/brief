use std::borrow::Cow;
use std::fmt::Write as _;

use crate::types::{StructType, Type, TypeId, TypeTable};

pub(super) fn needs_generic_mangle(qualified_name: &str) -> bool {
    qualified_name
        .bytes()
        .any(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'.'))
}

pub(super) fn push_generic_mangled(out: &mut String, qualified_name: &str) {
    for b in qualified_name.bytes() {
        if b.is_ascii_alphanumeric() {
            out.push(b as char);
        } else {
            let _ = write!(out, "_{b:02x}");
        }
    }
}

pub(super) fn push_mangled_segments(out: &mut String, qualified_name: &str) {
    for (idx, seg) in qualified_name.split('.').enumerate() {
        if idx > 0 {
            out.push('_');
        }
        let _ = write!(out, "{}{seg}", seg.len());
    }
}

fn qbe_struct_name(name: &str) -> String {
    if needs_generic_mangle(name) {
        let mut out = String::from(":__brief_gty_");
        push_generic_mangled(&mut out, name);
        out
    } else if name.contains('.') {
        let mut out = String::from(":__brief_mty_");
        push_mangled_segments(&mut out, name);
        out
    } else {
        format!(":__brief_ty_{name}")
    }
}

pub(super) fn emit_struct_type(out: &mut String, types: &TypeTable, st: &StructType) {
    let _ = write!(out, "type {} = {{ ", qbe_struct_name(&st.name));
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
        Type::Struct(st) => Cow::Owned(qbe_struct_name(&st.name)),
        Type::Unit | Type::Never => unreachable!("zero-sized field skipped before QBE emission"),
    }
}

pub(super) fn qbe_base_type(types: &TypeTable, id: TypeId) -> Cow<'static, str> {
    match types.get(id) {
        Type::Byt | Type::Bln | Type::Sht | Type::Usht | Type::Int | Type::Uint | Type::Chr => {
            Cow::Borrowed("w")
        }
        Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => Cow::Borrowed("l"),
        Type::Flt => Cow::Borrowed("s"),
        Type::Dbl => Cow::Borrowed("d"),
        Type::Str => Cow::Borrowed(":str"),
        Type::Struct(st) if st.size > 0 => Cow::Owned(qbe_struct_name(&st.name)),
        Type::Unit | Type::Never | Type::Struct(_) => {
            unreachable!("zero-sized type has no QBE representation")
        }
    }
}

pub(super) fn qbe_abi_type(types: &TypeTable, id: TypeId) -> Cow<'static, str> {
    match types.get(id) {
        Type::Byt | Type::Bln => Cow::Borrowed("ub"),
        Type::Sht => Cow::Borrowed("sh"),
        Type::Usht => Cow::Borrowed("uh"),
        Type::Int | Type::Uint | Type::Chr => Cow::Borrowed("w"),
        Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => Cow::Borrowed("l"),
        Type::Flt => Cow::Borrowed("s"),
        Type::Dbl => Cow::Borrowed("d"),
        Type::Str => Cow::Borrowed(":str"),
        Type::Struct(st) if st.size > 0 => Cow::Owned(qbe_struct_name(&st.name)),
        Type::Unit | Type::Never | Type::Struct(_) => {
            unreachable!("zero-sized type has no QBE representation")
        }
    }
}

pub(super) fn qbe_load_op(types: &TypeTable, id: TypeId) -> &'static str {
    match types.get(id) {
        Type::Byt | Type::Bln => "loadub",
        Type::Sht => "loadsh",
        Type::Usht => "loaduh",
        Type::Int | Type::Uint | Type::Chr => "loadw",
        Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => "loadl",
        Type::Flt => "loads",
        Type::Dbl => "loadd",
        Type::Str | Type::Struct(_) | Type::Unit | Type::Never => {
            unreachable!("aggregate or zero-sized type cannot use scalar load")
        }
    }
}

pub(super) fn qbe_store_op(types: &TypeTable, id: TypeId) -> &'static str {
    match types.get(id) {
        Type::Byt | Type::Bln => "storeb",
        Type::Sht | Type::Usht => "storeh",
        Type::Int | Type::Uint | Type::Chr => "storew",
        Type::Lng | Type::Ulng | Type::Ref(_) | Type::Adr(_) => "storel",
        Type::Flt => "stores",
        Type::Dbl => "stored",
        Type::Str | Type::Struct(_) | Type::Unit | Type::Never => {
            unreachable!("aggregate or zero-sized type cannot use scalar store")
        }
    }
}
