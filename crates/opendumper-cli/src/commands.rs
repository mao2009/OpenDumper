//! Command dispatch and exit-code mapping.

use opendumper_app::{AppService, CheckStatus};
use opendumper_core::{ErrorCode, OpenDumperError};
use opendumper_platform_linux::LinuxDriveEnumerator;

use crate::cli::{Cli, Command, DumpArgs, ImageFormat};
use crate::output;

/// Process exit codes. These are part of the CLI contract.
pub const EXIT_INTERNAL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_UNSUPPORTED: i32 = 3;
pub const EXIT_ENVIRONMENT: i32 = 4;

/// Map a structured error to a stable exit code.
#[must_use]
pub const fn exit_code(error: &OpenDumperError) -> i32 {
    match error.code() {
        ErrorCode::InvalidArgument => EXIT_USAGE,
        ErrorCode::Unsupported | ErrorCode::NotImplemented => EXIT_UNSUPPORTED,
        ErrorCode::DeviceUnavailable | ErrorCode::PermissionDenied | ErrorCode::Io => {
            EXIT_ENVIRONMENT
        }
        ErrorCode::Internal => EXIT_INTERNAL,
    }
}

fn format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::BinCue => "bin-cue",
        ImageFormat::Chd => "chd",
    }
}

fn dump_stub(args: &DumpArgs) -> Result<i32, OpenDumperError> {
    let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
    service.not_implemented(&format!("dump --format {}", format_name(args.format)))?;
    Ok(0)
}

fn internal(error: &serde_json::Error) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::Internal, error.to_string())
}

/// Run one CLI invocation and return the process exit code.
///
/// Output is fully rendered here so that a command can report a non-zero exit
/// code with exactly one machine-readable document. Errors that were not
/// rendered are printed by `main`.
///
/// # Errors
///
/// Returns the structured error of an operation that has no rendered output.
pub fn run(cli: &Cli) -> Result<i32, OpenDumperError> {
    let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
    match &cli.command {
        Command::Doctor => {
            let report = service.doctor();
            let failure = report
                .checks
                .iter()
                .find(|check| check.status == CheckStatus::Fail);
            if cli.json {
                match failure {
                    Some(check) => {
                        let error = OpenDumperError::new(
                            check.code.unwrap_or(ErrorCode::DeviceUnavailable),
                            format!("environment check failed: {}", check.id),
                        );
                        println!(
                            "{}",
                            output::error_json_with_data(&error, Some(&report))
                                .map_err(|error| internal(&error))?
                        );
                        return Ok(exit_code(&error));
                    }
                    None => {
                        println!(
                            "{}",
                            output::success_json(&report).map_err(|error| internal(&error))?
                        );
                    }
                }
            } else {
                output::doctor_human(&report);
            }
            match failure {
                Some(check) => Ok(exit_code(&OpenDumperError::new(
                    check.code.unwrap_or(ErrorCode::DeviceUnavailable),
                    "environment check failed",
                ))),
                None => Ok(0),
            }
        }
        Command::Drives => {
            let drives = service.drives()?;
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&drives).map_err(|error| internal(&error))?
                );
            } else {
                output::drives_human(&drives);
            }
            Ok(0)
        }
        Command::Dump(args) => dump_stub(args),
        Command::Inspect(_) => service.not_implemented("inspect").map(|()| 0),
        Command::Identify(_) => service.not_implemented("identify").map(|()| 0),
        Command::Plan(_) => service.not_implemented("plan").map(|()| 0),
        Command::Status(_) => service.not_implemented("status").map(|()| 0),
        Command::Cancel(_) => service.not_implemented("cancel").map(|()| 0),
        Command::Resume(_) => service.not_implemented("resume").map(|()| 0),
        Command::Verify(_) => service.not_implemented("verify").map(|()| 0),
        Command::Compare(_) => service.not_implemented("compare").map(|()| 0),
        Command::Convert(_) => service.not_implemented("convert").map(|()| 0),
        Command::Report(_) => service.not_implemented("report").map(|()| 0),
        Command::Mcp(_) => service.not_implemented("mcp serve").map(|()| 0),
    }
}
