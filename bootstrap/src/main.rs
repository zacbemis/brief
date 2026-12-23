use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str =
    "usage: brief [build] <input.brf>... [-o <output>] [--emit-qbe] [--no-std] [--release]";

enum CliAction {
    Help,
    Compile(CliOptions),
}

struct CliOptions {
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    emit_qbe: bool,
    no_std: bool,
    release: bool,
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
    let mut inputs = Vec::new();
    let mut output = None;
    let mut emit_qbe = false;
    let mut no_std = false;
    let mut release = false;
    let mut positional_only = false;

    let mut iter = args.into_iter().peekable();
    if iter.peek().is_some_and(|arg| arg == "build") {
        iter.next();
    }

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
                "--no-std" => {
                    no_std = true;
                    continue;
                }
                "--release" => {
                    release = true;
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

        inputs.push(PathBuf::from(arg));
    }

    if inputs.is_empty() {
        return Err(USAGE.to_string());
    }

    Ok(CliAction::Compile(CliOptions {
        inputs,
        output,
        emit_qbe,
        no_std,
        release,
    }))
}

fn run(options: &CliOptions) -> Result<(), String> {
    let mut sources = brief::load_sources(&options.inputs)?;
    let qbe_ir = if options.no_std {
        brief::compile_sources_to_qbe(&sources)?
    } else {
        brief::compile_sources_with_std_to_qbe(&mut sources)?
    };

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
        .unwrap_or_else(|| default_output_path(&options.inputs));

    brief::backend::qbe::compile_to_executable(&qbe_ir, &output_path, options.release)
}

fn default_output_path(inputs: &[PathBuf]) -> PathBuf {
    let candidate = inputs[0]
        .file_stem()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("a.out"));
    if inputs
        .iter()
        .any(|input| same_path_in_cwd(&candidate, input))
    {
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
    if let Ok(stripped) = input.strip_prefix(".")
        && candidate == stripped
    {
        return true;
    }
    if let (Ok(cwd), Ok(canon_input)) = (env::current_dir(), std::fs::canonicalize(input)) {
        let candidate_abs = cwd.join(candidate);
        if let Ok(canon_candidate) = std::fs::canonicalize(&candidate_abs) {
            return canon_candidate == canon_input;
        }
    }
    false
}
