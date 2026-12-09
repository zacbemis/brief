use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "usage: brief <input.brf> [-o <output>] [--emit-qbe]";

enum CliAction {
    Help,
    Compile(CliOptions),
}

struct CliOptions {
    input: PathBuf,
    output: Option<PathBuf>,
    emit_qbe: bool,
}

fn main() -> ExitCode {
    let options = match parse_args(env::args().skip(1)) {
        Ok(CliAction::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Ok(CliAction::Compile(options)) => options,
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

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<CliAction, String> {
    let mut input = None;
    let mut output = None;
    let mut emit_qbe = false;
    let mut positional_only = false;

    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if !positional_only {
            match arg.as_str() {
                "--" => {
                    positional_only = true;
                    continue;
                }
                "-o" => {
                    let path = iter
                        .next()
                        .ok_or_else(|| "missing path after `-o`".to_string())?;
                    output = Some(PathBuf::from(path));
                    continue;
                }
                "--emit-qbe" => {
                    emit_qbe = true;
                    continue;
                }
                "-h" | "--help" => {
                    return Ok(CliAction::Help);
                }
                other if other.starts_with('-') => {
                    return Err(format!("unknown option `{other}`"));
                }
                _ => {}
            }
        }

        if input.is_some() {
            return Err("expected a single input file".to_string());
        }
        input = Some(PathBuf::from(arg));
    }

    let input = input.ok_or_else(|| USAGE.to_string())?;

    Ok(CliAction::Compile(CliOptions {
        input,
        output,
        emit_qbe,
    }))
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
    let candidate = input
        .file_stem()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("a.out"));
    if same_path_in_cwd(&candidate, input) {
        let mut with_ext = candidate.into_os_string();
        with_ext.push(".out");
        PathBuf::from(with_ext)
    } else {
        candidate
    }
}

fn same_path_in_cwd(candidate: &Path, input: &Path) -> bool {
    if candidate == input {
        return true;
    }
    if let Ok(stripped) = input.strip_prefix(".") {
        return candidate == stripped;
    }
    false
}
