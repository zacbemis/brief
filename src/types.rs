use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeId(u32);

impl TypeId {
    pub const BYT: Self = Self(0);
    pub const BLN: Self = Self(1);
    pub const SHT: Self = Self(2);
    pub const USHT: Self = Self(3);
    pub const INT: Self = Self(4);
    pub const UINT: Self = Self(5);
    pub const LNG: Self = Self(6);
    pub const ULNG: Self = Self(7);
    pub const FLT: Self = Self(8);
    pub const DBL: Self = Self(9);
    pub const CHR: Self = Self(10);
    pub const STR: Self = Self(11);
    pub const UNIT: Self = Self(12);
    pub const NEVER: Self = Self(13);

    pub fn new(index: u32) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FuncId(u32);

impl FuncId {
    pub fn new(index: u32) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExternFuncId(u32);

impl ExternFuncId {
    pub fn new(index: u32) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Callee {
    Defined(FuncId),
    Extern(ExternFuncId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LocalId(u32);

impl LocalId {
    pub fn new(index: u32) -> Self {
        Self(index)
    }

    pub fn index(self) -> usize {
        self.0 as usize
    }

    pub fn raw(self) -> u32 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructField {
    pub name: Option<String>,
    pub ty: TypeId,
    pub offset: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructType {
    pub name: String,
    pub fields: Vec<StructField>,
    pub size: u32,
    pub align: u32,
}

impl StructType {
    pub fn find_field(&self, name: &str) -> Option<&StructField> {
        self.fields.iter().find(|f| f.name.as_deref() == Some(name))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    Byt,
    Bln,
    Sht,
    Usht,
    Int,
    Uint,
    Lng,
    Ulng,
    Flt,
    Dbl,
    Chr,
    Str,
    Unit,
    Never,
    Struct(StructType),
    Ref(TypeId),
    Adr(TypeId),
}

impl Type {
    pub fn size(&self) -> u32 {
        match self {
            Type::Byt | Type::Bln => 1,
            Type::Sht | Type::Usht => 2,
            Type::Int | Type::Uint | Type::Flt | Type::Chr => 4,
            Type::Lng | Type::Ulng | Type::Dbl | Type::Ref(_) | Type::Adr(_) => 8,
            Type::Str => 16,
            Type::Unit | Type::Never => 0,
            Type::Struct(st) => st.size,
        }
    }

    pub fn align(&self) -> u32 {
        match self {
            Type::Byt | Type::Bln | Type::Unit | Type::Never => 1,
            Type::Sht | Type::Usht => 2,
            Type::Int | Type::Uint | Type::Flt | Type::Chr => 4,
            Type::Lng | Type::Ulng | Type::Dbl | Type::Str | Type::Ref(_) | Type::Adr(_) => 8,
            Type::Struct(st) => st.align,
        }
    }

    pub fn is_zero_sized(&self) -> bool {
        self.size() == 0
    }

    pub fn is_aggregate(&self) -> bool {
        matches!(self, Type::Str | Type::Struct(_)) && self.size() > 0
    }

    pub fn is_struct(&self) -> bool {
        matches!(self, Type::Struct(_))
    }

    pub fn as_struct(&self) -> Option<&StructType> {
        match self {
            Type::Struct(st) => Some(st),
            _ => None,
        }
    }

    pub fn is_int(&self) -> bool {
        matches!(
            self,
            Type::Byt | Type::Sht | Type::Usht | Type::Int | Type::Uint | Type::Lng | Type::Ulng
        )
    }

    pub fn is_signed_int(&self) -> bool {
        matches!(self, Type::Sht | Type::Int | Type::Lng)
    }

    pub fn is_unsigned_int(&self) -> bool {
        matches!(self, Type::Byt | Type::Usht | Type::Uint | Type::Ulng)
    }

    pub fn is_float(&self) -> bool {
        matches!(self, Type::Flt | Type::Dbl)
    }

    pub fn is_numeric(&self) -> bool {
        self.is_int() || self.is_float()
    }

    pub fn is_subword(&self) -> bool {
        matches!(self, Type::Byt | Type::Sht | Type::Usht)
    }

    pub fn int_bounds(&self) -> Option<(i128, i128)> {
        match self {
            Type::Byt => Some((0, i128::from(u8::MAX))),
            Type::Sht => Some((i128::from(i16::MIN), i128::from(i16::MAX))),
            Type::Usht => Some((0, i128::from(u16::MAX))),
            Type::Int => Some((i128::from(i32::MIN), i128::from(i32::MAX))),
            Type::Uint => Some((0, i128::from(u32::MAX))),
            Type::Lng => Some((i128::from(i64::MIN), i128::from(i64::MAX))),
            Type::Ulng => Some((0, i128::from(u64::MAX))),
            _ => None,
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Byt => f.write_str("byt"),
            Type::Bln => f.write_str("bln"),
            Type::Sht => f.write_str("sht"),
            Type::Usht => f.write_str("usht"),
            Type::Int => f.write_str("int"),
            Type::Uint => f.write_str("uint"),
            Type::Lng => f.write_str("lng"),
            Type::Ulng => f.write_str("ulng"),
            Type::Flt => f.write_str("flt"),
            Type::Dbl => f.write_str("dbl"),
            Type::Chr => f.write_str("chr"),
            Type::Str => f.write_str("str"),
            Type::Unit => f.write_str("[]"),
            Type::Never => f.write_str("never"),
            Type::Struct(st) => f.write_str(&st.name),
            Type::Ref(_) => f.write_str("ref"),
            Type::Adr(_) => f.write_str("adr"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeTable {
    types: Vec<Type>,
    struct_order: Vec<TypeId>,
    ref_types: HashMap<TypeId, TypeId>,
    adr_types: HashMap<TypeId, TypeId>,
}

impl TypeTable {
    pub fn new() -> Self {
        // Order must match TypeId constants.
        Self {
            types: vec![
                Type::Byt,
                Type::Bln,
                Type::Sht,
                Type::Usht,
                Type::Int,
                Type::Uint,
                Type::Lng,
                Type::Ulng,
                Type::Flt,
                Type::Dbl,
                Type::Chr,
                Type::Str,
                Type::Unit,
                Type::Never,
            ],
            struct_order: Vec::new(),
            ref_types: HashMap::new(),
            adr_types: HashMap::new(),
        }
    }

    pub fn get(&self, id: TypeId) -> &Type {
        &self.types[id.index()]
    }

    pub fn display(&self, id: TypeId) -> String {
        match self.get(id) {
            Type::Ref(inner) => format!("ref {}", self.display(*inner)),
            Type::Adr(inner) => format!("adr({})", self.display(*inner)),
            other => other.to_string(),
        }
    }

    pub fn ref_of(&mut self, inner: TypeId) -> TypeId {
        if let Some(id) = self.lookup_ref(inner) {
            return id;
        }
        let id = TypeId::new(self.types.len() as u32);
        self.types.push(Type::Ref(inner));
        self.ref_types.insert(inner, id);
        id
    }

    pub(crate) fn lookup_ref(&self, inner: TypeId) -> Option<TypeId> {
        self.ref_types.get(&inner).copied()
    }

    pub fn adr_of(&mut self, inner: TypeId) -> TypeId {
        if let Some(&id) = self.adr_types.get(&inner) {
            return id;
        }
        let id = TypeId::new(self.types.len() as u32);
        self.types.push(Type::Adr(inner));
        self.adr_types.insert(inner, id);
        id
    }

    pub fn as_ref(&self, id: TypeId) -> Option<TypeId> {
        match self.get(id) {
            Type::Ref(inner) => Some(*inner),
            _ => None,
        }
    }

    pub fn as_adr(&self, id: TypeId) -> Option<TypeId> {
        match self.get(id) {
            Type::Adr(inner) => Some(*inner),
            _ => None,
        }
    }

    pub fn unwrap_ref(&self, id: TypeId) -> TypeId {
        self.as_ref(id).unwrap_or(id)
    }

    pub fn add_struct(&mut self, name: String) -> TypeId {
        let id = TypeId::new(self.types.len() as u32);
        self.types.push(Type::Struct(StructType {
            name,
            fields: Vec::new(),
            size: 0,
            align: 1,
        }));
        id
    }

    pub fn set_struct_layout(
        &mut self,
        id: TypeId,
        fields: Vec<StructField>,
        size: u32,
        align: u32,
    ) {
        debug_assert!(
            !self.struct_order.contains(&id),
            "set_struct_layout called twice for struct {:?}",
            id
        );
        let Type::Struct(st) = &mut self.types[id.index()] else {
            unreachable!("set_struct_layout called on non-struct type");
        };
        st.fields = fields;
        st.size = size;
        st.align = align;
        self.struct_order.push(id);
    }

    pub fn struct_order(&self) -> &[TypeId] {
        &self.struct_order
    }

    pub fn is_zero_sized(&self, id: TypeId) -> bool {
        self.get(id).is_zero_sized()
    }

    pub fn is_aggregate(&self, id: TypeId) -> bool {
        self.get(id).is_aggregate()
    }

    pub fn lookup_primitive(&self, name: &str) -> Option<TypeId> {
        match name {
            "byt" => Some(TypeId::BYT),
            "bln" => Some(TypeId::BLN),
            "sht" => Some(TypeId::SHT),
            "usht" => Some(TypeId::USHT),
            "int" => Some(TypeId::INT),
            "uint" => Some(TypeId::UINT),
            "lng" => Some(TypeId::LNG),
            "ulng" => Some(TypeId::ULNG),
            "flt" => Some(TypeId::FLT),
            "dbl" => Some(TypeId::DBL),
            "chr" => Some(TypeId::CHR),
            "str" => Some(TypeId::STR),
            "[]" => Some(TypeId::UNIT),
            _ => None,
        }
    }
}

impl Default for TypeTable {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{Type, TypeId, TypeTable};

    #[test]
    fn type_table_matches_type_id_constants() {
        let table = TypeTable::new();
        let expected = [
            (TypeId::BYT, Type::Byt),
            (TypeId::BLN, Type::Bln),
            (TypeId::SHT, Type::Sht),
            (TypeId::USHT, Type::Usht),
            (TypeId::INT, Type::Int),
            (TypeId::UINT, Type::Uint),
            (TypeId::LNG, Type::Lng),
            (TypeId::ULNG, Type::Ulng),
            (TypeId::FLT, Type::Flt),
            (TypeId::DBL, Type::Dbl),
            (TypeId::CHR, Type::Chr),
            (TypeId::STR, Type::Str),
            (TypeId::UNIT, Type::Unit),
            (TypeId::NEVER, Type::Never),
        ];
        assert_eq!(table.types.len(), expected.len());
        for (idx, (id, ty)) in expected.into_iter().enumerate() {
            assert_eq!(id.index(), idx);
            assert_eq!(*table.get(id), ty);
        }
    }
}
