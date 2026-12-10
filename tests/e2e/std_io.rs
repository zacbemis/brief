use std::path::Path;

use crate::harness::{STR_SOURCE, compile_sources_and_output};

const IO_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/io.brf");
const LIBC_SOURCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/std/sys/libc.brf");

#[test]
fn prints_and_flushes_strings_to_stdout() {
    let output = compile_sources_and_output(
        "std_io_print",
        r#"
use std.IO
use std.Str

fn main(): int {
    IO.print("")
    IO.print("hello")
    IO.print(" ")
    IO.println("world")
    let utf8: Str = "café 🚀"
    IO.println(utf8)
    IO.print("a\0b")
    IO.flush()
    0
}
"#,
        &[
            Path::new(STR_SOURCE),
            Path::new(LIBC_SOURCE),
            Path::new(IO_SOURCE),
        ],
    );

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, "hello world\ncafé 🚀\na\0b".as_bytes());
}
