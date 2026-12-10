use crate::types::{Callee, ExternFuncId, FuncId, LocalId, TypeId, TypeTable};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TempId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrProgram {
    pub types: TypeTable,
    pub strings: Vec<String>,
    pub uses_str: bool,
    pub uses_str_eq: bool,
    pub extern_functions: Vec<IrExternFunction>,
    pub functions: Vec<IrFunction>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrExternFunction {
    pub id: ExternFuncId,
    pub name: String,
    pub params: Vec<TypeId>,
    pub return_type: TypeId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrLocal {
    pub id: LocalId,
    pub ty: TypeId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrFunction {
    pub id: FuncId,
    pub name: String,
    pub params: Vec<IrLocal>,
    pub return_type: TypeId,
    pub is_exported: bool,
    pub locals: Vec<IrLocal>,
    pub blocks: Vec<IrBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrBlock {
    pub id: BlockId,
    pub instructions: Vec<IrInst>,
    pub terminator: IrTerminator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrConvOp {
    ExtUb,
    ExtSh,
    ExtUh,
    ExtSw,
    ExtUw,
    TruncLw,
    ExtS,
    TruncD,
    SwToF,
    UwToF,
    SlToF,
    UlToF,
    SToSi,
    SToUi,
    DToSi,
    DToUi,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrInst {
    StackAlloc {
        dst: TempId,
        align: u32,
        size: IrValue,
    },
    Load {
        dst: TempId,
        ty: TypeId,
        local: LocalId,
    },
    Store {
        ty: TypeId,
        value: IrValue,
        local: LocalId,
    },
    InitStr {
        addr: IrValue,
        string_id: u32,
        len: u64,
    },
    FieldAddr {
        dst: TempId,
        base: IrValue,
        offset: u32,
    },
    LoadPtr {
        dst: TempId,
        ty: TypeId,
        addr: IrValue,
    },
    StorePtr {
        ty: TypeId,
        value: IrValue,
        addr: IrValue,
    },
    StrEq {
        dst: TempId,
        lhs: IrValue,
        rhs: IrValue,
        negate: bool,
    },
    Call {
        dst: Option<TempId>,
        ty: TypeId,
        callee: Callee,
        args: Vec<(TypeId, IrValue)>,
    },
    Binary {
        dst: TempId,
        ty: TypeId,
        operand_ty: TypeId,
        op: IrBinOp,
        lhs: IrValue,
        rhs: IrValue,
    },
    Convert {
        dst: TempId,
        dst_ty: TypeId,
        op: IrConvOp,
        value: IrValue,
    },
    Neg {
        dst: TempId,
        ty: TypeId,
        operand: IrValue,
    },
    Not {
        dst: TempId,
        ty: TypeId,
        operand: IrValue,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IrTerminator {
    Ret(IrValue),
    Jmp(BlockId),
    Jnz {
        cond: IrValue,
        then_block: BlockId,
        else_block: BlockId,
    },
    Trap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValue {
    ConstInt(i128),
    ConstFlt(u32),
    ConstDbl(u64),
    ConstChar(u32),
    ConstBool(bool),
    LocalAddr(LocalId),
    Unit,
    Temp(TempId),
}
