use std::{env, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let Some(executable) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("Usage: cargo run -p codex-runtime --example probe -- <absolute-codex-path> [--thread-catalog]");
        return ExitCode::FAILURE;
    };
    let result = match env::args_os().nth(2) {
        None => codex_runtime::probe(&executable),
        Some(flag) if flag == "--thread-catalog" => {
            codex_runtime::probe_thread_catalog(&executable)
        }
        Some(_) => {
            eprintln!("Unknown option. Use --thread-catalog to check the empty session catalog.");
            return ExitCode::FAILURE;
        }
    };
    match result {
        Ok(()) => {
            println!("Codex App Server compatibility check passed.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
