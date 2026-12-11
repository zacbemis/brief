# Brief

Brief is a compiled programming language implemented in Rust (with zero external crate dependencies) that compiles to native executables via a bundled [QBE](https://c9x.me/compile/) backend and the system C compiler (`cc`).

## Prerequisites

- **Building `brief` from source**: Rust (stable toolchain) and a C compiler (`cc`)
- **Running a prebuilt `brief` binary**: only a C compiler (`cc`) for assembling and linking (`qbe` and `std` are bundled inside the `brief` executable)

## Usage

Build the compiler:

```sh
cargo build --release
```

Compile and run a Brief program (standard library modules are embedded and loaded automatically):

```sh
./target/release/brief docs/examples/showcase.brf -o showcase
./showcase
echo $?
```

Emit QBE IL instead of linking an executable:

```sh
./target/release/brief docs/examples/showcase.brf --emit-qbe
```

CLI syntax:

```text
usage: brief [build] <input.brf>... [-o <output>] [--emit-qbe] [--no-std]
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

Standard library modules (`std.Arr`, `std.Vec`, `std.Str`, `std.IO`, `std.memory`, `std.Sys.LibC`) are embedded in the `brief` binary and loaded automatically on demand whenever referenced via `use std.*` or qualified `std.*` paths. Pass `--no-std` (or pass explicit `std/*.brf` files) to override them.

- `std.Str` — borrowed UTF-8 string view (`@StrLiteral`, `@Index`, `@Eq`, `@Ord`). String literals require an expected type, e.g. `let label: std.Str = "brief"`.
- `std.Arr(T)` / `std.Vec(T)` — fixed-length views and heap-allocated growable arrays (`@Sequence`, `@Index`).
- `std.IO` — `print`, `println`, and `flush` backed by `std.Sys.LibC`.
- `std.memory` — `alloc`, `alloc_zeroed`, `alloc_array`, `alloc_aligned`, `realloc`, `realloc_array`, and `free`. Allocation returns `null` for zero sizes, invalid alignment, size overflow, or allocator failure; `free(null)` is safe.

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
