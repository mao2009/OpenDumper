//! Backend port and run results.
//!
//! This is the smallest contract needed by the Mock backend (Issue #7). It is
//! not a SCSI/MMC engine: backends are external tools or existing libraries.

use opendumper_core::OpenDumperError;
use serde::Serialize;

use crate::capability::{
    BackendCapabilities, EnvironmentCapabilities, MediaCharacteristics, ObservedCapability,
};

/// A request to read a sector range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ReadRequest {
    start_lba: i64,
    sectors: u32,
}

impl ReadRequest {
    /// Create a validated request.
    ///
    /// # Errors
    ///
    /// Returns [`opendumper_core::ErrorCode::InvalidArgument`] for a negative
    /// start LBA or zero sectors.
    pub fn new(start_lba: i64, sectors: u32) -> Result<Self, OpenDumperError> {
        if start_lba < 0 {
            return Err(OpenDumperError::new(
                opendumper_core::ErrorCode::InvalidArgument,
                "start LBA must not be negative",
            ));
        }
        if sectors == 0 {
            return Err(OpenDumperError::new(
                opendumper_core::ErrorCode::InvalidArgument,
                "sector count must be at least one",
            ));
        }
        start_lba.checked_add(i64::from(sectors)).ok_or_else(|| {
            OpenDumperError::new(
                opendumper_core::ErrorCode::InvalidArgument,
                "sector range overflows",
            )
        })?;
        Ok(Self { start_lba, sectors })
    }

    /// First LBA.
    #[must_use]
    pub const fn start_lba(&self) -> i64 {
        self.start_lba
    }

    /// Number of requested sectors.
    #[must_use]
    pub const fn sectors(&self) -> u32 {
        self.sectors
    }
}

/// How a backend run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunOutcome {
    /// The backend finished its work.
    Completed,
    /// The backend reported an error.
    Failed,
    /// Some data was obtained, some was not.
    Partial,
    /// A cancellation request was honoured.
    Cancelled,
    /// A deadline was reached.
    TimedOut,
}

/// State of the produced artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactState {
    /// No artifact was produced.
    None,
    /// An artifact exists but is incomplete or untrusted.
    Incomplete,
    /// The artifact is complete according to the backend.
    Complete,
}

/// Result of one backend run.
///
/// Fields are private; [`Self::succeeded`] derives success from the recorded
/// values. An incomplete artifact is never a success, even with
/// `RunOutcome::Completed`.
#[derive(Debug)]
pub struct BackendRun {
    request: ReadRequest,
    outcome: RunOutcome,
    sectors_read: u32,
    artifact: ArtifactState,
    error: Option<OpenDumperError>,
    observed: Vec<ObservedCapability>,
}

impl BackendRun {
    /// Record a run for a specific request.
    #[must_use]
    pub fn new(
        request: ReadRequest,
        outcome: RunOutcome,
        sectors_read: u32,
        artifact: ArtifactState,
        error: Option<OpenDumperError>,
    ) -> Self {
        Self {
            request,
            outcome,
            sectors_read,
            artifact,
            error,
            observed: Vec::new(),
        }
    }

    /// Attach measured capability observations.
    #[must_use]
    pub fn with_observed(mut self, observed: Vec<ObservedCapability>) -> Self {
        self.observed = observed;
        self
    }

    /// How the run ended.
    #[must_use]
    pub const fn outcome(&self) -> RunOutcome {
        self.outcome
    }

    /// The request this run answers.
    #[must_use]
    pub const fn request(&self) -> ReadRequest {
        self.request
    }

    /// First LBA of the request.
    #[must_use]
    pub const fn start_lba(&self) -> i64 {
        self.request.start_lba()
    }

    /// Requested sectors.
    #[must_use]
    pub const fn sectors_requested(&self) -> u32 {
        self.request.sectors()
    }

    /// Sectors actually obtained.
    #[must_use]
    pub const fn sectors_read(&self) -> u32 {
        self.sectors_read
    }

    /// Artifact state.
    #[must_use]
    pub const fn artifact(&self) -> ArtifactState {
        self.artifact
    }

    /// Error, if any.
    #[must_use]
    pub fn error(&self) -> Option<&OpenDumperError> {
        self.error.as_ref()
    }

    /// Measured observations.
    #[must_use]
    pub fn observed(&self) -> &[ObservedCapability] {
        &self.observed
    }

    /// True only for a non-empty request, a completed run with a complete
    /// artifact, no error, and exactly every requested sector read.
    ///
    /// Partial, over-read, zero-sector, incomplete-artifact and errored runs
    /// are never successes.
    #[must_use]
    pub fn succeeded(&self) -> bool {
        self.request.sectors() > 0
            && self.outcome == RunOutcome::Completed
            && self.artifact == ArtifactState::Complete
            && self.error.is_none()
            && self.sectors_read == self.request.sectors()
    }
}

/// Minimal backend contract used by the Mock and, later, real adapters.
pub trait Backend {
    /// Declared capabilities.
    fn capabilities(&self) -> &BackendCapabilities;

    /// Execution environment.
    fn environment(&self) -> &EnvironmentCapabilities;

    /// Media characteristics proved by the backend, or an error.
    ///
    /// # Errors
    ///
    /// Returns an error when the media cannot be probed.
    fn media(&self) -> Result<MediaCharacteristics, OpenDumperError>;

    /// Read a sector range.
    fn read(&mut self, request: &ReadRequest) -> BackendRun;
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendumper_core::ErrorCode;

    #[test]
    fn rejects_invalid_requests() {
        assert_eq!(
            ReadRequest::new(-1, 1).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        assert_eq!(
            ReadRequest::new(0, 0).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
        assert_eq!(ReadRequest::new(0, 1).unwrap().sectors(), 1);
        assert_eq!(
            ReadRequest::new(i64::MAX, 2).unwrap_err().code(),
            ErrorCode::InvalidArgument
        );
    }

    fn request(sectors: u32) -> ReadRequest {
        ReadRequest::new(0, sectors).expect("valid request")
    }

    #[test]
    fn zero_sector_run_is_never_success() {
        // Bypass ReadRequest::new on purpose: succeeded() must stay defensive
        // even if an invalid request is constructed internally.
        let invalid = ReadRequest {
            start_lba: 0,
            sectors: 0,
        };
        let run = BackendRun::new(
            invalid,
            RunOutcome::Completed,
            0,
            ArtifactState::Complete,
            None,
        );
        assert!(!run.succeeded());
    }

    #[test]
    fn completed_incomplete_artifact_is_not_success() {
        let run = BackendRun::new(
            request(100),
            RunOutcome::Completed,
            100,
            ArtifactState::Incomplete,
            None,
        );
        assert!(!run.succeeded());
    }

    #[test]
    fn completed_with_error_is_not_success() {
        let run = BackendRun::new(
            request(100),
            RunOutcome::Completed,
            100,
            ArtifactState::Complete,
            Some(OpenDumperError::new(ErrorCode::Io, "read error")),
        );
        assert!(!run.succeeded());
    }

    #[test]
    fn short_read_is_not_success() {
        let run = BackendRun::new(
            request(100),
            RunOutcome::Completed,
            99,
            ArtifactState::Complete,
            None,
        );
        assert!(!run.succeeded());
    }

    #[test]
    fn over_read_is_not_success() {
        let run = BackendRun::new(
            request(100),
            RunOutcome::Completed,
            101,
            ArtifactState::Complete,
            None,
        );
        assert!(!run.succeeded());
    }

    #[test]
    fn complete_matching_read_is_success() {
        let run = BackendRun::new(
            request(100),
            RunOutcome::Completed,
            100,
            ArtifactState::Complete,
            None,
        );
        assert!(run.succeeded());
        assert_eq!(run.start_lba(), 0);
        assert_eq!(run.sectors_requested(), 100);
    }
}
