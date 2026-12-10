# Brief

Brief is a compiled programming language implemented in Rust (with zero external crate dependencies) that compiles to native executables via [QBE](https://c9x.me/compile/) and the system C compiler (`cc`).

## Prerequisites

- Rust (stable toolchain)
- [`qbe`](https://c9x.me/compile/) available in `PATH`
- A C compiler (`cc`) for assembling and linking

## Usage

Build the compiler:

```sh
cargo build --release
```

Compile and run a Brief program:

```sh
cargo run -- docs/examples/showcase.brf std/str.brf -o showcase
./showcase
echo $?
```

Emit QBE IL instead of linking an executable:

```sh
cargo run -- docs/examples/showcase.brf std/str.brf --emit-qbe
```

CLI syntax:

```text
usage: brief <input.brf>... [-o <output>] [--emit-qbe]
```

## Example

```text
type Point [
    x: int
    y: int
]

fn scale(ref p: Point, factor: int) {
    p.x *= factor
    p.y *= factor
}

fn main(): int {
    let p: Point = Point[3, 4]
    scale(p, 2)

    let total: int = 0
    for 0..3 {
        total += p.x + p.y
    }

    total
}
```

More examples live in [`docs/examples/`](docs/examples/).

## Standard library

Pass `std/str.brf` when using `std.Str`, a borrowed UTF-8 string view.
String literals require an expected type, for example `let label: std.Str = "brief"`.
`std.Str.from` validates runtime bytes; the caller must keep the backing bytes alive and unchanged.

Pass the memory module explicitly when building: `brief build main.brf std/memory.brf`.
Use `use std.memory` (or `use std.memory as mem`) to access `alloc`,
`alloc_zeroed`, `alloc_array`, `alloc_aligned`, `realloc`, `realloc_array`, and `free`.
Allocation returns `null` for zero sizes, invalid alignment, size overflow, or
allocator failure. `free(null)` is safe. Reallocating to zero frees the original
allocation; a failed nonzero reallocation leaves it intact. Keep the original
pointer until a nonzero reallocation succeeds.

## Currently Implemented

- **Primitives**: `byt`, `bln`, `sht`, `usht`, `int`, `uint`, `lng`, `ulng`, `flt`, `dbl`, `chr`, and unit `[]`, with checked explicit conversions
- **Control flow**: expression-oriented `if`/`else`, `for` loops (infinite, conditional, bound `for i: T in a..b` / `..=`, and anonymous `for a..b` / `..=`), `break`, `cont`, and `ret`
- **Functions**: explicit return types (omitted defaults to `[]`), direct and mutual recursion
- **Records & references**: value-semantic `type` structs, `ref` pointers with `.adr` rebinding/arithmetic, and bootstrap `null`
- **C FFI**: `extern fn` declarations linked directly against libc/C symbols

## Development

```sh
./scripts/check.sh   # fmt, check, and clippy
cargo test           # frontend, codegen, and end-to-end tests
cargo bench          # compiler pipeline benchmarks
```
