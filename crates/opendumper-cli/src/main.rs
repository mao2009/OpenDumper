//! `OpenDumper` command-line entry point.

#![forbid(unsafe_code)]

mod cli;
mod commands;
mod output;

use clap::Parser;

use crate::cli::Cli;

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match commands::run(&cli) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            if cli.json {
                match output::error_json(&error) {
                    Ok(json) => println!("{json}"),
                    Err(render_error) => {
                        eprintln!("INTERNAL: could not render the error as JSON: {render_error}");
                    }
                }
            } else {
                output::not_implemented_human(&error);
            }
            std::process::ExitCode::from(u8::try_from(commands::exit_code(&error)).unwrap_or(1))
        }
    }
}
