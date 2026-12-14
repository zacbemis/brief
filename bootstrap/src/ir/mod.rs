mod bitwise;
mod builder;
mod cast;
mod expr;
mod hash;
pub mod inst;
mod place;
mod stmt;

use std::collections::HashMap;

use crate::sema::TypedProgram;

pub use inst::*;

pub fn lower(program: TypedProgram) -> IrProgram {
    let main_id = program.main_id;
    let main_args = program.main_args;
    let types = program.types;
    let mut strings = Vec::new();
    let mut string_map = HashMap::new();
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
                func.id == main_id && main_args.is_none(),
                &types,
                &mut strings,
                &mut string_map,
            )
        })
        .collect();

    IrProgram {
        types,
        strings,
        extern_functions,
        functions,
        main_id,
        main_args,
    }
}
