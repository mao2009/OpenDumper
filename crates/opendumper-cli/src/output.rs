//! Output rendering for human and machine consumers.
//!
//! JSON goes to stdout; human diagnostics go to stdout as well in Phase 0.
//! Once the MCP server exists, its protocol stream will use stdout while logs
//! move to stderr (see `docs/mcp.md`).

use opendumper_app::{CheckStatus, DoctorReport, DriveInfo};
use opendumper_core::OpenDumperError;
use serde::Serialize;

const SCHEMA_VERSION: u32 = 1;

#[derive(Serialize)]
struct Success<'a, T: Serialize> {
    schema_version: u32,
    ok: bool,
    data: &'a T,
}

#[derive(Serialize)]
struct Failure<'a> {
    schema_version: u32,
    ok: bool,
    error: ErrorBody<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
    code: &'a str,
    message: &'a str,
    context: Option<&'a str>,
}

/// Render a successful result.
///
/// # Errors
///
/// Returns an error when serialization fails (it should not for these types).
pub fn success_json<T: Serialize>(data: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&Success {
        schema_version: SCHEMA_VERSION,
        ok: true,
        data,
    })
}

/// Render a structured error.
///
/// # Errors
///
/// Returns an error when serialization fails (it should not for these types).
pub fn error_json(error: &OpenDumperError) -> Result<String, serde_json::Error> {
    error_json_with_data::<()>(error, None)
}

/// Render a structured error together with the partial result that explains
/// it (for example an unhealthy doctor report) as a single JSON document.
///
/// # Errors
///
/// Returns an error when serialization fails.
pub fn error_json_with_data<T: Serialize>(
    error: &OpenDumperError,
    data: Option<&T>,
) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&Failure {
        schema_version: SCHEMA_VERSION,
        ok: false,
        error: ErrorBody {
            code: error.code().as_str(),
            message: error.message(),
            context: error.context(),
        },
        data: data.map(serde_json::to_value).transpose()?,
    })
}

/// Render a doctor report for humans.
pub fn doctor_human(report: &DoctorReport) {
    println!("OpenDumper {}", report.version);
    for check in &report.checks {
        let status = match check.status {
            CheckStatus::Pass => "PASS",
            CheckStatus::Warn => "WARN",
            CheckStatus::Fail => "FAIL",
            CheckStatus::Skipped => "SKIP",
        };
        println!("{status:4} {}: {}", check.id, check.detail);
    }
}

/// Render drives for humans.
pub fn drives_human(drives: &[DriveInfo]) {
    if drives.is_empty() {
        println!("no optical drives found");
        return;
    }
    for drive in drives {
        let vendor = drive.vendor.as_deref().unwrap_or("unknown");
        let model = drive.model.as_deref().unwrap_or("unknown");
        let firmware = drive.firmware.as_deref().unwrap_or("unknown");
        println!(
            "{}  vendor={vendor}  model={model}  firmware={firmware}",
            drive.device_path
        );
    }
}

/// Human text for an error.
pub fn error_human(error: &OpenDumperError) {
    eprintln!("{}: {}", error.code().as_str(), error.message());
}
