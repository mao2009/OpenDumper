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

fn dump_stub(args: &DumpArgs) -> Result<(), OpenDumperError> {
    let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
    service.not_implemented(&format!("dump --format {}", format_name(args.format)))
}

/// Run one CLI invocation.
///
/// # Errors
///
/// Returns the structured error of the failed operation.
pub fn run(cli: &Cli) -> Result<(), OpenDumperError> {
    let service = AppService::new(LinuxDriveEnumerator, env!("CARGO_PKG_VERSION"));
    match &cli.command {
        Command::Doctor => {
            let report = service.doctor();
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&report).map_err(|error| OpenDumperError::new(
                        ErrorCode::Internal,
                        error.to_string()
                    ))?
                );
            } else {
                output::doctor_human(&report);
            }
            if report
                .checks
                .iter()
                .any(|check| check.status == CheckStatus::Fail)
            {
                return Err(OpenDumperError::new(
                    ErrorCode::DeviceUnavailable,
                    "one or more environment checks failed",
                ));
            }
            Ok(())
        }
        Command::Drives => {
            let drives = service.drives()?;
            if cli.json {
                println!(
                    "{}",
                    output::success_json(&drives).map_err(|error| OpenDumperError::new(
                        ErrorCode::Internal,
                        error.to_string()
                    ))?
                );
            } else {
                output::drives_human(&drives);
            }
            Ok(())
        }
        Command::Dump(args) => dump_stub(args),
        Command::Inspect(_) => service.not_implemented("inspect"),
        Command::Identify(_) => service.not_implemented("identify"),
        Command::Plan(_) => service.not_implemented("plan"),
        Command::Status(_) => service.not_implemented("status"),
        Command::Cancel(_) => service.not_implemented("cancel"),
        Command::Resume(_) => service.not_implemented("resume"),
        Command::Verify(_) => service.not_implemented("verify"),
        Command::Compare(_) => service.not_implemented("compare"),
        Command::Convert(_) => service.not_implemented("convert"),
        Command::Report(_) => service.not_implemented("report"),
        Command::Mcp(_) => service.not_implemented("mcp serve"),
    }
}
