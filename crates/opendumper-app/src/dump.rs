//! Dump use case contract shared by CLI and MCP.
//!
//! A dumper orchestrates an existing backend. It does not implement SCSI/MMC
//! reading itself (Reuse First). A successful backend exit is not enough: the
//! artifact must be validated and committed without overwriting existing data.

use std::path::PathBuf;
use std::time::Duration;

use opendumper_core::{OpenDumperError, QualityState};
use serde::Serialize;

use crate::api::{OutputPolicy, OutputRequest};
use crate::identify::Identification;

/// Output image format for a dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DumpFormat {
    /// cdrdao TOC plus one raw BIN.
    BinToc,
    /// cdrdao TOC plus a CUE descriptor and one raw BIN.
    BinCue,
}

/// Options for one dump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DumpOptions {
    read_subchannel: bool,
    read_speed: Option<u16>,
    timeout: Duration,
}

impl DumpOptions {
    /// Defaults: raw sectors, no subchannel, drive-chosen speed, 30 minutes.
    #[must_use]
    pub fn new() -> Self {
        Self {
            read_subchannel: false,
            read_speed: None,
            timeout: Duration::from_secs(30 * 60),
        }
    }

    /// Request R-W subchannel reading when the drive supports it.
    #[must_use]
    pub fn with_subchannel(mut self, enabled: bool) -> Self {
        self.read_subchannel = enabled;
        self
    }

    /// Request a read speed.
    #[must_use]
    pub fn with_read_speed(mut self, speed: u16) -> Self {
        self.read_speed = Some(speed);
        self
    }

    /// Set the process timeout.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Whether subchannel reading was requested.
    #[must_use]
    pub const fn read_subchannel(&self) -> bool {
        self.read_subchannel
    }

    /// Requested speed.
    #[must_use]
    pub const fn read_speed(&self) -> Option<u16> {
        self.read_speed
    }

    /// Process timeout.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }
}

impl Default for DumpOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// A request to dump one drive into an output directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DumpRequest {
    drive: PathBuf,
    output: OutputRequest,
    options: DumpOptions,
    format: DumpFormat,
}

impl DumpRequest {
    /// Create a request. The output is a directory and overwrite is forbidden.
    #[must_use]
    pub fn new(drive: impl Into<PathBuf>, output: impl Into<PathBuf>) -> Self {
        Self {
            drive: drive.into(),
            output: OutputRequest::new(output, crate::api::OutputKind::Directory),
            options: DumpOptions::new(),
            format: DumpFormat::BinToc,
        }
    }

    /// Select the output format. The default is TOC/BIN.
    #[must_use]
    pub fn with_format(mut self, format: DumpFormat) -> Self {
        self.format = format;
        self
    }

    /// Replace the dump options.
    #[must_use]
    pub fn with_options(mut self, options: DumpOptions) -> Self {
        self.options = options;
        self
    }

    /// Drive device path.
    #[must_use]
    pub fn drive(&self) -> &std::path::Path {
        &self.drive
    }

    /// Output request.
    #[must_use]
    pub fn output(&self) -> &OutputRequest {
        &self.output
    }

    /// Dump options.
    #[must_use]
    pub const fn options(&self) -> DumpOptions {
        self.options
    }

    /// Requested output format.
    #[must_use]
    pub const fn format(&self) -> DumpFormat {
        self.format
    }
}

/// Progress events. Deliberately coarse: no streaming parser is required for
/// the first usable dump.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DumpProgress {
    /// The backend process is about to start.
    Started {
        /// Backend name.
        backend: String,
        /// Drive path.
        drive: PathBuf,
    },
    /// The backend process finished (exit code alone is not success).
    BackendFinished {
        /// Whether the process reported success.
        succeeded: bool,
    },
    /// The artifact passed structural validation.
    ArtifactValidated {
        /// Tracks found in the TOC.
        track_count: usize,
        /// Bytes in the referenced data files.
        data_bytes: u64,
    },
    /// The CUE descriptor was generated and validated against the TOC.
    CueValidated {
        /// Path of the CUE descriptor.
        path: PathBuf,
    },
    /// The artifact was committed to its final location.
    Committed {
        /// Final directory.
        path: PathBuf,
    },
}

/// Result of a validated dump.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DumpResult {
    /// Backend name.
    pub backend: String,
    /// Backend version string.
    pub backend_version: String,
    /// Final TOC path for TOC output; `None` for CUE output.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toc_path: Option<PathBuf>,
    /// Final CUE path when the CUE output format was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cue_path: Option<PathBuf>,
    /// Final data file path.
    pub data_path: PathBuf,
    /// Number of tracks in the TOC.
    pub track_count: usize,
    /// Total bytes of referenced data files.
    pub data_bytes: u64,
    /// SHA-256 of the data file.
    pub data_sha256: String,
    /// Preservation quality. Never `VERIFIED` from a backend exit alone.
    pub quality: QualityState,
    /// What could not be determined.
    pub limitations: Vec<String>,
    /// Best-effort platform identification. Independent of quality.
    pub identification: Identification,
}

/// A backend that can produce a dump artifact.
pub trait DiscDumper {
    /// Run a dump, validate the artifact and commit it without overwriting.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid output, backend failure, timeout,
    /// cancellation, invalid artifact, or commit failure.
    fn dump(
        &self,
        request: &DumpRequest,
        policy: &OutputPolicy,
        progress: &mut dyn FnMut(DumpProgress),
    ) -> Result<DumpResult, OpenDumperError>;
}
