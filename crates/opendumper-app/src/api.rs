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
    /// Sum of the lengths of data tracks, as reported by the TOC.
    ///
    /// This is not a saved-sector or verified-sector count.
    pub data_sectors: u64,
    /// Sum of the lengths of audio tracks, as reported by the TOC.
    ///
    /// This is not a saved-sector or verified-sector count.
    pub audio_sectors: u64,
    /// Lead-out LBA.
    pub lead_out_lba: i64,
    /// Information that this summary cannot represent or determine.
    pub limitations: Vec<String>,
}

impl MediaSummary {
    /// Summarize a validated TOC.
    ///
    /// The sector counts are exactly the sums of the track lengths carried by
    /// the TOC. Whether a track length includes its pregap or `INDEX 00` is
    /// backend- and format-dependent and is not determined here.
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
                "sector counts are sums of track lengths only; they are not saved or verified sector counts".to_string(),
                "pregap/INDEX 00 inclusion in track lengths is backend- and format-dependent and is not determined here".to_string(),
                "lead-in, lead-out and inter-track gaps are not fully represented".to_string(),
                "subchannel data is not carried by the TOC summary".to_string(),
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

/// Trusted output policy supplied by the application, never by a caller path.
///
/// This is deliberately a plain value object, not a configuration framework.
/// The composition root (CLI/MCP) builds it from trusted configuration.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OutputPolicy {
    allowed_roots: Vec<PathBuf>,
}

impl OutputPolicy {
    /// Create a policy from trusted allowed roots.
    ///
    /// Roots are validated by [`plan_output`]; an empty list is valid to
    /// construct but every output is refused.
    #[must_use]
    pub fn new(allowed_roots: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            allowed_roots: allowed_roots.into_iter().collect(),
        }
    }

    /// Configured roots, for diagnostics only.
    #[must_use]
    pub fn allowed_roots(&self) -> &[PathBuf] {
        &self.allowed_roots
    }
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

/// Result of [`plan_output`].
///
/// Fields are private and there is no public constructor: only `plan_output`
/// can produce a plan, and a plan cannot be modified afterwards. It is
/// serialize-only; it is not an input type.
///
/// A plan is a pre-flight snapshot, not a guarantee of write-time safety. A
/// writer must re-validate at creation time and close the TOCTOU window
/// atomically (Issue #8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutputPlan {
    path: PathBuf,
    kind: OutputKind,
    existed: bool,
    overwrite_policy: OverwritePolicy,
}

impl OutputPlan {
    /// Canonical parent plus requested leaf. Nothing was created.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Expected kind.
    #[must_use]
    pub const fn kind(&self) -> OutputKind {
        self.kind
    }

    /// Whether the path already existed when planned.
    #[must_use]
    pub const fn existed(&self) -> bool {
        self.existed
    }

    /// Overwrite policy carried into the later write step.
    #[must_use]
    pub const fn overwrite_policy(&self) -> OverwritePolicy {
        self.overwrite_policy
    }
}

/// Validate an output location without creating or modifying anything.
///
/// Rules:
/// - the path is not empty and contains no `..` component;
/// - at least one trusted allowed root is configured;
/// - every allowed root must exist, be a directory, and canonicalize;
/// - the parent is canonicalized, so a symlinked parent is resolved rather
///   than silently followed under the original spelling;
/// - the canonical parent must be inside one of the canonical allowed roots
///   (component-wise, never a string prefix);
/// - a leaf symlink (including a dangling one) is always refused, even with
///   overwrite allowed;
/// - an existing path is refused unless overwrite is allowed, and must have
///   the expected kind.
///
/// The result is a snapshot, not a reservation: a writer must still re-check
/// and create the final path atomically (`create_new`, `O_NOFOLLOW`, verified
/// parent) to close the TOCTOU gap.
///
/// # Errors
///
/// Returns [`ErrorCode::InvalidArgument`] for an unsafe, unconfigured or
/// conflicting path, and an I/O error when the filesystem cannot be queried.
pub fn plan_output(
    request: &OutputRequest,
    policy: &OutputPolicy,
) -> Result<OutputPlan, OpenDumperError> {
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
    if policy.allowed_roots().is_empty() {
        return Err(invalid("no allowed output roots are configured"));
    }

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

    let mut inside_allowed_root = false;
    for root in policy.allowed_roots() {
        let root = fs::canonicalize(root).map_err(|error| {
            if error.kind() == io::ErrorKind::NotFound {
                invalid("allowed output root does not exist")
            } else {
                OpenDumperError::from(error)
            }
        })?;
        if !fs::metadata(&root)?.is_dir() {
            return Err(invalid("allowed output root is not a directory"));
        }
        // Path::starts_with compares components, so /data/dumps never matches
        // /data/dumps-other.
        if parent.starts_with(&root) {
            inside_allowed_root = true;
            break;
        }
    }
    if !inside_allowed_root {
        return Err(invalid("output path is outside the allowed roots"));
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
                overwrite_policy: request.overwrite(),
            })
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(OutputPlan {
            path: resolved,
            kind: request.kind(),
            existed: false,
            overwrite_policy: request.overwrite(),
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
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Exclusive temporary directory removed on drop, including after a
    /// failing assertion.
    struct ScratchDir(PathBuf);

    impl ScratchDir {
        fn new(name: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "opendumper-api-test-{}-{name}-{unique}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn policy(roots: &[&Path]) -> OutputPolicy {
        OutputPolicy::new(roots.iter().map(|root| root.to_path_buf()))
    }

    #[test]
    fn summarizes_track_lengths_with_uncertainty() {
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
        assert_eq!(summary.lead_out_lba, 150);
        assert!(
            summary
                .limitations
                .iter()
                .any(|item| item.contains("not saved or verified"))
        );
        assert!(
            summary
                .limitations
                .iter()
                .any(|item| item.contains("pregap"))
        );
        assert!(
            summary
                .limitations
                .iter()
                .any(|item| item.contains("lead-in"))
        );
    }

    #[test]
    fn allows_output_under_allowed_root() {
        let scratch = ScratchDir::new("allowed");
        let root = scratch.path().join("root");
        let sub = root.join("sub");
        fs::create_dir_all(&sub).unwrap();
        let request = OutputRequest::new(sub.join("out.bin"), OutputKind::File);
        let plan = plan_output(&request, &policy(&[&root])).unwrap();
        assert_eq!(plan.kind(), OutputKind::File);
        assert!(!plan.existed());
        assert!(plan.path().starts_with(root.canonicalize().unwrap()));
    }

    #[test]
    fn refuses_output_outside_allowed_root() {
        let scratch = ScratchDir::new("outside");
        let root = scratch.path().join("root");
        let outside = scratch.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let request = OutputRequest::new(outside.join("out.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_prefix_sibling_root() {
        let scratch = ScratchDir::new("prefix");
        let root = scratch.path().join("dumps");
        let sibling = scratch.path().join("dumps-other");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&sibling).unwrap();
        let request = OutputRequest::new(sibling.join("out.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_parent_traversal() {
        let scratch = ScratchDir::new("traversal");
        let root = scratch.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let request = OutputRequest::new(root.join("..").join("escape.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_parent_symlink_escape() {
        use std::os::unix::fs::symlink;
        let scratch = ScratchDir::new("escape-link");
        let root = scratch.path().join("root");
        let outside = scratch.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        symlink(&outside, root.join("link")).unwrap();
        let request = OutputRequest::new(root.join("link").join("out.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[cfg(unix)]
    #[test]
    fn resolves_parent_symlink_inside_root() {
        use std::os::unix::fs::symlink;
        let scratch = ScratchDir::new("inside-link");
        let root = scratch.path().join("root");
        let real = root.join("real");
        fs::create_dir_all(&real).unwrap();
        symlink(&real, root.join("link")).unwrap();
        let request = OutputRequest::new(root.join("link").join("out.bin"), OutputKind::File);
        let plan = plan_output(&request, &policy(&[&root])).unwrap();
        assert_eq!(plan.path(), real.canonicalize().unwrap().join("out.bin"));
    }

    #[cfg(unix)]
    #[test]
    fn refuses_leaf_symlink_even_with_overwrite() {
        use std::os::unix::fs::symlink;
        let scratch = ScratchDir::new("leaf-link");
        let root = scratch.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let target = root.join("target.bin");
        fs::write(&target, b"data").unwrap();
        let link = root.join("link.bin");
        symlink(&target, &link).unwrap();
        let request =
            OutputRequest::new(&link, OutputKind::File).with_overwrite(OverwritePolicy::Allow);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_dangling_symlink() {
        use std::os::unix::fs::symlink;
        let scratch = ScratchDir::new("dangling");
        let root = scratch.path().join("root");
        fs::create_dir_all(&root).unwrap();
        symlink(root.join("missing.bin"), root.join("link.bin")).unwrap();
        let request = OutputRequest::new(root.join("link.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_unconfigured_policy() {
        let scratch = ScratchDir::new("unconfigured");
        let request = OutputRequest::new(scratch.path().join("out.bin"), OutputKind::File);
        let error = plan_output(&request, &OutputPolicy::default()).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_missing_allowed_root() {
        let scratch = ScratchDir::new("missing-root");
        let root = scratch.path().join("missing");
        let request = OutputRequest::new(scratch.path().join("out.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_file_as_allowed_root() {
        let scratch = ScratchDir::new("file-root");
        let root = scratch.path().join("root.bin");
        fs::write(&root, b"data").unwrap();
        let request = OutputRequest::new(scratch.path().join("out.bin"), OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_existing_output_without_overwrite() {
        let scratch = ScratchDir::new("existing");
        let root = scratch.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let existing = root.join("out.bin");
        fs::write(&existing, b"keep").unwrap();
        let request = OutputRequest::new(&existing, OutputKind::File);
        let error = plan_output(&request, &policy(&[&root])).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        assert_eq!(fs::read(&existing).unwrap(), b"keep");
    }

    #[test]
    fn allows_existing_output_with_explicit_overwrite() {
        let scratch = ScratchDir::new("overwrite");
        let root = scratch.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let existing = root.join("out.bin");
        fs::write(&existing, b"old").unwrap();
        let request =
            OutputRequest::new(&existing, OutputKind::File).with_overwrite(OverwritePolicy::Allow);
        let plan = plan_output(&request, &policy(&[&root])).unwrap();
        assert!(plan.existed());
        assert_eq!(plan.overwrite_policy(), OverwritePolicy::Allow);
        assert_eq!(fs::read(&existing).unwrap(), b"old");
    }

    #[test]
    fn planning_has_no_filesystem_side_effects() {
        let scratch = ScratchDir::new("side-effects");
        let root = scratch.path().join("root");
        fs::create_dir_all(&root).unwrap();
        let before: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        let request = OutputRequest::new(root.join("new.bin"), OutputKind::File);
        let plan = plan_output(&request, &policy(&[&root])).unwrap();
        assert!(!plan.path().exists());
        let after: Vec<_> = fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(before, after);
    }
}
