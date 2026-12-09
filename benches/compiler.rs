use std::env;
use std::hint::black_box;
use std::path::Path;
use std::time::Instant;

const BASE_SOURCE: &str = include_str!("../docs/examples/base.brf");
const WARMUP_ITERS: u32 = 1_000;
const BENCH_ITERS: u32 = 50_000;

fn main() {
    let filter = env::args().skip(1).find(|arg| !arg.starts_with('-'));
    let path = Path::new("docs/examples/base.brf");

    run_bench("lex_base", filter.as_deref(), || {
        let tokens = brief::frontend::lexer::lex(black_box(BASE_SOURCE)).unwrap();
        black_box(tokens);
    });

    run_bench("frontend_base", filter.as_deref(), || {
        let typed = brief::frontend::compile(black_box(BASE_SOURCE)).unwrap();
        black_box(typed);
    });

    run_bench("compile_to_qbe_base", filter.as_deref(), || {
        let qbe = brief::compile_to_qbe(black_box(path), black_box(BASE_SOURCE)).unwrap();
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
