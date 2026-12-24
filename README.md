# Brief

Brief is a compiled programming language. Its self-hosted compiler emits LLVM IR and uses Clang to build executables.

## Setup

`bootstrap/brief.ll.gz` is currently a Linux LLVM IR seed. Building requires Make, gzip, and Clang. Set `CLANG` to a single executable name or path, not a command with arguments.

```sh
make
export PATH="$PWD/build:$PATH"
```

`make release` builds an optimized `build/brief`; `make small` builds a size-optimized one, and `make static` builds a statically linked one. If you move the compiler, set `BRIEF_STD` to the absolute path of the `std/` directory.

## Usage

Compile and run a program:

```sh
brief examples/tic_tac_toe.brf -o tic_tac_toe
./tic_tac_toe
```

Emit LLVM IR instead of linking an executable:

```sh
brief examples/base.brf --emit-llvm
```

```text
usage: brief [build] <input.brf>... [<object.o|lib.a>...] [-o <output>] [-g] [-c] [--emit-llvm] [--no-std] [--no-libc] [--small] [--release] [--lto] [--static] [--sanitize=address] [--target <triple>] [--cpu <name>] [-l <lib>] [-L <dir>]
```

Clang (`$CLANG` or `clang`) defaults to `-O0`. Use `--release` for `-O2` or `--small` for `-Oz`; both strip the executable (`-s`) unless `-g` is given, use section GC and compact ELF layout (`--gc-sections`, `-z noseparate-code`, `--build-id=none`), and omit unwind/ident/PLT metadata. When `BRIEF_LD` is unset, optimized modes use `ld.lld` if found; when `BRIEF_LD` is set to an executable file, it is passed via `--ld-path` (otherwise Clang's default linker is used). `--small` also passes `--icf=safe` when using `ld.lld`. `--emit-llvm` writes to stdout or `-o` without linking. It supports `--small` to add `minsize optsize` function attributes. `--release` conflicts with both `--small` and `--emit-llvm`.

`-c` compiles `.brf` inputs to an object file without linking. Without `-o` it writes `<stem>.o`, using the default output stem and avoiding input paths. It is compatible with `--release`, `--small`, `-g`, `--target`, `--cpu`, `--no-std`, and `--sanitize`, but omits linker-only flags (`-s`, `-Wl,...`, `-fuse-ld`, `--ld-path`, `-static`, `-L`, `-l`, and object inputs). `-c` conflicts with `--emit-llvm`, `--static`, `--lto`, `.o`/`.a` inputs, `-l`, and `-L`.

`--sanitize=address` (or `--sanitize address`) enables AddressSanitizer: emitted Brief functions carry `sanitize_address` and `"frame-pointer"="all"` attributes, and Clang receives `-fsanitize=address` and `-fno-omit-frame-pointer` when compiling or linking. It is compatible with `--emit-llvm` and `-c`, but conflicts with `--static`. Unknown sanitizer names and repeated `--sanitize` options are rejected. `--lto` enables ThinLTO (`-flto=thin`) in `--release` or `--small` builds; it requires one of those modes and conflicts with `--emit-llvm` and `-c`.

`--no-libc` builds zero-libc static Linux executables for x86_64 or aarch64 targets. It emits a naked `_start` entrypoint that calls a hidden `__brief_start` wrapper, which invokes the program's internal `__brief_main` and exits through the `exit_group` syscall. When `main(args: Arr(Str))` is used, the wrapper copies `argv` strings with an inline loop and directly maps and unmaps the argument array with `mmap`/`munmap`. LLVM emits local `memcpy`/`memmove`/`memset`/`memcmp`/`bcmp` routines and a 256-byte zero-initialized heap slot for `std.memory`, and links with `-nostdlib -static` (with section GC in unoptimized builds). `--no-libc` requires an x86_64 or aarch64 Linux target, conflicts with `--sanitize`, `-l`, and `-L`, and otherwise composes with `-g`, `-c`, `--emit-llvm`, `--static`, `--target`, `--cpu`, `--no-std`, `.o`/`.a` inputs, and `--release`/`--small`/`--lto`. Under `--no-libc`, `std.IO`, `std.File`, `std.memory`, and floating-point parsing use syscall and pure-Brief backends; `std.Sys.LibC`, `std.Sys.Errno`, and `std.Process` are unavailable. Keep `@stack` allocations outside any loop that passes stack pointers to syscalls (for example an `EINTR` retry loop), so stack reclamation cannot invalidate a buffer between iterations. When linking external C `.o` files with `--no-libc`, compile them with `-fno-stack-protector` to avoid unresolved stack-protector runtime symbols.

LLVM IR emission marks safe non-exported functions with `memory(none)` or `memory(read)`, attaches cold `!prof` branch weights to trap blocks, and lowers matching `memcpy`/`memmove`/`memset` calls to LLVM intrinsics.

`-g` emits DWARF line tables (Dwarf version 4) and attaches source locations to emitted instructions, including trap diagnostics in the form `<path>:<line>:<column>: trap`. In optimized modes it keeps `.debug_line` by omitting `-s`. Trap diagnostics call `write(2, ...)` unless the program declares a reachable `extern fn write` with an incompatible signature, in which case traps fall back to `llvm.trap`.

Positional inputs ending in `.o` or `.a` are passed to Clang as object files or archives in command-line order before `-L` and `-l` flags; at least one `.brf` source input is still required, and object inputs conflict with `--emit-llvm` and `-c`.

`--static` passes `-static` for a statically linked executable. `--target <triple>` and `--cpu <name>` pass the Clang target triple and `-march`/`-mcpu` selection; without `--target`, `--cpu` uses the host architecture. Repeatable `-l <lib>`/`-l<lib>` and `-L <dir>`/`-L<dir>` options pass through to the C linker. `--emit-llvm` conflicts with linker, object, and `--cpu` options; combining it with `--target` selects the matching `@syscall` ABI (`svc #0` for AArch64, `syscall` for x86_64).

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

### Module constants

Declare a compile-time constant with `[pub] const NAME: Type = <expr>` at the
top level or inside a module. Constants may be scalars, `[]`, `std.Str`, or
records (including nested and zero-sized records), and their initializers are
evaluated at compile time with cycle detection. Supported operations include
literals, arithmetic, bitwise and comparison operators, short-circuit `&&`/`||`,
`if`, record construction and field access, `@size`, `@align`, `@min`, `@max`,
`@convert`, and `@hash`; other constants may be referenced before their
declaration. All branches of `if`, `&&`, and `||` in a constant initializer
must be valid constant expressions, even if untaken. Constants are read-only:
assigning to one, taking `.adr` or a reference, or modifying one of its fields
is rejected. Scalar constants fold into immediates, while record and `std.Str`
constants are emitted as private read-only globals in `.rodata` and unused
constants are omitted.

```text
mod Box(T: Any) {
    pub const SIZE: ulng = @size(T)
}

const POINT_SIZE: ulng = Box(int).SIZE
```

### Const fields

`type Header [const version: int]` lets construction initialize `version` but
does not allow replacing it or taking a mutable reference to it. Const applies
to the field's storage, not to data reached through references it contains.
For example, you can read the length of a const `std.Vec(int)` field and update
its elements, but you cannot resize or free it through that field.

### Visibility

Inside a module, items are private by default. The declaring module
and its descendants can access them, and all instantiations of a parameterized
module share that access. Write `pub` before `mod`, `type`, `fn`, `extern fn`, or `const`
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

Brief supports `~`, `&`, `^`, `|`, `<<`, `>>`, and their binary
compound assignments. They follow C precedence, but do not promote narrow
integers. `&`, `^`, and `|` require matching integer types. A shift accepts any
integer count and keeps the left operand's type. Left shifts discard high bits;
right shifts sign-extend signed integers and zero-fill unsigned integers.
Negative counts and counts at least the left operand's bit width trap.

`&` also joins contract bounds in declarations such as `@Eq & @Hash`.
[`examples/bitwise.brf`](examples/bitwise.brf) exits with status `42`.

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

`std` modules are loaded from disk automatically when referenced (`--no-std` disables auto-loading):

- `std.Str` — borrowed UTF-8 string view
- `std.Arr(T)` / `std.Vec(T)` — fixed-length views and heap-allocated growable arrays
- `std.Map(K, V)` / `std.Set(T)` — hash map and hash set for keys satisfying `@Hash`. Traverse with `Map.key_at(i)` and `Map.values().(i)`, or `Set.value_at(i)`.
- `std.Arena` — bump allocator over chained chunks: `alloc`/`alloc_zeroed` (size + power-of-two alignment), `create(T)` for a single value, `alloc_array(T)` returning an `Arr(T)`, `reset` (keeps the newest chunk), and `free`. Allocation failures and invalid alignments trap.
- `std.Scratch` — fixed-buffer bump allocator over an `Arr(byt)` or `(base, capacity)`: `from`, `from_raw`, `alloc(size, align)`, `alloc_zeroed`, `create(T)`, `alloc_array(T)`, `mark`, `rewind`, `reset`, `used`, and `remaining`. Allocation returns `null` on zero, OOM, or overflow; alignment is computed from the actual address.
- `std.Pool(T)` — typed slab allocator backed by `std.Sys.Linux` pages with an intrusive free list and slab bump pointer: `new`, `with_slab_capacity`, `alloc`, `alloc_zeroed`, `release`, `reset` (keeps the newest slab), and `free`. Zero-sized element types are rejected like other std collections.
- `std.Heap` — general-purpose allocator over `std.Sys.Linux` pages with O(1) small size-class slabs (16 to 1024 bytes) and large aligned mappings: `new`, `alloc`, `alloc_zeroed`, `alloc_aligned`, `realloc`, `free`, `free_all`, and `usable_size`.
- `std.Sys.Linux` — zero-libc Linux syscall bindings: architecture-specific `SYS_*` numbers for x86_64 or aarch64, `PROT_*`/`MAP_*`/`O_*`/`AT_FDCWD`/`PAGE_SIZE` flags, wrappers (`read`, `write`, `openat`, `close`, `unlinkat`, `mmap`, `munmap`, `madvise`, `getpid`, `exit_group`), `is_err`, `errno_of`, and page helpers `alloc_pages`/`free_pages`.
- `std.IO` — `print`, `println`, `eprint`, `eprintln`, and `flush`
- `std.File` — file I/O (`open`, `read`, `write`, `write_str`, `read_all`, `has_error`, `flush`, `close`)
- `std.Process` — subprocess execution (`run`); unavailable under `--no-libc`
- `std.Byt` / `std.Sht` / `std.Usht` / `std.Int` / `std.Uint` / `std.Lng` / `std.Ulng` / `std.Flt` / `std.Dbl` — numeric `parse` and `to_str`. Floating-point `parse` accepts finite numbers only and uses a pure-Brief decimal parser under `--no-libc`. Release strings from `to_str` with `std.memory.free(s.data)` when done.
- `std.memory` — `alloc`, `alloc_zeroed`, `alloc_array`, `alloc_aligned`, `realloc`, `realloc_array`, `free`, `copy`, `move`, `set`, `compare`, and `layout`; under `--no-libc` it delegates to `std.Heap` in a static heap slot
- `std.Sys.LibC` / `std.Sys.Errno` — libc bindings and errno; unavailable under `--no-libc`

## Bootstrap

`make seed` compiles [the compressed LLVM IR seed](bootstrap/brief.ll.gz)
into `build/brief-seed`. `make` uses it to compile the [Brief sources](compiler/)
into `build/brief` (stage 1). `make stage2` rebuilds the compiler using stage 1
and checks that both stages emit byte-identical LLVM IR for the compiler.
`make update-seed` runs that check before regenerating the seed with `gzip -n -9`.

Stage 1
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
by position with `.0`, `.1`, and so on. Field projection, including taking
`.adr` of a field, requires a valid non-null reference or object. Records
passed or assigned by value are copied; `ref` fields still refer to their
original targets. Records can nest by value and recurse through `ref` fields.
A bare `[]` is unit; `Empty[]` is the constructor for a separately declared
`type Empty []`.

Use `ref name: Type = value` to refer to an existing value, a `ref` result,
an explicit address, or `null`. Functions can take `ref` parameters and return
`ref Type`. Reading or assigning through a reference accesses its pointee.
Use `.adr` to get an address or rebind a reference. Addresses of the same type
can be compared, and adding or subtracting an integer offset steps in units
of the pointee type. `@cast(Type, address)` changes the pointee type;
`@stack(Type, count)` allocates an uninitialized buffer in the current
function's stack frame and returns `null` for a zero count. Dereferencing a
`null` reference or a `@cast` address whose alignment is insufficient for the
pointee type is undefined behavior.

Stage 1 also supports `@min` and `@max` for numeric types, `@size` and `@align`
for scalar, record, unit, and `ref` types and unevaluated expressions, `@hash`
for integers, `bln`, and `chr`, `@syscall(number, args...)` for Linux syscalls
with 1 to 7 integer or address arguments (returning `lng`), and `@trap()` to
halt execution. `extern fn` calls a C symbol by its unmangled name; parameters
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
`../std` relative to the executable directory or the first input directory,
and finally from `std` in the working directory.

## Development

```text
compiler/
├── main.brf          CLI
├── source.brf        Input files and source offsets
├── lib.brf           compiler pipeline
├── diag.brf          source spans and diagnostics
├── syntax/           lexer, AST, and parser
├── sema/             validation and typed program
├── ir/               lowering to a backend-independent program
├── backend/llvm/     LLVM IR emission
└── sources.txt       ordered compiler source list
```

Add new compiler sources to `compiler/sources.txt`.

```sh
make test                    # build and run the Brief-native suite
make test FILTER=visibility  # substring of a fixture path or built-in test name
make stage2                  # compare stage 1 and stage 2 LLVM IR byte for byte
make check                   # stage2 and test
```

`tests/runner.brf` builds as `build/brief-test [compiler-path [filter]]`.
Run it from the repository root; the compiler defaults to `build/brief`.
For a custom compiler, place `std/` at `../std` relative to its executable
directory or set `BRIEF_STD`. The `cli/path-std` test deliberately unsets
`BRIEF_STD`, so it requires the executable-relative layout.
It tests the CLI and examples, then discovers `.brf` fixtures under
`tests/cases/{lang,std,multifile,errors}/`. A filter matching no tests fails.
The runner uses Linux process APIs, `find`, `env`, and `/bin/rm`. The trap
fixtures expect LLVM's x86-64 `SIGILL` (status 132).

Fixtures compile and run with expected exit status 0 by default. Put directives
in the initial comment block, for example:

```text
// opt-modes
// run-arg: greeting
// stdin: world
// expect-stdout: hello world
```

Each `stdin` or `expect-stdout` line includes a final newline. Repeat
`expect-stderr-contains` for runtime diagnostics or `expect-error` for required
compiler errors. Use `compile-flag: --emit-llvm` with `expect-ir-contains` or
`expect-ir-not-contains` to check IR. `extra-file` paths are relative to the
fixture; start support files with `// helper`. See [the runner](tests/runner.brf)
for the complete rules.
