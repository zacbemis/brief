use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn merge(self, other: Span) -> Self {
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

impl Type {
    pub fn size(self) -> u32 {
        match self {
            Type::Byt | Type::Bln => 1,
            Type::Sht | Type::Usht => 2,
            Type::Int | Type::Uint | Type::Flt | Type::Chr => 4,
            Type::Lng | Type::Ulng | Type::Dbl => 8,
            Type::Str => 16,
            Type::Unit | Type::Never => 0,
        }
    }

    pub fn align(self) -> u32 {
        match self {
            Type::Byt | Type::Bln | Type::Unit | Type::Never => 1,
            Type::Sht | Type::Usht => 2,
            Type::Int | Type::Uint | Type::Flt | Type::Chr => 4,
            Type::Lng | Type::Ulng | Type::Dbl | Type::Str => 8,
        }
    }

    pub fn is_int(self) -> bool {
        matches!(
            self,
            Type::Byt | Type::Sht | Type::Usht | Type::Int | Type::Uint | Type::Lng | Type::Ulng
        )
    }

    pub fn is_signed_int(self) -> bool {
        matches!(self, Type::Sht | Type::Int | Type::Lng)
    }

    pub fn is_unsigned_int(self) -> bool {
        matches!(self, Type::Byt | Type::Usht | Type::Uint | Type::Ulng)
    }

    pub fn is_float(self) -> bool {
        matches!(self, Type::Flt | Type::Dbl)
    }

    pub fn is_numeric(self) -> bool {
        self.is_int() || self.is_float()
    }

    pub fn is_subword(self) -> bool {
        matches!(self, Type::Byt | Type::Sht | Type::Usht)
    }

    pub fn int_bounds(self) -> Option<(i128, i128)> {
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
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeTable {
    types: Vec<Type>,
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
        }
    }

    pub fn get(&self, id: TypeId) -> &Type {
        &self.types[id.index()]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub message: String,
    pub span: Option<Span>,
}

impl CompileError {
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span: Some(span),
        }
    }

    pub fn without_span(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            span: None,
        }
    }

    pub fn format_with_source(&self, path: &str, source: &str) -> String {
        match self.span {
            Some(span) => {
                let (line, col) = byte_offset_to_line_col(source, span.start);
                format!("{path}:{line}:{col}: error: {}", self.message)
            }
            None => format!("{path}: error: {}", self.message),
        }
    }
}

fn byte_offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let mut clamped = offset.min(source.len());
    while clamped > 0 && !source.is_char_boundary(clamped) {
        clamped -= 1;
    }
    let mut line = 1;
    let mut col = 1;
    for ch in source[..clamped].chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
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
