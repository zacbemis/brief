# Brief

Brief is a compiled programming language. Its stage-0 compiler is written in Rust with no crate dependencies. The `brief` binary bundles [QBE](https://c9x.me/compile/) and the standard library, so compiling programs only requires a system C compiler (`cc`). The stage-1 compiler also has an LLVM backend used by `--release`, `--small`, and `--emit-llvm`; linked `--release`/`--small` builds require Clang (`$CLANG` or `clang` from `PATH`).

## Setup

Install `brief` into your `PATH` (requires Rust and `cc`):

```sh
cargo install --locked --path bootstrap
```

Or build a standalone binary to copy/share (`build/release/brief`):

```sh
make release
```

## Usage

Compile and run a program:

```sh
brief examples/tic_tac_toe.brf -o tic_tac_toe
./tic_tac_toe
```

Emit QBE IL instead of linking an executable:

```sh
brief examples/base.brf --emit-qbe
```

```text
usage: brief [build] <input.brf>... [-o <output>] [--emit-qbe] [--no-std] [--release]
```

Stage 0 `brief` is QBE-only: by default it builds an unstripped executable with QBE (`$QBE` or `qbe` from `PATH`) and the C compiler (`$CC` or `cc`), and `--release` keeps QBE while stripping and passing compact-layout linker flags to `cc`. Stage 1 (`build/brief-stage1`) adds LLVM output and `--small`; see [Bootstrap](#bootstrap) below.

## Example

```text
use std.IO

mod Point {
    pub type Point [
        x: int
        y: int
    ]

    pub fn scale(ref self: Point, factor: int) {
        self.x *= factor
        self.y *= factor
    }
}

fn main(): int {
    let p: Point = Point[3, 4]
    p.scale(2)
    IO.println("done")
    p.x + p.y
}
```

When a module declares a type with the same name, the module path also names
that type. For example, `mod Arr(T: Any)` declares `type Arr`, so `Arr(int)`
is the type in `let a: Arr(int) = Arr(int).empty()`. Inside the module, `Arr`
refers to the current specialization. Module aliases work the same way. Other
member types always use their own names, such as `Point.Bounds`.

More examples live in [`examples/`](examples/).

### Command-line arguments

Use `fn main(args: std.Arr(std.Str)): int` to receive command-line arguments.
The first entry is the program name (`argv[0]`); returning an `int` sets the
exit status. Use `fn main(): int` if you don't need the arguments.

### Const fields

`type Header [const version: int]` lets construction initialize `version` but
does not allow replacing it or taking a mutable reference to it. Const applies
to the field's storage, not to data reached through references it contains.
For example, you can read the length of a const `std.Vec(int)` field and update
its elements, but you cannot resize or free it through that field.

### Visibility

Inside a module, items are private by default. The declaring module
and its descendants can access them, and all instantiations of a parameterized
module share that access. Write `pub` before `mod`, `type`, `fn`, or `extern fn`
to expose an item. A nested module split across files must use `pub` in every
file or in none. To re-export a module, write `pub mod Alias = Path`; `use`
bindings are file-local and cannot be public.

Visibility applies to the whole struct. Fields can use `const` and `ref`, but
never `pub`. A type with the same name as its module can be named wherever the
module is reachable, including through a public alias.

```text
mod Counter {
    type Counter [count: int]

    pub fn new(): Counter { Counter[0] }
    pub fn tick(ref self: Counter) { self.count += 1 }
    pub fn get(self: Counter): int { self.count }
}
```

Here `Counter` is opaque. Callers can pass and return it, call `Counter.new()`
and public methods, and use `@size(Counter)` and `@align(Counter)`. They cannot
read or write `count` or construct `Counter[0]`. This restriction also applies
to `Token[]` for an opaque type with no fields.

Writing `pub type Counter [count: int]` makes the type transparent: all fields
and `[...]` construction are public. A differently named `type Helper` inside
`Counter` is private in both name and fields, even if a public function returns
one. Use `pub type Helper` to expose `Counter.Helper` and its fields together.
Contract functions such as `pub fn @index` must be public.

Top-level items and fields of top-level types are visible throughout the
program. `pub` is rejected there. `priv` is reserved, not a modifier.

### Numeric limits

`@min(T)` and `@max(T)` give the smallest and largest representable values of a
numeric type, such as `@max(int)`. For `flt` and `dbl`, these are the most
negative and most positive finite values.

### Bitwise operators

Both compiler stages support `~`, `&`, `^`, `|`, `<<`, `>>`, and their binary
compound assignments. They follow C precedence, but do not promote narrow
integers. `&`, `^`, and `|` require matching integer types. A shift accepts any
integer count and keeps the left operand's type. Left shifts discard high bits;
right shifts sign-extend signed integers and zero-fill unsigned integers.
Negative counts and counts at least the left operand's bit width trap.

In stage 0, `&` still joins contract bounds in declarations such as `@Eq & @Hash`.
[`examples/bitwise.brf`](examples/bitwise.brf) exits with status `42` under both
compilers.

### Hashing

`@hash(value)` returns a well-mixed `ulng` for `byt`, `bln`, `chr`, and the
integer types. A module makes its same-named type hashable by declaring `@Eq & @Hash`
and defining `@hash` as below; equal values must hash equally. Module type
parameters can require these operations with bounds such as `K: @Hash` or
`T: @Ord & @Eq`, which are checked when the module is instantiated.

```text
mod Point: @Eq & @Hash {
    pub type Point [x: int, y: int]

    pub fn @eq(self: Point, other: Point): bln { self.x == other.x && self.y == other.y }
    pub fn @hash(self: Point): ulng { @hash(self.x) * 31 + @hash(self.y) }
}

fn main(): int {
    let seen: std.Set(Point) = [Point[1, 2], Point[1, 2]]
    let ages: std.Map(std.Str, int) = std.Map(std.Str, int).new()
    ages.add("ann", 31)
    ages.("ann") += 1
    @convert(int, seen.len()) + ages.("ann") - 33
}
```

See [docs/std-collections.md](docs/std-collections.md) for the API shared by
all collections.

## Function parameter groups

Functions can have multiple parenthesized parameter groups. Each group contains
either compile-time parameters declared as `T: type` or runtime parameters such
as `value: T` and `ref a: T`. Type parameters are available throughout the
function signature and body.

```text
fn identity(T: type)(value: T): T {
    value
}

fn swap(T: type)(ref a: T, ref b: T) {
    let temp: T = a
    a = b
    b = temp
}

fn main(): int {
    let a: int = identity(int)(1)
    let b: int = 2
    swap(int)(a, b)
    a - 2
}
```

Calls supply every group in declaration order. Type arguments are explicit and
don't become runtime arguments. Functions with multiple runtime groups work
the same way: `fn add(a: int)(b: int): int { a + b }` is called as `add(1)(2)`.
Generic function bodies are type-checked when specialized.

## Standard library

`std` modules are embedded in `brief` and loaded automatically when referenced (`--no-std` disables auto-loading):

- `std.Str` — borrowed UTF-8 string view
- `std.Arr(T)` / `std.Vec(T)` — fixed-length views and heap-allocated growable arrays
- `std.Map(K, V)` / `std.Set(T)` — hash map and hash set for keys satisfying `@Hash`. Traverse with `Map.key_at(i)` and `Map.values().(i)`, or `Set.value_at(i)`.
- `std.Arena` — bump allocator over chained chunks: `alloc`/`alloc_zeroed` (size + power-of-two alignment), `create(T)` for a single value, `alloc_array(T)` returning an `Arr(T)`, `reset` (keeps the newest chunk), and `free`. Allocation failures and invalid alignments trap.
- `std.IO` — `print`, `println`, `eprint`, `eprintln`, and `flush`
- `std.File` — file I/O (`open`, `read`, `write`, `write_str`, `read_all`, `has_error`, `flush`, `close`)
- `std.Process` — subprocess execution (`run`)
- `std.Byt` / `std.Sht` / `std.Usht` / `std.Int` / `std.Uint` / `std.Lng` / `std.Ulng` / `std.Flt` / `std.Dbl` — numeric `parse` and `to_str`. Floating-point `parse` accepts finite numbers only. Release strings from `to_str` with `std.memory.free(s.data)` when done.
- `std.memory` — `alloc`, `alloc_zeroed`, `alloc_array`, `alloc_aligned`, `realloc`, `realloc_array`, and `free`

## Bootstrap

The [Rust bootstrap compiler](bootstrap/) is stage 0. It builds the
[compiler written in Brief](compiler/), which is stage 1. Stage 1 rebuilds
itself with `make stage2`, and `make bootstrap-test` checks that the resulting
stage-2 compiler produces the same results on the shared examples. Stage 1 currently
compiles multiple `.brf` inputs as one program. `main` either takes no
parameters or a single `args: Arr(Str)` parameter; in the latter case the
compiler emits the C entry wrapper that builds the argument array. Functions can be called before their definition, including
across files and in recursive calls. They can take multiple runtime parameter
groups: `fn add(a: int)(b: int): int { a + b }` is called as `add(20)(22)`.
They can also take explicit type groups, as in
`fn identity(T: type)(value: T): T { value }` called as `identity(int)(42)`.
The compiler checks and emits one concrete function for each distinct set of
type arguments used. Type arguments are not passed at runtime. Omitting the
return type means `[]`.

Stage 1 supports plain `mod` declarations, nested modules, qualified names,
`use` imports and aliases, and `mod Alias = Path`. A module can span multiple
files; `use` bindings only apply in the file that declares them. A module path
also names its same-named record, if it has one. Stage 1 supports parameterized
modules such as `mod Box(T: Any)` and paths like `Box(int).new`. Aliases with
the same type arguments share an instance. Stage 1 follows the same
[visibility rules](#visibility): `type Box` in `mod Box` is opaque, while
`pub type Box` exposes every field. Instances share their template's private access.
A dotted call on a value, `value.f(args)`, passes `value` as the first runtime
argument. The receiver's record module takes precedence over lexical lookup.
The first parameter determines whether the value is copied or passed by
reference. A qualified call such as `Module.f(args)` adds no argument.

Locals, parameters, and returns support `byt`, `sht`, `usht`, `int`, `uint`,
`lng`, `ulng`, `flt`, `dbl`, `bln`, `chr`, and `[]`. Stage 1 supports assignment,
numeric compound assignment, and nested blocks.
Use `ret` or a final expression to return a value. `if`, `else if`, and `else`
accept `bln` conditions and evaluate only the selected branch. An `if` expression
without a final `else` has type `[]` unless it diverges; branches used as a value
must agree in type, excluding branches that return early.

Use `for { ... }` for an infinite loop, `for condition { ... }` for a `bln`
condition rechecked on each iteration, and `for i: int in start..end { ... }`
or `for start..end { ... }` for integer ranges. `..` excludes the end, `..=`
includes it, and the bounds are evaluated once. `break` exits the innermost
loop; `cont` advances a range or goes back to the condition or body.

Numeric expressions keep their operand width: integer arithmetic wraps except
that division and remainder trap on zero or signed overflow. Floating-point
arithmetic uses IEEE semantics, and `%` is integer-only. Comparisons support
matching scalar operands, with ordering limited to numbers and Unicode
characters. Boolean operators are `!`, `&&`, and `||`, with short-circuiting
for the latter two. Stage 1 also supports fixed-width bitwise operators and
checked shifts. `@convert(Type, value)` supports numeric conversions and
`uint` ↔ `chr`. Out-of-range integer conversions and invalid Unicode scalars
trap. Float-to-integer conversion truncates toward zero and traps on NaN,
infinity, or a result outside the destination type's range.

Declare a record with `type Pair [first: int, second: int]` and construct it
with `Pair[20, 22]`. Access named fields with `pair.first` and unnamed fields
by position with `.0`, `.1`, and so on. Records passed or assigned by value are
copied; `ref` fields still refer to their original targets. Records can nest
by value and recurse through `ref` fields. A bare `[]` is unit; `Empty[]` is the
constructor for a separately declared `type Empty []`.

Use `ref name: Type = value` to refer to an existing value, a `ref` result,
an explicit address, or `null`. Functions can take `ref` parameters and return
`ref Type`. Reading or assigning through a reference accesses its pointee.
Use `.adr` to get an address or rebind a reference. Addresses of the same type
can be compared, and adding or subtracting an integer offset steps in units
of the pointee type. `@cast(Type, address)` changes the pointee type;
`@stack(Type, count)` allocates an uninitialized buffer in the current
function's stack frame and returns `null` for a zero count.

Stage 1 also supports `@min` and `@max` for numeric types, `@size` and `@align`
for scalar, record, unit, and `ref` types and unevaluated expressions, `@hash`
for integers, `bln`, and `chr`, and `@trap()` to halt execution. It emits QBE
IL with `--emit-qbe` or LLVM IR with `--emit-llvm`. `extern fn` calls a C symbol by its unmangled name; parameters
and returns can be scalars or references, and a return may be `[]` (C `void`).
Pass records by reference at the C boundary. Declarations in different modules
that link to the same C symbol must have matching signatures.

Modules can implement `@Eq`, `@Ord`, and `@Hash` on their same-named record.
Stage 1 uses those contracts for comparisons, `@hash`, and module type parameter
bounds. `@Index` supplies `value.(key)` and positional access when there is no
unnamed field at that position. Reference-returning indexes can be read,
assigned through, or borrowed. Modules can also declare `@StrLiteral` and
`@Sequence` to construct their type from `"text"` and `[a, b, c]` literals.
Identical string literals share one static buffer.

Stage 1 loads the standard library from `$BRIEF_STD` when set, otherwise from
`std` next to the executable or the first input, and finally from `std` in the
working directory; `--no-std` disables that. Stage 1 supports both backends:
its default dev build uses the QBE backend and `$QBE`/`qbe` plus `$CC`/`cc`
(unstripped, like stage 0), while `--release`, `--small`, and `--emit-llvm` use
the LLVM backend. Stage 0 (`bootstrap/src/`) remains QBE-only.

Stage 1 (`build/brief-stage1`) command line:

```text
usage: brief [build] <input.brf>... [-o <output>] [--emit-qbe] [--emit-llvm] [--no-std] [--small] [--release]
```

- Default dev builds emit QBE IL, assemble/link with `$QBE`/`qbe` and `$CC`/`cc`, and stay unstripped.
- `--emit-qbe` writes QBE IL to stdout (or the `-o` path) without linking. It cannot be combined with `--emit-llvm`, `--release`, or `--small`.
- `--emit-llvm` writes LLVM IR to stdout (or the `-o` path) without linking. `--emit-llvm --small` adds `minsize optsize` to every defined function; `--emit-llvm --release` emits the same IR without `minsize optsize` (`--release` only affects linked builds). `--emit-llvm` cannot be combined with `--emit-qbe`.
- `--release` and `--small` are mutually exclusive. Both emit LLVM IR and invoke Clang (`$CLANG` or `clang`) exactly once with `-O2` or `-Oz`, `-Wno-override-module`, `-s`, and (on Linux/ELF) compact-layout linker flags (`-z noseparate-code`, `--build-id=none`, `--gc-sections`). `--small` also adds `minsize optsize` function attributes to the LLVM IR.

```sh
make stage1
build/brief-stage1 --emit-qbe examples/bootstrap.brf
build/brief-stage1 --emit-llvm examples/bootstrap.brf
build/brief-stage1 --emit-llvm --small examples/bootstrap.brf
build/brief-stage1 --emit-llvm --release examples/bootstrap.brf
build/brief-stage1 examples/bootstrap.brf
build/brief-stage1 --release examples/bootstrap.brf -o bootstrap-release
build/brief-stage1 --small examples/bootstrap.brf -o bootstrap-small
```

[`examples/bootstrap.brf`](examples/bootstrap.brf) grows with stage 1 and
must return `42` under both compilers. To compare their generated QBE IL:

```sh
make stage1
build/debug/brief examples/bootstrap.brf --emit-qbe
build/brief-stage1 --emit-qbe examples/bootstrap.brf
# With multiple inputs: build/brief-stage1 --emit-qbe main.brf helpers.brf
```

The IL need not be identical. `make bootstrap-test` assembles and runs both
outputs and compares their results (requires `clang` and `size` for the stage-1
LLVM tests; no separate QBE install is needed). It also keeps `examples/add.brf`
as the original smoke test (exit status `2`).

Stage 1 follows the same pipeline as `bootstrap/src/`:

```text
compiler/
├── main.brf          CLI
├── source.brf        Input files and source offsets
├── lib.brf           compiler pipeline
├── diag.brf          source spans and diagnostics
├── syntax/           lexer, AST, and parser
├── sema/             validation and typed program
├── ir/               lowering to a backend-independent program
├── backend/qbe/      QBE IL emission
├── backend/llvm/     LLVM IR emission
└── sources.txt       ordered source list shared by the build and tests
```

Add new stage-1 source files to `compiler/sources.txt` as the compiler grows.

## Development

- [`bootstrap/`](bootstrap/) — Rust compiler, Cargo manifest, and benchmarks
- [`compiler/`](compiler/) — compiler written in Brief
- [`std/`](std/) and [`vendor/qbe/`](vendor/qbe/) — shared standard library and backend
- [`tests/`](tests/) and [`examples/`](examples/) — compiler tests and example programs
- `build/` — gitignored build artifacts

```sh
make stage0  # build/debug/brief
make check   # fmt, check, and clippy
make test    # frontend, codegen, and end-to-end tests (requires clang and size)
make bench   # compiler pipeline benchmarks
```

For Cargo options directly, pass `--manifest-path bootstrap/Cargo.toml`.
