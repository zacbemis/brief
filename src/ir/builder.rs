use std::collections::HashMap;

use crate::ir::inst::{
    BlockId, IrBlock, IrFunction, IrInst, IrLocal, IrTerminator, IrValue, TempId,
};
use crate::sema::TypedFunction;
use crate::types::{LocalId, TypeId, TypeTable};

pub(super) struct LoopFrame {
    pub(super) continue_block: BlockId,
    pub(super) break_block: BlockId,
    pub(super) broke: bool,
    pub(super) continued: bool,
}

struct OpenBlock {
    id: BlockId,
    instructions: Vec<IrInst>,
}

pub(super) struct FunctionLowerer<'a> {
    pub(super) types: &'a TypeTable,
    strings: &'a mut Vec<String>,
    string_map: &'a mut HashMap<String, u32>,
    pub(super) uses_str: &'a mut bool,
    pub(super) uses_str_eq: &'a mut bool,
    next_temp: u32,
    next_local: u32,
    next_block: u32,
    extra_locals: Vec<IrLocal>,
    blocks: Vec<IrBlock>,
    current: Option<OpenBlock>,
    pub(super) loop_stack: Vec<LoopFrame>,
}

pub(super) fn lower_function(
    func: &TypedFunction,
    is_exported: bool,
    types: &TypeTable,
    strings: &mut Vec<String>,
    string_map: &mut HashMap<String, u32>,
    uses_str: &mut bool,
    uses_str_eq: &mut bool,
) -> IrFunction {
    if types.unwrap_ref(func.return_type) == TypeId::STR
        || func
            .params
            .iter()
            .any(|p| types.unwrap_ref(p.ty) == TypeId::STR)
        || func
            .locals
            .iter()
            .any(|l| types.unwrap_ref(l.ty) == TypeId::STR)
    {
        *uses_str = true;
    }

    let params: Vec<IrLocal> = func
        .params
        .iter()
        .filter(|param| !types.is_zero_sized(param.ty))
        .map(|param| IrLocal {
            id: param.id,
            ty: param.ty,
        })
        .collect();

    let mut locals: Vec<IrLocal> = func
        .locals
        .iter()
        .filter(|local| !types.is_zero_sized(local.ty))
        .map(|local| IrLocal {
            id: local.id,
            ty: local.ty,
        })
        .collect();

    let mut lowerer = FunctionLowerer::new(
        func.local_count,
        types,
        strings,
        string_map,
        uses_str,
        uses_str_eq,
    );
    let result = lowerer.lower_fn_body(&func.body);
    if !lowerer.is_terminated() {
        lowerer.seal_block(IrTerminator::Ret(result));
    }
    locals.extend(lowerer.extra_locals);

    IrFunction {
        id: func.id,
        name: func.name.clone(),
        params,
        return_type: func.return_type,
        is_exported,
        locals,
        blocks: lowerer.blocks,
    }
}

impl<'a> FunctionLowerer<'a> {
    fn new(
        next_local: u32,
        types: &'a TypeTable,
        strings: &'a mut Vec<String>,
        string_map: &'a mut HashMap<String, u32>,
        uses_str: &'a mut bool,
        uses_str_eq: &'a mut bool,
    ) -> Self {
        Self {
            types,
            strings,
            string_map,
            uses_str,
            uses_str_eq,
            next_temp: 0,
            next_local,
            next_block: 1,
            extra_locals: Vec::new(),
            blocks: Vec::new(),
            current: Some(OpenBlock {
                id: BlockId(0),
                instructions: Vec::new(),
            }),
            loop_stack: Vec::new(),
        }
    }

    pub(super) fn is_terminated(&self) -> bool {
        self.current.is_none()
    }

    pub(super) fn push_inst(&mut self, inst: IrInst) {
        if let Some(block) = &mut self.current {
            block.instructions.push(inst);
        }
    }

    pub(super) fn intern_string(&mut self, value: &str) -> u32 {
        *self.uses_str = true;
        if let Some(&id) = self.string_map.get(value) {
            return id;
        }
        let id = self.strings.len() as u32;
        self.strings.push(value.to_string());
        self.string_map.insert(value.to_string(), id);
        id
    }

    pub(super) fn alloc_temp(&mut self) -> TempId {
        let id = TempId(self.next_temp);
        self.next_temp += 1;
        id
    }

    pub(super) fn alloc_local(&mut self, ty: TypeId) -> LocalId {
        let id = LocalId::new(self.next_local);
        self.next_local += 1;
        self.extra_locals.push(IrLocal { id, ty });
        id
    }

    pub(super) fn alloc_block(&mut self) -> BlockId {
        let id = BlockId(self.next_block);
        self.next_block += 1;
        id
    }

    pub(super) fn seal_block(&mut self, terminator: IrTerminator) {
        if let Some(block) = self.current.take() {
            self.blocks.push(IrBlock {
                id: block.id,
                instructions: block.instructions,
                terminator,
            });
        }
    }

    pub(super) fn switch_block(&mut self, id: BlockId) {
        debug_assert!(
            self.current.is_none(),
            "switching away from an unsealed basic block"
        );
        self.current = Some(OpenBlock {
            id,
            instructions: Vec::new(),
        });
    }
}

pub(super) fn dummy_value(ty: TypeId) -> IrValue {
    match ty {
        TypeId::BYT
        | TypeId::SHT
        | TypeId::USHT
        | TypeId::INT
        | TypeId::UINT
        | TypeId::LNG
        | TypeId::ULNG => IrValue::ConstInt(0),
        TypeId::BLN => IrValue::ConstBool(false),
        TypeId::FLT => IrValue::ConstFlt(0),
        TypeId::DBL => IrValue::ConstDbl(0),
        TypeId::CHR => IrValue::ConstChar(0),
        _ => IrValue::Unit,
    }
}
