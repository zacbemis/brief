use std::env;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

const LITERAL_SOURCE: &str = "fn main(): int {\n    1\n}\n";
const ARITHMETIC_SOURCE: &str = "fn main(): int {\n    (10 + 2) * 3 - 4 / 2\n}\n";
const VARS_SOURCE: &str =
    "fn main(): int {\n    let x: int = 10\n    let y: int = 10\n    x + y\n}\n";
const CALLS_SOURCE: &str = "fn add(x: int, y: int): int {\n    x + y\n}\n\nfn main(): int {\n    let x: int = 10\n    let y: int = 10\n    add(x, y)\n}\n";
const BOOL_OPS_SOURCE: &str = "fn in_range(x: int, min: int, max: int): bln {\n    x >= min && x <= max\n}\n\nfn is_invalid(x: int): bln {\n    x < 0 || x > 100\n}\n\nfn invert(x: bln): bln {\n    !x\n}\n\nfn main(): int {\n    let ok: bln = in_range(50, 0, 100) && !is_invalid(50) && invert(false)\n    0\n}\n";
const IF_ELSE_SOURCE: &str = "fn fib(n: int): int {\n    if n <= 1 {\n        n\n    } else {\n        fib(n - 1) + fib(n - 2)\n    }\n}\n\nfn main(): int {\n    fib(10)\n}\n";
const LOOPS_SOURCE: &str = "fn main(): int {\n    let sum: int = 0\n    for i: int in 0..10 {\n        if i % 2 == 0 {\n            cont\n        }\n        if i == 9 {\n            break\n        }\n        sum += i\n    }\n    ret sum\n}\n";
const STRUCTS_MODS_SOURCE: &str = "\
mod geom {
    type Vec2 [ x: int, y: int ]
    type Rect [ tl: Vec2, br: Vec2, label: str ]

    fn make(x: int, y: int): Vec2 {
        Vec2[x, y]
    }

    fn shift(ref p: Vec2, dx: int, dy: int) {
        p.x += dx
        p.y += dy
    }

    fn area(r: Rect): int {
        (r.br.x - r.tl.x) * (r.br.y - r.tl.y)
    }
}

use geom as g

fn main(): int {
    let a: g.Vec2 = g.make(1, 2)
    let b: g.Vec2 = g.make(10, 20)
    g.shift(a, 2, 3)
    let r: g.Rect = g.Rect[a, b, \"box\"]
    g.area(r)
}
";
const WARMUP_ITERS: u32 = 1_000;
const BENCH_ITERS: u32 = 50_000;

fn main() {
    let filter = env::args().skip(1).find(|arg| !arg.starts_with('-'));
    let literal_path = Path::new("base.brf");
    let arith_path = Path::new("arithmetic.brf");
    let vars_path = Path::new("vars.brf");
    let calls_path = Path::new("calls.brf");
    let bool_ops_path = Path::new("bool_ops.brf");
    let if_else_path = Path::new("if_else.brf");
    let loops_path = Path::new("loops.brf");
    let structs_mods_path = Path::new("structs_mods.brf");

    run_bench("lex_literal", filter.as_deref(), || {
        let tokens = brief::syntax::lexer::lex(black_box(LITERAL_SOURCE)).unwrap();
        black_box(tokens);
    });

    run_bench("frontend_literal", filter.as_deref(), || {
        let typed = brief::check_source(black_box(LITERAL_SOURCE)).unwrap();
        black_box(typed);
    });

    run_bench("compile_to_qbe_literal", filter.as_deref(), || {
        let qbe =
            brief::compile_to_qbe(black_box(literal_path), black_box(LITERAL_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_arith", filter.as_deref(), || {
        let qbe =
            brief::compile_to_qbe(black_box(arith_path), black_box(ARITHMETIC_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_vars", filter.as_deref(), || {
        let qbe = brief::compile_to_qbe(black_box(vars_path), black_box(VARS_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_calls", filter.as_deref(), || {
        let qbe = brief::compile_to_qbe(black_box(calls_path), black_box(CALLS_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_bool_ops", filter.as_deref(), || {
        let qbe =
            brief::compile_to_qbe(black_box(bool_ops_path), black_box(BOOL_OPS_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_if_else", filter.as_deref(), || {
        let qbe =
            brief::compile_to_qbe(black_box(if_else_path), black_box(IF_ELSE_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_loops", filter.as_deref(), || {
        let qbe = brief::compile_to_qbe(black_box(loops_path), black_box(LOOPS_SOURCE)).unwrap();
        black_box(qbe);
    });

    run_bench("compile_to_qbe_structs", filter.as_deref(), || {
        let qbe =
            brief::compile_to_qbe(black_box(structs_mods_path), black_box(STRUCTS_MODS_SOURCE))
                .unwrap();
        black_box(qbe);
    });
}

fn run_bench<F: FnMut()>(name: &str, filter: Option<&str>, mut f: F) {
    if let Some(pattern) = filter
        && !name.contains(pattern)
    {
        return;
    }

    for _ in 0..WARMUP_ITERS {
        f();
    }

    let start = Instant::now();
    for _ in 0..BENCH_ITERS {
        f();
    }
    let elapsed = start.elapsed();
    let ns_per_iter = elapsed.as_secs_f64() * 1e9 / f64::from(BENCH_ITERS);
    let iters_per_sec = f64::from(BENCH_ITERS) / elapsed.as_secs_f64();

    println!("{name:<24} {ns_per_iter:>10.1} ns/iter  ({iters_per_sec:>12.0} iter/s)");
}
