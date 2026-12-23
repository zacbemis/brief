use std::path::Path;

use crate::harness::{MEMORY_SOURCE, compile_source_and_run, compile_sources_and_run};

#[test]
fn generic_vec_backed_by_std_memory() {
    let source = r#"
use std.memory as mem

mod Vec(T: Any) {
    pub type Vec [
        pub ref data: T
        pub len: ulng
        pub capacity: ulng
    ]

    pub fn new(): Vec {
        Vec[null, 0, 0]
    }

    pub fn push(ref v: Vec, value: T): bln {
        if v.len == v.capacity {
            let next_cap: ulng = if v.capacity == 0 { 2 } else { v.capacity * 2 }
            ref grown: byt = mem.realloc_array(@cast(byt, v.data.adr), next_cap, @size(T))
            if grown.adr == null {
                ret false
            }
            v.data.adr = @cast(T, grown.adr)
            v.capacity = next_cap
        }
        ref slot: T = v.data.adr + v.len
        slot = value
        v.len += 1
        true
    }

    pub fn get(ref v: Vec, index: ulng): ref T {
        ref slot: T = v.data.adr + index
        slot
    }

    pub fn free(ref v: Vec) {
        if v.data.adr != null {
            mem.free(@cast(byt, v.data.adr))
            v.data.adr = null
            v.len = 0
            v.capacity = 0
        }
    }
}

mod Point {
    pub type Point [
        pub x: int
        pub y: int
    ]
}

mod IntVec = Vec(int)
use Vec(Point) as PointVec

fn main(): int {
    let iv: IntVec = Vec(int).new()
    for i: int in 1..6 {
        if !IntVec.push(iv, i * 10) {
            ret 1
        }
    }
    if iv.len != 5 || iv.capacity != 8 {
        ret 2
    }
    let sum: int = 0
    for i: ulng in 0..iv.len {
        sum += Vec(int).get(iv, i)
    }
    IntVec.free(iv)
    if sum != 150 {
        ret 3
    }

    let pv: PointVec = PointVec.new()
    if !PointVec.push(pv, Point[10, 20]) { ret 4 }
    if !PointVec.push(pv, Point[30, 40]) { ret 5 }
    if !PointVec.push(pv, Point[50, 60]) { ret 6 }
    ref mid: Point = PointVec.get(pv, 1)
    mid.x += 7
    let p_sum: int = 0
    for i: ulng in 0..pv.len {
        ref p: Point = Vec(Point).get(pv, i)
        p_sum += p.x + p.y
    }
    PointVec.free(pv)
    if p_sum != 217 {
        ret 7
    }

    let dv: Vec(dbl) = Vec(dbl).new()
    if !Vec(dbl).push(dv, 1.5) { ret 8 }
    if !Vec(dbl).push(dv, 2.5) { ret 9 }
    let d_sum: dbl = Vec(dbl).get(dv, 0) + Vec(dbl).get(dv, 1)
    Vec(dbl).free(dv)
    if d_sum != 4.0 {
        ret 10
    }

    0
}
"#;
    assert_eq!(
        compile_sources_and_run("param_mod_vec", source, &[Path::new(MEMORY_SOURCE)]),
        0
    );
}

#[test]
fn multi_param_nested_and_recursive_parameterized_modules() {
    let source = r#"
mod Pair(A: Any, B: Any) {
    pub type Pair [
        pub first: A
        pub second: B
    ]

    pub fn make(a: A, b: B): Pair {
        Pair[a, b]
    }
}

mod Outer(T: Any) {
    pub mod Inner(U: Any) {
        pub type Inner [
            pub left: T
            pub right: U
        ]

        pub fn build(a: T, b: U): Inner {
            Inner[a, b]
        }

        pub fn total_size(): ulng {
            @size(T) + @size(U)
        }
    }
}

mod Node(T: Any) {
    pub type Node [
        pub value: T
        pub ref next: Node(T)
    ]

    pub fn sum_list(ref head: Node): int {
        let acc: int = 0
        ref cur: Node = head
        for cur.adr != null {
            acc += @convert(int, cur.value)
            cur.adr = cur.next.adr
        }
        acc
    }
}

mod Convert(T: Any) {
    pub fn from_double(x: dbl): T {
        @convert(T, x)
    }
}

fn main(): int {
    let p: Pair(int, byt) = Pair(int, byt).make(100, 23)
    if p.first + @convert(int, p.second) != 123 {
        ret 1
    }

    let nested: Outer(int).Inner(lng) = Outer(int).Inner(lng).build(12, 30)
    if nested.left + @convert(int, nested.right) != 42 {
        ret 2
    }
    if Outer(int).Inner(lng).total_size() != 12 {
        ret 3
    }

    let n3: Node(sht) = Node(sht)[30, null]
    let n2: Node(sht) = Node(sht)[20, n3]
    let n1: Node(sht) = Node(sht)[10, n2]
    if Node(sht).sum_list(n1) != 60 {
        ret 4
    }

    if Convert(int).from_double(7.9) != 7 || Convert(sht).from_double(9.2) != 9 {
        ret 5
    }

    0
}
"#;
    assert_eq!(
        compile_source_and_run("param_mod_nested_recursive", source),
        0
    );
}

#[test]
fn cross_file_aliases_type_identity_and_hygiene() {
    let tmp = std::env::temp_dir().join(format!("brief_param_mod_mf_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let lib_path = tmp.join("containers.brf");
    std::fs::write(
        &lib_path,
        r#"
mod LibSecret {
    pub fn offset(): int { 5 }
}

use LibSecret as S

mod Containers {
    pub mod Box(T: Any) {
        pub type Box [
            pub value: T
        ]

        pub fn wrap(v: T): Box {
            Box[v]
        }

        pub fn unwrap_plus(b: Box): int {
            @convert(int, b.value) + S.offset()
        }
    }

    pub mod IntBox = Box(int)
}
"#,
    )
    .unwrap();

    let main_source = r#"
mod MainSecret {
    pub fn offset(): int { 999 }
}

use MainSecret as S
use Containers.IntBox
use Containers.Box(int) as SameBox
use Containers.Box as GenericBox

fn accept_int_box(b: IntBox): int {
    SameBox.unwrap_plus(b)
}

fn main(): int {
    let b1: Containers.Box(int) = GenericBox(int).wrap(37)
    let b2: IntBox = b1
    let res: int = accept_int_box(b2)
    // `S.offset()` inside `Containers.Box` must use `containers.brf`'s `Secret` (5), not 999.
    if res != 42 || S.offset() != 999 {
        ret 1
    }
    0
}
"#;

    let exit_code = compile_sources_and_run("param_mod_multifile", main_source, &[&lib_path]);
    let _ = std::fs::remove_dir_all(&tmp);
    assert_eq!(exit_code, 0);
}

#[test]
fn extern_fn_inside_parameterized_module() {
    let source = r#"
mod Heap(T: Any) {
    pub extern fn malloc(size: ulng): ref byt
    pub extern fn free(ref ptr: byt)

    pub fn alloc_one(init: T): ref T {
        ref raw: byt = malloc(@size(T))
        if raw.adr == null {
            ret null
        }
        ref slot: T = @cast(T, raw.adr)
        slot = init
        slot
    }

    pub fn release(ref slot: T) {
        free(@cast(byt, slot.adr))
    }
}

fn main(): int {
    ref a: int = Heap(int).alloc_one(40)
    ref b: lng = Heap(lng).alloc_one(2)
    if a.adr == null || b.adr == null {
        ret 1
    }
    let sum: int = a + @convert(int, b)
    Heap(int).release(a)
    Heap(lng).release(b)
    if sum != 42 {
        ret 2
    }
    0
}
"#;
    assert_eq!(compile_source_and_run("param_mod_extern", source), 0);
}
