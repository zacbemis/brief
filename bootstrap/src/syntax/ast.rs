use std::fmt;

use crate::diag::Span;
use crate::ops::BitwiseOp;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub uses: Vec<UseDecl>,
    pub module_aliases: Vec<ModuleAliasDecl>,
    pub modules: Vec<ModuleDecl>,
    pub types: Vec<TypeDecl>,
    pub extern_functions: Vec<ExternFunction>,
    pub functions: Vec<Function>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UseDecl {
    pub path: Path,
    pub alias: Option<(String, Span)>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParam {
    pub name: String,
    pub name_span: Span,
    /// Contracts every type argument must satisfy; empty for `Any` and `type`.
    pub bounds: Vec<ContractDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private(Span),
}

impl Visibility {
    pub fn is_private(self) -> bool {
        matches!(self, Self::Private(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleAliasDecl {
    pub visibility: Visibility,
    pub name: String,
    pub name_span: Span,
    pub path: Path,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractDecl {
    pub name: String,
    pub name_span: Span,
    pub type_args: Vec<TypeName>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleDecl {
    pub visibility: Visibility,
    pub name: String,
    pub name_span: Span,
    pub params: Vec<TypeParam>,
    pub contracts: Vec<ContractDecl>,
    pub uses: Vec<UseDecl>,
    pub module_aliases: Vec<ModuleAliasDecl>,
    pub modules: Vec<ModuleDecl>,
    pub types: Vec<TypeDecl>,
    pub extern_functions: Vec<ExternFunction>,
    pub functions: Vec<Function>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSegment {
    pub name: String,
    pub type_args: Vec<TypeName>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    pub segments: Vec<PathSegment>,
    pub span: Span,
}

impl Path {
    pub fn display_name(&self) -> String {
        let mut out = String::new();
        for (idx, seg) in self.segments.iter().enumerate() {
            if idx > 0 {
                out.push('.');
            }
            out.push_str(&seg.name);
            if !seg.type_args.is_empty() {
                out.push('(');
                for (arg_idx, arg) in seg.type_args.iter().enumerate() {
                    if arg_idx > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&arg.display_name());
                }
                out.push(')');
            }
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDecl {
    pub visibility: Visibility,
    pub name: String,
    pub name_span: Span,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDecl {
    pub visibility: Visibility,
    pub is_const: bool,
    pub is_ref: bool,
    pub name: Option<(String, Span)>,
    pub ty: TypeName,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKey {
    Named(String),
    Index(u64),
}

impl FieldKey {
    pub fn is_adr(&self) -> bool {
        matches!(self, Self::Named(name) if name == "adr")
    }
}

impl fmt::Display for FieldKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Named(name) => f.write_str(name),
            Self::Index(index) => write!(f, "{index}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Param {
    pub is_ref: bool,
    pub name: String,
    pub name_span: Span,
    pub ty: TypeName,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamGroup {
    Types(Vec<TypeParam>),
    Values(Vec<Param>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnType {
    pub is_ref: bool,
    pub ty: TypeName,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternFunction {
    pub visibility: Visibility,
    pub name: String,
    pub name_span: Span,
    pub params: Vec<Param>,
    pub return_type: Option<ReturnType>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    pub visibility: Visibility,
    pub name: String,
    pub is_contract: bool,
    pub name_span: Span,
    pub param_groups: Vec<ParamGroup>,
    pub return_type: Option<ReturnType>,
    pub body: Block,
}

impl Function {
    pub fn value_params(&self) -> impl Iterator<Item = &Param> {
        self.param_groups.iter().flat_map(|group| match group {
            ParamGroup::Types(_) => [].iter(),
            ParamGroup::Values(params) => params.iter(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeNameKind {
    Unit,
    Path(Path),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeName {
    pub kind: TypeNameKind,
    pub span: Span,
}

impl TypeName {
    pub fn display_name(&self) -> String {
        match &self.kind {
            TypeNameKind::Unit => "[]".to_string(),
            TypeNameKind::Path(path) => path.display_name(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Bitwise(BitwiseOp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeBinding {
    pub var: String,
    pub var_span: Span,
    pub ty: TypeName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ForKind {
    Infinite,
    Cond(Expr),
    Range {
        binding: Option<RangeBinding>,
        start: Expr,
        end: Expr,
        inclusive: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Let {
        is_ref: bool,
        name: String,
        name_span: Span,
        ty: TypeName,
        value: Expr,
        span: Span,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
        span: Span,
    },
    For {
        kind: ForKind,
        body: Block,
        span: Span,
    },
    Break {
        span: Span,
    },
    Cont {
        span: Span,
    },
    Ret {
        value: Option<Expr>,
        span: Span,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Pos,
    Not,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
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
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltinArg {
    Expr(Expr),
    RefType { ty: TypeName, span: Span },
}

impl BuiltinArg {
    pub fn span(&self) -> Span {
        match self {
            Self::Expr(expr) => expr.span,
            Self::RefType { span, .. } => *span,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgGroup {
    pub args: Vec<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExprKind {
    IntLit(u64),
    FloatLit(String),
    CharLit(char),
    StrLit(String),
    BoolLit(bool),
    UnitLit,
    ListLit(Vec<Expr>),
    NullLit,
    Ident(String),
    Builtin {
        name: String,
        name_span: Span,
        args: Vec<BuiltinArg>,
    },
    Call {
        callee: Path,
        groups: Vec<ArgGroup>,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        method_span: Span,
        groups: Vec<ArgGroup>,
    },
    StructLit {
        path: Path,
        args: Vec<Expr>,
    },
    FieldAccess {
        target: Box<Expr>,
        field: FieldKey,
        field_span: Span,
    },
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    Grouping(Box<Expr>),
    Block(Block),
    If {
        condition: Box<Expr>,
        then_branch: Block,
        else_branch: Option<Box<Expr>>,
    },
}
