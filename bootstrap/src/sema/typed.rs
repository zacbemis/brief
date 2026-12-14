use crate::ops::BitwiseOp;
use crate::types::{Callee, ExternFuncId, FuncId, LocalId, TypeId, TypeTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MainArgsSpec {
    pub arr_str_ty: TypeId,
    pub str_ty: TypeId,
    pub str_from: FuncId,
    pub arr_from: FuncId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedProgram {
    pub types: TypeTable,
    pub extern_functions: Vec<TypedExternFunction>,
    pub functions: Vec<TypedFunction>,
    pub main_id: FuncId,
    pub main_args: Option<MainArgsSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedExternFunction {
    pub id: ExternFuncId,
    pub name: String,
    pub params: Vec<TypeId>,
    pub return_type: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedLocal {
    pub id: LocalId,
    pub name: String,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedFunction {
    pub id: FuncId,
    pub name: String,
    pub params: Vec<TypedLocal>,
    pub return_type: TypeId,
    pub locals: Vec<TypedLocal>,
    pub local_count: u32,
    pub body: TypedBlock,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedBlock {
    pub stmts: Vec<TypedStmt>,
    pub tail: Option<Box<TypedExpr>>,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedForKind {
    Infinite,
    Cond(TypedExpr),
    Range {
        var: LocalId,
        start: TypedExpr,
        end: TypedExpr,
        inclusive: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedPlace {
    pub kind: TypedPlaceKind,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedPlaceKind {
    Local(LocalId),
    Deref(Box<TypedExpr>),
    Field { base: Box<TypedPlace>, offset: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedAssignOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Bitwise(BitwiseOp),
    PtrAdd { elem_size: u32 },
    PtrSub { elem_size: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedPtrOp {
    Add,
    Sub,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedStmt {
    Init {
        local: LocalId,
        ty: TypeId,
        value: TypedExpr,
    },
    Assign {
        target: TypedPlace,
        op: TypedAssignOp,
        value: TypedExpr,
    },
    For {
        kind: TypedForKind,
        body: TypedBlock,
    },
    Break,
    Cont,
    Ret(Option<TypedExpr>),
    Expr(TypedExpr),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypedExpr {
    pub kind: TypedExprKind,
    pub ty: TypeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedUnaryOp {
    Neg,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedBinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Bitwise(BitwiseOp),
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedLogicalOp {
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedExprKind {
    IntLit(i128),
    FloatLit(u64),
    CharLit(u32),
    StrLit {
        value: String,
        from_callee: Callee,
    },
    BoolLit(bool),
    UnitLit,
    NullLit,
    Trap,
    StackAlloc {
        elem_ty: TypeId,
        count: Box<TypedExpr>,
    },
    Local(LocalId),
    AddrOf(Box<TypedPlace>),
    Deref(Box<TypedExpr>),
    CastPtr(Box<TypedExpr>),
    PtrArith {
        op: TypedPtrOp,
        base: Box<TypedExpr>,
        offset: Box<TypedExpr>,
        elem_size: u32,
    },
    Call {
        callee: Callee,
        args: Vec<TypedExpr>,
    },
    ListLit {
        elem_ty: TypeId,
        elements: Vec<TypedExpr>,
        from_callee: Callee,
    },
    StructLit {
        ty: TypeId,
        fields: Vec<TypedExpr>,
    },
    FieldAccess {
        target: Box<TypedExpr>,
        offset: u32,
    },
    Cast {
        expr: Box<TypedExpr>,
        target: TypeId,
    },
    /// Scrambles an integer-like primitive (or a `@hash` contract result) into a `ulng`.
    Hash(Box<TypedExpr>),
    Unary {
        op: TypedUnaryOp,
        operand: Box<TypedExpr>,
    },
    Binary {
        op: TypedBinaryOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
    Logical {
        op: TypedLogicalOp,
        lhs: Box<TypedExpr>,
        rhs: Box<TypedExpr>,
    },
    Block(TypedBlock),
    If {
        condition: Box<TypedExpr>,
        then_branch: TypedBlock,
        else_branch: Option<Box<TypedExpr>>,
    },
}
