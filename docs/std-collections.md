# Standard Library Collection Interface Conventions

Standard library data structures (`Arr`, `Vec`, `Set`, `Map`, `Heap`, `Queue`, etc.) follow a shared, capability-layered naming convention so code reads consistently across containers and can later be checked by module signatures.

## Capability Layers

### Core (all collections)
- `type t` — collection representation
- `fn len(self: t): ulng` — number of stored elements
- `fn is_empty(self: t): bln` — `len(self) == 0`

### Lifecycle (owning heap collections: `Vec`, `Set`, `Map`, `Heap`, `Queue`)
- `fn new(): t` — empty collection with no allocation (`capacity == 0`)
- `fn with_capacity(capacity: ulng): t` — pre-allocated empty collection (`capacity == 0` matches `new()`)
- `fn cap(self: t): ulng` — current allocated capacity
- `fn reserve(ref self: t, additional: ulng)` — ensure room for `additional` more elements with geometric growth
- `fn reserve_exact(ref self: t, additional: ulng)` — ensure room for at least `additional` more elements without over-allocating
- `fn clear(ref self: t)` — reset length to `0`, keeping allocated storage
- `fn shrink_to_fit(ref self: t)` — shrink allocation to `len(self)` (frees when empty)
- `fn clone(self: t): t` — deep-copy storage into an independent collection
- `fn free(ref self: t)` — release backing memory and reset to the unallocated empty state (idempotent)

### Growable (`Vec`, `Set`, `Heap`, `Queue`; key-value variant on `Map`)
- `fn add(ref self: t, value: T)` — insert/append an element (`add(ref self: t, key: K, value: V)` on `Map`)
- `fn add_all(ref dst: t, ref src: t)` — add all elements from `src` into `dst` (must handle `dst` and `src` aliasing safely)

### Ordered / Removable-Next (`Vec`, `Heap`, `Queue`)
- `fn peek(self: t): ref T` — inspect the next element to be taken without removing it (traps when empty)
- `fn take(ref self: t): T` — remove and return the next element (`Vec`: back, `Heap`: top, `Queue`: front; traps when empty)

### Indexed (`Arr`, `Vec`)
- `@Index(ulng, T)` (`fn @index(self: t, index: ulng): ref T`) — bounds-checked element reference via `v.(i)` / `v.0` (traps when out of bounds)
- `fn first(self: t): ref T` — first element reference (traps when empty)
- `fn last(self: t): ref T` — last element reference (traps when empty)
- `fn swap(self: t, a: ulng, b: ulng)` — swap two elements in place (traps when out of bounds)
- `fn reverse(self: t)` — reverse elements in place

### Positioned Mutation (`Vec`)
- `fn insert(ref self: t, index: ulng, value: T)` — insert at `index`, shifting subsequent elements right (traps if `index > len`)
- `fn remove(ref self: t, index: ulng): T` — remove at `index`, preserving order (traps if `index >= len`)
- `fn swap_remove(ref self: t, index: ulng): T` — O(1) removal by swapping with the last element (traps if `index >= len`)
- `fn truncate(ref self: t, new_len: ulng)` — shorten to `new_len` if smaller than current length

### Non-Owning Views (`Arr`)
- `fn empty(): t` — empty view (`t[null, 0]`)
- `fn from(ref data: T, length: ulng): t` — wrap contiguous storage (canonicalizes `length == 0` to `empty()`; traps on `null` with `length > 0`)
- `fn slice(self: t, start: ulng, end: ulng): t` — shared sub-view over `[start, end)`
- `fn fill(self: t, value: T)` — assign `value` to every slot
- `fn copy_from(dst: t, src: t)` — overlap-safe elementwise copy between equal-length views

### Keyed / Membership (`Set`, `Map`)
- `fn has(ref self: t, key: K): bln` — membership check
- `@Index(K, V)` (`fn @index(ref self: t, key: K): ref V`) — direct keyed lookup (`Map`, traps if missing)
- `fn remove(ref self: t, key: K)` — remove entry by key

> `get(...)` is reserved for non-trapping lookups once Brief adds sum types / error returns (`#!notFound` / `#none`).

## Compiler Contracts

Modules opt into syntax on their `type t` with a contract list (`: @Sequence(T) & @Index(ulng, T)`)
and dedicated `@`-prefixed contract functions (`fn @sequence`, `fn @str_literal`, `fn @index`,
`fn @eq`, `fn @ord`), keeping ordinary method names separate from compiler hooks.

`Arr` and `Vec` implement `@Sequence(T)` for list literals (`[1, 2]` and contextual `[]`) via
`fn @sequence`, and `@Index(ulng, T)` for `value.(key)` / `value.0` via `fn @index` (numeric
shorthand first checks positional record fields; returning `ref T` makes the index assignable).

Passing these collections by value copies the header, not the elements. This lets a `const`
field be queried or indexed (including element writes), while operations that change the header
or release its allocation still require a mutable `ref` to the collection.

`Str` implements `@StrLiteral` via `fn @str_literal`, `@Index(ulng, chr)` via `fn @index`
(read-only character indexing), `@Eq` via `fn @eq`, and `@Ord` via `fn @ord`.

## Invariants
- Bounds, empty-collection `@index`/`first`/`last`/`peek`/`take`/`remove`, and capacity arithmetic overflows trap via `@trap()`.
- Zero-sized element types are rejected.
- Collection modules do not require `==` or `<` on unconstrained `T: Any`; structures needing equality, ordering, or hashing (`Set`, `Map`, `Heap`) will take explicit module-signature parameters (`Eq`, `Ord`, `Hash`).
