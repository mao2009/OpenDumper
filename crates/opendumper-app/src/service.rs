//! Application services: the single entry point for every interface.

use opendumper_core::{ErrorCode, OpenDumperError};

use crate::doctor::{Check, CheckStatus, DoctorReport};
use crate::ports::{DriveEnumerator, DriveInfo};

/// Application API. Generic over ports so tests can substitute fakes.
pub struct AppService<D: DriveEnumerator> {
    drives: D,
    version: &'static str,
}

impl<D: DriveEnumerator> AppService<D> {
    /// Create the service.
    pub const fn new(drives: D, version: &'static str) -> Self {
        Self { drives, version }
    }

    /// Run environment diagnostics.
    ///
    /// Drive enumeration is recorded as a real check: a failure is reported,
    /// never swallowed.
    #[must_use]
    pub fn doctor(&self) -> DoctorReport {
        let drive_check = match self.drives.enumerate() {
            Ok(drives) => Check::new(
                "drive-enumeration",
                CheckStatus::Pass,
                format!("{} optical drive(s) visible", drives.len()),
            ),
            Err(error) => Check::new(
                "drive-enumeration",
                CheckStatus::Fail,
                format!("{}: {}", error.code().as_str(), error.message()),
            )
            .with_code(error.code()),
        };
        DoctorReport {
            version: self.version.to_string(),
            checks: vec![
                drive_check,
                Check::new(
                    "device-read",
                    CheckStatus::Skipped,
                    "raw device reading is implemented in a later phase",
                ),
                Check::new(
                    "mcp-server",
                    CheckStatus::Skipped,
                    "MCP server is implemented in a later phase",
                ),
            ],
        }
    }

    /// List optical drives.
    ///
    /// # Errors
    ///
    /// Propagates the platform adapter error unchanged.
    pub fn drives(&self) -> Result<Vec<DriveInfo>, OpenDumperError> {
        self.drives.enumerate()
    }

    /// Guard for features that are recognised but not implemented yet.
    ///
    /// # Errors
    ///
    /// Always returns [`ErrorCode::NotImplemented`] in Phase 0.
    pub fn not_implemented(&self, feature: &str) -> Result<(), OpenDumperError> {
        Err(OpenDumperError::new(
            ErrorCode::NotImplemented,
            format!("{feature} is not implemented in this build"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::DriveInfo;

    struct FakeDrives(Result<Vec<DriveInfo>, ErrorCode>);

    impl DriveEnumerator for FakeDrives {
        fn enumerate(&self) -> Result<Vec<DriveInfo>, OpenDumperError> {
            match &self.0 {
                Ok(drives) => Ok(drives.clone()),
                Err(code) => Err(OpenDumperError::new(*code, "fake failure")),
            }
        }
    }

    #[test]
    fn doctor_reports_drive_count() {
        let service = AppService::new(FakeDrives(Ok(Vec::new())), "test");
        let report = service.doctor();
        assert!(report.is_healthy());
        assert_eq!(report.checks[0].id, "drive-enumeration");
    }

    #[test]
    fn doctor_reports_enumeration_failure() {
        let service = AppService::new(FakeDrives(Err(ErrorCode::PermissionDenied)), "test");
        let report = service.doctor();
        assert!(!report.is_healthy());
        assert_eq!(report.checks[0].status, CheckStatus::Fail);
    }

    #[test]
    fn not_implemented_is_structured() {
        let service = AppService::new(FakeDrives(Ok(Vec::new())), "test");
        let error = service.not_implemented("dump").unwrap_err();
        assert_eq!(error.code(), ErrorCode::NotImplemented);
    }
}
