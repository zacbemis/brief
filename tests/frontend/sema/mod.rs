mod basics;
mod builtins;
mod collections;
mod contracts;
mod control_flow;
mod functions;
mod modules;
mod multifile;
mod param_modules;
mod pointers;
mod str_literals;
mod structs;
mod types_and_ops;
mod visibility;

use brief::check_source as compile;

fn check_err(source: &str) -> String {
    compile(source)
        .unwrap_err()
        .format_with_source("test.brf", source)
}
