mod builder;
mod cast;
mod expr;
pub mod inst;
mod place;
mod stmt;

use std::collections::HashMap;

use crate::sema::TypedProgram;
use crate::types::TypeId;

pub use inst::*;

pub fn lower(program: TypedProgram) -> IrProgram {
    let main_id = program.main_id;
    let types = program.types;
    let mut strings = Vec::new();
    let mut string_map = HashMap::new();
    let mut uses_str = types.struct_order().iter().any(|&id| {
        types.get(id).as_struct().is_some_and(|st| {
            st.fields
                .iter()
                .any(|f| types.unwrap_ref(f.ty) == TypeId::STR)
        })
    });
    let mut uses_str_eq = false;
    let extern_functions = program
        .extern_functions
        .into_iter()
        .map(|ext| IrExternFunction {
            id: ext.id,
            name: ext.name,
            params: ext.params,
            return_type: ext.return_type,
        })
        .collect();
    let functions = program
        .functions
        .iter()
        .map(|func| {
            builder::lower_function(
                func,
                func.id == main_id,
                &types,
                &mut strings,
                &mut string_map,
                &mut uses_str,
                &mut uses_str_eq,
            )
        })
        .collect();

    IrProgram {
        types,
        strings,
        uses_str,
        uses_str_eq,
        extern_functions,
        functions,
    }
}
