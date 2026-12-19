//! `OpenDumper` command-line entry point.

#![forbid(unsafe_code)]

mod cli;
mod commands;
mod output;

use clap::Parser;

use crate::cli::Cli;

fn exit(code: i32) -> std::process::ExitCode {
    std::process::ExitCode::from(u8::try_from(code).unwrap_or(1))
}

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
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
