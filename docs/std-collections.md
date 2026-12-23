# Standard Library Collection Interface Conventions

Standard library data structures (`Arr`, `Vec`, `Set`, `Map`, and later `Heap`, `Queue`) share one capability-layered naming convention, so code reads the same across containers. An operation that exists on two collections has the same name, receiver mode, and failure behavior on both.

## Capability Layers

In the signatures below, `t` is a placeholder for the collection's own name, e.g. `Arr` inside `mod Arr(T: Any)` or `Map` inside `mod Map(K: @Hash, V: Any)`. It is not a special identifier in Brief.

Query operations take the collection by value (`self: t`); operations that change its header or allocation take `ref self: t`.

### Core (all collections)
- A type with the same name as the module — transparent (`pub type Arr`, `pub type Vec`) for views/buffers, or opaque (`type Map`, `type Set`) when invariants depend on private fields
- `pub fn len(self: t): ulng` — number of stored elements
- `pub fn is_empty(self: t): bln` — `len(self) == 0`

### Lifecycle (owning heap collections: `Vec`, `Set`, `Map`)
- `pub fn new(): t` — empty collection with no allocation (`cap == 0`)
- `pub fn with_capacity(capacity: ulng): t` — empty collection that holds at least `capacity` elements without reallocating (`capacity == 0` matches `new()`)
- `pub fn cap(self: t): ulng` — number of elements storable without reallocating
- `pub fn reserve(ref self: t, additional: ulng)` — ensure room for `additional` more elements with geometric growth
- `pub fn reserve_exact(ref self: t, additional: ulng)` — ensure room for at least `additional` more elements without geometric over-allocation
- `pub fn clear(ref self: t)` — remove every element, keeping allocated storage
- `pub fn shrink_to_fit(ref self: t)` — shrink storage to fit `len(self)` (frees when empty)
- `pub fn clone(self: t): t` — copy into an independent collection (elements are copied shallowly, like assignment)
- `pub fn free(ref self: t)` — release backing memory and reset to the unallocated empty state (idempotent)

### Growable (`Vec`, `Set`; key-value variant on `Map`)
- `pub fn add(ref self: t, value: T)` — `Vec`: append; `Set`: insert unless an equal element is present
- `pub fn add(ref self: t, key: K, value: V)` — `Map`: insert, or replace the value of an existing key
- `pub fn add_all(ref dst: t, ref src: t)` — add every element of `src` to `dst` (safe when `dst` and `src` alias)

### Traversal (`Vec`, `Set`, `Map`)
- `pub fn values(self: t): Arr(T)` — `Vec` and `Map`: mutable, non-owning view of their values, valid until the next change to length or backing storage
- `pub fn key_at(self: t, index: ulng): K` — `Map`: copy of the key paired with `values().(index)` (traps when out of bounds)
- `pub fn value_at(self: t, index: ulng): T` — `Set`: copy of the element at `index` (traps when out of bounds)

Traverse by index with `for i: ulng in 0..c.len()`. `Set` and `Map` keep elements in insertion order until a removal, which moves the last element into the removed position. Key access returns a shallow copy rather than a reference into the table. Any data a key borrows (such as the bytes of a `Str`) must stay alive and unchanged while the key is stored.

### Ordered / Removable-Next (`Vec`, later `Heap`, `Queue`)
- `pub fn peek(self: t): ref T` — inspect the next element to be taken without removing it (traps when empty)
- `pub fn take(ref self: t): T` — remove and return the next element (`Vec`: back, `Heap`: top, `Queue`: front; traps when empty)

### Indexed (`Arr`, `Vec`)
- `@Index(ulng, T)` (`pub fn @index(self: t, index: ulng): ref T`) — bounds-checked element reference via `v.(i)` / `v.0` (traps when out of bounds)
- `pub fn first(self: t): ref T` — first element reference (traps when empty)
- `pub fn last(self: t): ref T` — last element reference (traps when empty)
- `pub fn swap(self: t, a: ulng, b: ulng)` — swap two elements in place (traps when out of bounds)
- `pub fn reverse(self: t)` — reverse elements in place

### Positioned Mutation (`Vec`)
- `pub fn insert(ref self: t, index: ulng, value: T)` — insert at `index`, shifting subsequent elements right (traps if `index > len`)
- `pub fn remove(ref self: t, index: ulng): T` — remove at `index`, preserving order (traps if `index >= len`)
- `pub fn swap_remove(ref self: t, index: ulng): T` — O(1) removal by swapping with the last element (traps if `index >= len`)
- `pub fn truncate(ref self: t, new_len: ulng)` — shorten to `new_len` if smaller than current length

### Keyed / Membership (`Set`, `Map`)
- `pub fn has(self: t, key: K): bln` — membership check
- `@Index(K, V)` (`pub fn @index(self: t, key: K): ref V`) — `Map` only: value reference via `m.(key)`, assignable for existing keys (traps if missing)
- `pub fn remove(ref self: t, key: K): V` — remove the entry and return its value (`Set`: the stored element); traps if missing, like `Vec.remove` out of bounds

> `get(...)` is reserved for non-trapping lookups once Brief adds sum types / error returns (`#!notFound` / `#none`). Until then, check `has` before `@index` or `remove`.

### Construction from contiguous data (`Arr`, `Vec`, `Set`)
- `pub fn from(ref data: T, length: ulng): t` — `Arr` wraps the storage; `Vec` and `Set` copy it (`length == 0` gives the empty collection; traps on `null` with `length > 0`)
- `@Sequence(T)` — list literals: `let s: Set(int) = [1, 2, 2]`

### Non-Owning Views (`Arr`)
- `pub fn empty(): t` — empty view (`t[null, 0]`)
- `pub fn slice(self: t, start: ulng, end: ulng): t` — shared sub-view over `[start, end)`
- `pub fn fill(self: t, value: T)` — assign `value` to every slot
- `pub fn copy_from(dst: t, src: t)` — overlap-safe elementwise copy between equal-length views

## Compiler Contracts

Modules opt into syntax on their same-named type with a contract list (`: @Sequence(T) & @Index(ulng, T)`)
and dedicated `@`-prefixed contract functions (`pub fn @sequence`, `pub fn @str_literal`, `pub fn @index`,
`pub fn @eq`, `pub fn @ord`, `pub fn @hash`), keeping ordinary method names separate from compiler hooks.

`Arr`, `Vec`, and `Set` implement `@Sequence(T)` for list literals (`[1, 2]` and contextual `[]`)
via `pub fn @sequence`. `Arr` and `Vec` implement `@Index(ulng, T)` and `Map` implements
`@Index(K, V)` for `value.(key)` via `pub fn @index` (numeric shorthand `value.0` first checks
positional record fields; returning `ref T` makes the index assignable).

`@Hash` (`pub fn @hash(self: t): ulng`) makes a type usable with the `@hash(value)` builtin and
requires `@Eq`: values that compare equal must hash equally. `@hash` is built in for `byt`,
`bln`, `chr`, and the integer types, and always mixes its result, so `pub fn @hash` can combine
fields with plain arithmetic (`@hash(self.x) * 31 + @hash(self.y)`). Floating-point types are not
hashable because `==` on them is not an equivalence.

Passing these collections by value copies the header, not the elements. This lets a `const`
field be queried or indexed (including element writes), while operations that change the header
or release its allocation still require a mutable `ref` to the collection.

`Str` implements `@StrLiteral` via `pub fn @str_literal`, `@Index(ulng, chr)` via `pub fn @index`
(read-only character indexing), `@Eq` via `pub fn @eq`, `@Ord` via `pub fn @ord`, and `@Hash` via
`pub fn @hash`.

## Type Parameter Bounds

A module type parameter is either `Any` or bounded by `@Eq`, `@Ord`, and/or `@Hash`
(`mod Map(K: @Hash, V: Any)`, `mod Sorted(T: @Ord & @Eq)`). Each type argument is checked
against its bounds at instantiation, so `Map(dbl, int)` reports the unsatisfied `@Hash` at the
use site instead of inside `std`. Primitives satisfy the bounds their operators support; other
types satisfy a bound when their module declares the matching contract.

## Invariants
- Bounds, empty-collection `@index`/`first`/`last`/`peek`/`take`, missing-key `@index`/`remove`, and capacity arithmetic overflows trap via `@trap()`.
- Zero-sized element types are rejected.
- `Map` and `Set` round capacity up to fit a power-of-two slot count at a maximum 75% load factor; this applies to `reserve_exact` and `shrink_to_fit` too.
- Collection modules only require operations on `T` that their bounds declare: `Arr` and `Vec` take `T: Any`; `Set` and `Map` bound their keys with `@Hash`; ordered structures such as `Heap` will use `@Ord`.
