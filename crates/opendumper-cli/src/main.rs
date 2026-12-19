//! `OpenDumper` command-line entry point.

#![forbid(unsafe_code)]

mod cli;
mod commands;
mod output;

use clap::Parser;
use opendumper_core::{ErrorCode, OpenDumperError};

use crate::cli::Cli;

fn exit(code: i32) -> std::process::ExitCode {
    std::process::ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn main() -> std::process::ExitCode {
    // `--json` is detected before parsing so that clap usage errors can honour
    // the machine-readable contract too. Help/version still use clap output.
    let json_requested = std::env::args().any(|argument| argument == "--json");
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            if json_requested && error.use_stderr() {
                let error = OpenDumperError::new(ErrorCode::InvalidArgument, error.to_string());
                match output::error_json(&error) {
                    Ok(json) => println!("{json}"),
                    Err(render_error) => {
                        eprintln!("INTERNAL: could not render the error as JSON: {render_error}");
                        return exit(commands::EXIT_INTERNAL);
                    }
                }
                return exit(commands::EXIT_USAGE);
            }
            error.exit();
        }
    };
    match commands::run(&cli) {
        Ok(code) => exit(code),
        Err(error) => {
            if cli.json {
                match output::error_json(&error) {
                    Ok(json) => println!("{json}"),
                    Err(render_error) => {
                        eprintln!("INTERNAL: could not render the error as JSON: {render_error}");
                        return exit(commands::EXIT_INTERNAL);
                    }
                }
            } else {
                output::error_human(&error);
            }
            exit(commands::exit_code(&error))
        }
    }
}
