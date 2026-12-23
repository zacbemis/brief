# Compiler Architecture (C-Like Bootstrap Subset)

> Historical note: this describes the Rust bootstrap architecture preserved on `brief-v0.04`, not the current self-hosted LLVM compiler.

Research notes for the initial Brief compiler: a small, zero-dependency Rust frontend targeting QBE for a C-like subset, designed to grow cleanly toward the full language and eventual bootstrapping.

## High-Level Pipeline

This is the pipeline of the Rust stage-0 compiler in `bootstrap/src/`:

```text
.brf source
  │
  ▼  syntax/
  ├── lexer   → flat token stream + spans
  └── parser  → untyped AST (recursive descent + Pratt expressions)
  │
  ▼  sema/    → name resolution + type checking → Typed AST
  │
  ▼  ir/
  └── lower   → flat CFG / three-address IR (basic blocks + stack slots)
  │
  ▼  backend/
  └── qbe     → textual QBE IL → `qbe` (.s) → `cc` (native binary)
```

Prior art with this exact boundary includes QBE's tutorial `minic`, `cproc`, and `harec`. Because QBE handles SSA promotion, backend optimizations, instruction selection, ABI lowering (SysV x86-64 / ARM64 / RV64), and register allocation, the compiler itself stays small (typically a few thousand lines for a C-like subset).

## Layer Responsibilities

### 1. `types.rs` and `diag.rs` — Shared Types, Symbols, Diagnostics

- **Spans & diagnostics**: store byte offsets (`Span { start, end }`) and compute `line:col` lazily only when formatting an error.
- **Type representation**: a compact `Type` / `TypeId` table owned in one place. Starts with C-like primitives (`int`, `uint`, `lng`, `bln`, `chr`, pointers, arrays, structs) and extends cleanly later to Brief's tagged symbols/errors without touching the backend.
- **Numeric IDs over strings**: use small integer IDs (`SymbolId`, `TypeId`, `FuncId`) for resolved declarations to avoid string cloning/lookups in later passes and keep lexical shadowing simple.

### 2. `syntax/` and `sema/` — Syntax & Semantics

- **Lexer**: single-pass byte scanner producing `Vec<Token>` with spans.
- **Parser**:
  - **Recursive descent** for top-level declarations, types, statements, and blocks.
  - **Pratt parsing** (precedence climbing) for expressions—compact, table-driven, and easy to extend as operators grow (`+`, `*`, `==`, `&&`, `.`, `()`, `[]`, `?`).
  - Keep the AST **untyped and source-faithful** so syntax errors stay accurate and parsing remains decoupled from type rules.
  - Treat blocks `{ ... }` as expression-capable from the start (matching `base.brf`'s implicit tail return).
- **Semantic Analysis (`sema`)**:
  - **Two-pass top-level resolution**: Pass 1 registers all function and type signatures (enabling mutual recursion and forward calls without C-style forward declarations); Pass 2 type-checks function bodies.
  - **Lexical scope stack** for locals, parameters, and shadowing.
  - Checks types, mutability (`const` vs mutable), lvalues, return paths, and loop control flow (`break`/`continue`).
  - Produces a **Typed AST** where every name is resolved to an ID and every expression has a known type—downstream passes never re-resolve names or re-infer types.

### 3. `ir/` — Flat Three-Address CFG IR

- **Skip SSA/`phi` construction in the frontend/IR**:
  - Allocate mutable local variables in stack slots (`alloc4`/`alloc8`) in the function's entry block and access them via `load`/`store`.
  - QBE automatically promotes non-address-taken scalar stack slots into SSA registers. This avoids dominance frontiers, `phi` placement, and SSA renaming while keeping generated code fast.
- **IR structure**:
  - Module-level **data** (string literals, globals), **type layouts** (structs/aggregates), and **functions**.
  - Each function is a list of **Basic Blocks** containing linear three-address instructions (`%t1 = add %t0, 1`, `load`, `store`, `call`) ending in an explicit **Terminator** (`jmp`, `jnz`/branch, `ret`).
  - Lowering flattens nested expressions, short-circuit `&&`/`||`, `if`/`else`, and loops into basic blocks with explicit evaluation order.
- Keeping this thin IR distinct from QBE text emission makes lowering independently testable and keeps the QBE backend mechanical.

### 4. `backend/qbe/` — Thin Emitter & Driver

- Translates IR 1:1 into textual QBE IL:
  - **Scalars**: `bln`/`chr`/`sht`/`int`/`uint` operate in `w` (with sub-word `loadub`/`loadsh`/`storeb`/`storeh` in memory); `lng`/`ulng`/pointers use `l`; `flt`/`dbl` use `s`/`d`.
  - **Structs/aggregates**: QBE `type :T = { ... }` with explicit field offsets and stack/heap pointers.
  - **Strings & globals**: QBE `data $str0 = { b "...", b 0 }`.
  - **C interop**: external C functions (`printf`, `malloc`, syscalls) lower directly to QBE `call $name(...)`, giving immediate I/O and libc access for testing and bootstrapping.
- Invokes `qbe` (IL → `.s`) and the system `cc` (`.s` → executable).

## Guiding Principles for Low Code Size & Bootstrapping

1. **Zero external crates (`std` only)**: keeps builds fast and avoids Rust-ecosystem dependencies that would complicate rewriting the compiler in Brief.
2. **Simple data structures over clever Rust abstractions**: stick to plain enums, structs, `Vec`, and functions rather than query frameworks, complex lifetimes, or macro DSLs so the compiler ports cleanly 1:1 into Brief.
3. **Desugar full-language Brief features into the C-like core**: later features (`#symbol`, `#!error`, `?`, `case`, `for .. in`, `mod`) should lower in `sema` and `ir` into tagged structs, branches, and plain functions so the IR and QBE backend barely grow once the C-like core works.
4. **Build in vertical slices**: add one feature at a time end-to-end (lex → parse → sema → ir → qbe → e2e `.brf` test) so the compiler remains small, working, and verified after every change.
