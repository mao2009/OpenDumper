//! Environment diagnostics shared by CLI and MCP.

use opendumper_core::ErrorCode;
use serde::{Deserialize, Serialize};

/// Result of one diagnostic check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    /// The check ran and succeeded.
    Pass,
    /// The check ran and found a non-fatal limitation.
    Warn,
    /// The check failed.
    Fail,
    /// The check could not run in this build.
    Skipped,
}

/// One named diagnostic result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// Stable check identifier.
    pub id: String,
    /// Outcome.
    pub status: CheckStatus,
    /// Human-readable detail. Never contains fabricated device data.
    pub detail: String,
    /// Structured cause when the check failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<ErrorCode>,
}

impl Check {
    /// Build a check without a structured cause.
    #[must_use]
    pub fn new(id: impl Into<String>, status: CheckStatus, detail: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            status,
            detail: detail.into(),
            code: None,
        }
    }

    /// Attach the structured error code that caused a failure.
    #[must_use]
    pub fn with_code(mut self, code: ErrorCode) -> Self {
        self.code = Some(code);
        self
    }
}

/// Result of `opendumper doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoctorReport {
    /// `OpenDumper` version that produced the report.
    pub version: String,
    /// Individual checks.
    pub checks: Vec<Check>,
}

impl DoctorReport {
    /// Whether every check passed or was explicitly skipped.
    #[must_use]
    pub fn is_healthy(&self) -> bool {
        self.checks
            .iter()
            .all(|check| matches!(check.status, CheckStatus::Pass | CheckStatus::Skipped))
    }
}
