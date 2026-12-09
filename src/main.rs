use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

struct CliOptions {
    input: PathBuf,
    output: Option<PathBuf>,
    emit_qbe: bool,
}

fn main() -> ExitCode {
    let options = match parse_args(env::args().skip(1)) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(message) = run(&options) {
        eprintln!("{message}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliOptions, String> {
    let mut input = None;
    let mut output = None;
    let mut emit_qbe = false;

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-o" => {
                let path = iter
                    .next()
                    .ok_or_else(|| "missing path after `-o`".to_string())?;
                output = Some(PathBuf::from(path));
            }
            "--emit-qbe" => emit_qbe = true,
            "-h" | "--help" => {
                return Err("usage: brief <input.brf> [-o <output>] [--emit-qbe]".to_string());
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option `{other}`"));
            }
            path => {
                if input.is_some() {
                    return Err("expected a single input file".to_string());
                }
                input = Some(PathBuf::from(path));
            }
        }
    }

    let input =
        input.ok_or_else(|| "usage: brief <input.brf> [-o <output>] [--emit-qbe]".to_string())?;

    Ok(CliOptions {
        input,
        output,
        emit_qbe,
    })
}

fn run(options: &CliOptions) -> Result<(), String> {
    let source = fs::read_to_string(&options.input)
        .map_err(|err| format!("failed to read `{}`: {err}", options.input.display()))?;

    let qbe_ir = brief::compile_to_qbe(&options.input, &source)?;

    if options.emit_qbe {
        match &options.output {
            Some(path) => fs::write(path, qbe_ir)
                .map_err(|err| format!("failed to write `{}`: {err}", path.display()))?,
            None => print!("{qbe_ir}"),
        }
        return Ok(());
    }

    let output_path = options
        .output
        .clone()
        .unwrap_or_else(|| default_output_path(&options.input));

    brief::backend::qbe::compile_to_executable(&qbe_ir, &output_path)
}

fn default_output_path(input: &Path) -> PathBuf {
    input
        .file_stem()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("a.out"))
}
