use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let Some(executable) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: cargo run -p codex-runtime --example probe -- <absolute-codex-path>");
        return ExitCode::FAILURE;
    };
    match codex_runtime::probe(&executable) {
        Ok(()) => {
            println!("Codex App Server initialization verified.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
