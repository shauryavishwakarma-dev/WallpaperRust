//! Workspace automation tasks (`cargo xtask <command>`).

use std::env;
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let task = env::args().nth(1).unwrap_or_else(|| "ci".to_string());
    let result = match task.as_str() {
        "fmt" => run_cargo(&["fmt", "--all"]),
        "fmt-check" => run_cargo(&["fmt", "--all", "--", "--check"]),
        "clippy" => run_cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ]),
        "test" => run_cargo(&["test", "--workspace"]),
        "ci" | "check" => run_ci(),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => {
            eprintln!("Unknown xtask command: {other}");
            print_help();
            Err(())
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(()) => ExitCode::FAILURE,
    }
}

fn run_ci() -> Result<(), ()> {
    run_cargo(&["fmt", "--all", "--", "--check"])?;
    run_cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ])?;
    run_cargo(&["test", "--workspace"])?;
    Ok(())
}

fn run_cargo(args: &[&str]) -> Result<(), ()> {
    let cargo = env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    eprintln!("> {cargo} {}", args.join(" "));
    let status = Command::new(cargo).args(args).status().map_err(|err| {
        eprintln!("Failed to run cargo: {err}");
    })?;
    if status.success() { Ok(()) } else { Err(()) }
}

fn print_help() {
    eprintln!(
        "Usage: cargo xtask <command>\n\n\
         Commands:\n  \
           fmt        Run `cargo fmt --all`\n  \
           fmt-check  Verify formatting without modifying files\n  \
           clippy     Run `cargo clippy --workspace --all-targets -- -D warnings`\n  \
           test       Run `cargo test --workspace`\n  \
           ci         Run fmt-check, clippy, and test (default)\n  \
           check      Alias for ci"
    );
}
