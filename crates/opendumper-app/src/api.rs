//! Shared Application API primitives.
//!
//! These types and functions are used by every interface (CLI, MCP, future
//! GUI). They contain no OS-specific device access and no presentation logic.
//! Only the minimum needed by the initial CD targets is defined here; new
//! abstractions need a concrete use case (see `docs/architecture.md`).

use std::path::{Component, Path, PathBuf};
use std::{fs, io};

use opendumper_core::{ErrorCode, MediaKind, OpenDumperError, Toc, Track, TrackKind};
use serde::{Deserialize, Serialize};

/// Version of the Application API result contract.
pub const API_SCHEMA_VERSION: u32 = 1;

/// Lossless-as-possible summary of a table of contents.
///
/// This is derived data only. It never claims that a field the TOC does not
/// carry (pregap, index, subchannel) was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaSummary {
    /// Media classification derived from track kinds.
    pub media_kind: MediaKind,
    /// Number of tracks.
    pub track_count: usize,
    /// First track number.
    pub first_track: u8,
    /// Last track number.
    pub last_track: u8,
    /// Sectors in data tracks.
    pub data_sectors: u64,
    /// Sectors in audio tracks.
    pub audio_sectors: u64,
    /// Lead-out LBA.
    pub lead_out_lba: i64,
    /// Information that this summary cannot represent.
    pub limitations: Vec<String>,
}

impl MediaSummary {
    /// Summarize a validated TOC.
    #[must_use]
    pub fn from_toc(toc: &Toc) -> Self {
        let tracks = toc.tracks();
        let data_sectors = tracks
            .iter()
            .filter(|track| track.kind() != TrackKind::Audio)
            .map(|track| u64::from(track.length_sectors()))
            .sum();
        let audio_sectors = tracks
            .iter()
            .filter(|track| track.kind() == TrackKind::Audio)
            .map(|track| u64::from(track.length_sectors()))
            .sum();
        Self {
            media_kind: toc.media_kind(),
            track_count: tracks.len(),
            first_track: tracks.first().map_or(0, Track::number),
            last_track: tracks.last().map_or(0, Track::number),
            data_sectors,
            audio_sectors,
            lead_out_lba: toc.lead_out_lba(),
            limitations: vec![
                "TOC summary does not carry pregap, index or subchannel data".to_string(),
                "sector counts exclude inter-track gaps and lead-in/lead-out tails".to_string(),
                "Mode 2 Form 1/Form 2 (CD-ROM XA) is not classified from the TOC alone".to_string(),
            ],
        }
    }
}

/// What an output path is expected to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputKind {
    /// A single file.
    File,
    /// A directory containing an image and sidecars.
    Directory,
}

/// Whether an existing output may be replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverwritePolicy {
    /// Refuse any existing path (default).
    Forbid,
    /// Replace an existing regular file/directory of the expected kind.
    Allow,
}

/// Request to validate and describe an output location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputRequest {
    path: PathBuf,
    kind: OutputKind,
    overwrite: OverwritePolicy,
}

impl OutputRequest {
    /// Create a request that refuses to overwrite.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, kind: OutputKind) -> Self {
        Self {
            path: path.into(),
            kind,
            overwrite: OverwritePolicy::Forbid,
        }
    }

    /// Allow replacing an existing path of the expected kind.
    #[must_use]
    pub fn with_overwrite(mut self, overwrite: OverwritePolicy) -> Self {
        self.overwrite = overwrite;
        self
    }

    /// Requested path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Expected kind.
    #[must_use]
    pub const fn kind(&self) -> OutputKind {
        self.kind
    }

    /// Overwrite policy.
    #[must_use]
    pub const fn overwrite(&self) -> OverwritePolicy {
        self.overwrite
    }
}

/// Validated output location. Nothing has been created or modified.
/// Result of [`plan_output`].
///
/// Serialize-only on purpose: a plan is a validated result, not an input.
/// It is also a snapshot; a writer must re-check atomically when creating.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputPlan {
    /// Validated path.
    pub path: PathBuf,
    /// Expected kind.
    pub kind: OutputKind,
    /// Whether the path already exists (only possible with overwrite allowed).
    pub existed: bool,
}

/// Validate an output location without creating or modifying anything.
///
/// Rules:
/// - the path is not empty and contains no `..` component;
/// - a leaf symlink is always refused, even with overwrite allowed;
/// - the parent is canonicalized, so a symlinked parent is resolved instead of
///   being silently followed under the original spelling;
/// - an existing path is refused unless overwrite is allowed, and must have
///   the expected kind;
/// - the parent must already exist and be a directory.
///
/// The result is a snapshot, not a reservation: a writer must still create the
/// final path atomically (`create_new`, `O_NOFOLLOW`) to close the TOCTOU gap.
///
/// # Errors
///
/// Returns [`ErrorCode::InvalidArgument`] for an unsafe or conflicting path,
/// and an I/O error when the filesystem cannot be queried.
pub fn plan_output(request: &OutputRequest) -> Result<OutputPlan, OpenDumperError> {
    let path = request.path();
    if path.as_os_str().is_empty() {
        return Err(invalid("output path must not be empty"));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(invalid("output path must not contain '..'"));
    }

    // Resolve the parent first so a symlinked parent cannot redirect the
    // output outside the inspected location. The returned path is the
    // canonical parent plus the requested leaf.
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let Some(file_name) = path.file_name() else {
        return Err(invalid("output path must name a file or directory"));
    };
    let parent = fs::canonicalize(parent).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            invalid("output parent does not exist")
        } else {
            OpenDumperError::from(error)
        }
    })?;
    if !fs::metadata(&parent)?.is_dir() {
        return Err(invalid("output parent is not a directory"));
    }
    let resolved = parent.join(file_name);

    match fs::symlink_metadata(&resolved) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(invalid("output path must not be a symlink"));
            }
            if request.overwrite() == OverwritePolicy::Forbid {
                return Err(invalid("output path already exists"));
            }
            let kind_matches = match request.kind() {
                OutputKind::File => metadata.is_file(),
                OutputKind::Directory => metadata.is_dir(),
            };
            if !kind_matches {
                return Err(invalid("existing output has a different kind"));
            }
            Ok(OutputPlan {
                path: resolved,
                kind: request.kind(),
                existed: true,
            })
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(OutputPlan {
            path: resolved,
            kind: request.kind(),
            existed: false,
        }),
        Err(error) => Err(OpenDumperError::from(error)),
    }
}

fn invalid(message: &str) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::InvalidArgument, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendumper_core::{Track, TrackKind};

    fn scratch_dir(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("opendumper-api-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn summarizes_data_and_audio_sectors() {
        let toc = Toc::new(
            vec![
                Track::new(1, TrackKind::Mode2, 0, 100).unwrap(),
                Track::new(2, TrackKind::Audio, 100, 50).unwrap(),
            ],
            150,
        )
        .unwrap();
        let summary = MediaSummary::from_toc(&toc);
        assert_eq!(summary.media_kind, MediaKind::MixedMode);
        assert_eq!(summary.track_count, 2);
        assert_eq!(summary.data_sectors, 100);
        assert_eq!(summary.audio_sectors, 50);
        assert!(
            summary
                .limitations
                .iter()
                .any(|item| item.contains("pregap"))
        );
    }

    #[test]
    fn refuses_existing_output_by_default() {
        let dir = scratch_dir("existing");
        let request = OutputRequest::new(&dir, OutputKind::Directory);
        let error = plan_output(&request).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn allows_existing_output_with_explicit_overwrite() {
        let dir = scratch_dir("overwrite");
        let request =
            OutputRequest::new(&dir, OutputKind::Directory).with_overwrite(OverwritePolicy::Allow);
        let plan = plan_output(&request).unwrap();
        assert!(plan.existed);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn refuses_parent_traversal() {
        let request = OutputRequest::new("../escape", OutputKind::File);
        let error = plan_output(&request).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_missing_parent() {
        let request = OutputRequest::new(
            std::env::temp_dir().join("opendumper-no-such-parent/x.bin"),
            OutputKind::File,
        );
        let error = plan_output(&request).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[cfg(unix)]
    #[test]
    fn resolves_a_symlinked_parent() {
        use std::os::unix::fs::symlink;
        let dir = scratch_dir("parent-symlink");
        let real = dir.join("real");
        fs::create_dir(&real).unwrap();
        let link = dir.join("link");
        symlink(&real, &link).unwrap();
        let plan = plan_output(&OutputRequest::new(link.join("x.bin"), OutputKind::File)).unwrap();
        assert_eq!(plan.path, real.canonicalize().unwrap().join("x.bin"));
        assert!(!plan.existed);
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn refuses_symlink_even_with_overwrite() {
        use std::os::unix::fs::symlink;
        let dir = scratch_dir("symlink");
        let target = dir.join("target.bin");
        fs::write(&target, b"data").unwrap();
        let link = dir.join("link.bin");
        symlink(&target, &link).unwrap();
        let request =
            OutputRequest::new(&link, OutputKind::File).with_overwrite(OverwritePolicy::Allow);
        let error = plan_output(&request).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        fs::remove_dir_all(dir).unwrap();
    }
}
