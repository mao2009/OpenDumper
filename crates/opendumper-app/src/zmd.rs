//! ZMD (ZIP Multi Disc) archive integration.
//!
//! This module packages existing media files into a ZMD archive, inspects and
//! validates archives, verifies entry integrity, and extracts archives safely.
//! It is a thin, explicit wrapper over `zmd-core`: no custom ZMD fields are
//! invented, media bytes are streamed from disk, and `zmd-core` errors are
//! surfaced as structured [`OpenDumperError`] values.
//!
//! The format/spec baseline is the ZMD draft implemented by the selected
//! `zmd-core` release (`0.1.0-draft` manifest version). This module does not
//! claim conformance to a ratified ZMD 1.0.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use opendumper_core::{ErrorCode, OpenDumperError};
use serde::Serialize;
use zmd_core::extract::{ExtractOptions, extract_all};
use zmd_core::manifest::{FORMAT_MARKER, Game, Manifest, Media, SUPPORTED_SPEC_VERSION};
use zmd_core::verify::{sha256_file, verify_archive};
use zmd_core::writer::{ArchiveWriter, EntryRole, WriteOptions};
use zmd_core::{Limits, ZmdArchive, ZmdError};

use crate::process::CancelToken;

/// Progress events for ZMD packaging.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZmdProgress {
    /// Packaging is about to start.
    Started {
        /// Output archive path.
        output: PathBuf,
        /// Number of media sources.
        media_count: usize,
    },
    /// A source file is about to be added.
    AddingFile {
        /// Archive entry name.
        name: String,
        /// Source path.
        source: PathBuf,
        /// Declared source size in bytes.
        size: u64,
    },
    /// A source file was added.
    FileAdded {
        /// Archive entry name.
        name: String,
        /// Bytes streamed.
        bytes: u64,
    },
    /// The archive was written and is being validated.
    Validating {
        /// Output archive path.
        output: PathBuf,
    },
    /// The archive was validated and verified.
    Completed {
        /// Output archive path.
        output: PathBuf,
    },
}

/// One media source to package.
///
/// `primary` is the main entry (for example a `.cue`, `.toc`, `.iso`, or
/// `.chd` file). `companions` are related files that belong to the same media
/// set (for example `.bin` tracks referenced by a CUE).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZmdMediaSource {
    /// Stable media id inside the manifest.
    pub id: String,
    /// ZMD media type (for example `optical-disc`).
    pub media_type: String,
    /// ZMD media format (for example `bin-cue`, `iso`, `chd`, `bin-toc`).
    pub format: String,
    /// Primary source file.
    pub primary: PathBuf,
    /// Companion source files.
    pub companions: Vec<PathBuf>,
    /// Optional positive sequence number.
    pub sequence: Option<u32>,
    /// Optional human-readable label.
    pub label: Option<String>,
    /// Optional role.
    pub role: Option<String>,
}

impl ZmdMediaSource {
    /// Create a media source with required fields.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        media_type: impl Into<String>,
        format: impl Into<String>,
        primary: impl Into<PathBuf>,
    ) -> Self {
        Self {
            id: id.into(),
            media_type: media_type.into(),
            format: format.into(),
            primary: primary.into(),
            companions: Vec::new(),
            sequence: None,
            label: None,
            role: None,
        }
    }

    /// Add companion files.
    #[must_use]
    pub fn with_companions(mut self, companions: impl IntoIterator<Item = PathBuf>) -> Self {
        self.companions = companions.into_iter().collect();
        self
    }

    /// Set sequence.
    #[must_use]
    pub fn with_sequence(mut self, sequence: u32) -> Self {
        self.sequence = Some(sequence);
        self
    }

    /// Set label.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Set role.
    #[must_use]
    pub fn with_role(mut self, role: impl Into<String>) -> Self {
        self.role = Some(role.into());
        self
    }
}

/// Request to package existing media into a ZMD archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZmdPackageRequest {
    /// Output `.zmd` path.
    pub output: PathBuf,
    /// Game/platform identifier (for example `ps1`).
    pub platform: String,
    /// Localized titles; `en` is recommended.
    pub titles: BTreeMap<String, String>,
    /// Media sources in manifest order.
    pub media: Vec<ZmdMediaSource>,
    /// Replace an existing output file.
    pub overwrite: bool,
    /// Force ZIP64 records.
    pub force_zip64: bool,
}

impl ZmdPackageRequest {
    /// Create a request.
    #[must_use]
    pub fn new(
        output: impl Into<PathBuf>,
        platform: impl Into<String>,
        titles: BTreeMap<String, String>,
        media: Vec<ZmdMediaSource>,
    ) -> Self {
        Self {
            output: output.into(),
            platform: platform.into(),
            titles,
            media,
            overwrite: false,
            force_zip64: false,
        }
    }

    /// Allow replacing an existing output file.
    #[must_use]
    pub fn with_overwrite(mut self, overwrite: bool) -> Self {
        self.overwrite = overwrite;
        self
    }

    /// Force ZIP64 records.
    #[must_use]
    pub fn with_force_zip64(mut self, force_zip64: bool) -> Self {
        self.force_zip64 = force_zip64;
        self
    }
}

/// Digest of one packaged source file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdPackagedFile {
    /// Archive entry name.
    pub entry_name: String,
    /// Source path.
    pub source_path: PathBuf,
    /// Role in the archive.
    pub role: String,
    /// Bytes streamed.
    pub size: u64,
    /// SHA-256 of the source file bytes.
    pub sha256: String,
}

/// Result of a successful ZMD packaging operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdPackageResult {
    /// Output archive path.
    pub output: PathBuf,
    /// SHA-256 of the serialized manifest.
    pub manifest_sha256: String,
    /// Number of media objects.
    pub media_count: usize,
    /// Packaged files, excluding `manifest.json`.
    pub files: Vec<ZmdPackagedFile>,
    /// Total bytes streamed from source files.
    pub bytes_written: u64,
    /// Whether post-write validation succeeded.
    pub validated: bool,
    /// Whether post-write full verification succeeded.
    pub verified: bool,
    /// Per-entry verification digests.
    pub verification: Vec<ZmdEntryDigest>,
    /// Limitations / notes.
    pub limitations: Vec<String>,
}

/// Digest reported for one archive entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdEntryDigest {
    /// Entry name.
    pub name: String,
    /// Entry size.
    pub size: u64,
    /// CRC32 from central directory.
    pub crc32_expected: u32,
    /// CRC32 computed while reading.
    pub crc32_actual: u32,
    /// SHA-256 computed while reading.
    pub sha256: String,
    /// CRC32 match.
    pub crc_ok: bool,
}

/// Probe result for a ZMD archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdProbeResult {
    /// Input path.
    pub path: PathBuf,
    /// Format marker.
    pub format: String,
    /// Manifest spec version.
    pub spec_version: String,
    /// Platform.
    pub platform: String,
    /// Preferred title.
    pub title: String,
    /// All titles.
    pub titles: BTreeMap<String, String>,
    /// Number of media objects.
    pub media_count: usize,
    /// Media formats.
    pub media_formats: Vec<String>,
    /// Manifest entry name.
    pub manifest_entry: String,
}

/// Validation report for a ZMD archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdValidationReport {
    /// Input path.
    pub path: PathBuf,
    /// Whether validation passed.
    pub valid: bool,
    /// Number of entries in the archive (including manifest).
    pub entry_count: usize,
    /// Manifest media count.
    pub media_count: usize,
    /// Warnings / notes.
    pub notes: Vec<String>,
}

/// Verification report for a ZMD archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdVerifyReport {
    /// Input path.
    pub path: PathBuf,
    /// Whether verification passed.
    pub ok: bool,
    /// Entry digests.
    pub entries: Vec<ZmdEntryDigest>,
    /// Failures.
    pub failures: Vec<ZmdVerifyFailure>,
}

/// One verification failure.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdVerifyFailure {
    /// Entry name.
    pub name: String,
    /// Reason.
    pub reason: String,
}

/// Extract report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdExtractReport {
    /// Archive path.
    pub archive: PathBuf,
    /// Destination directory.
    pub destination: PathBuf,
    /// Extracted files.
    pub files: Vec<ZmdExtractedFile>,
    /// Total bytes written.
    pub bytes: u64,
}

/// One extracted file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ZmdExtractedFile {
    /// Entry name.
    pub name: String,
    /// Destination path.
    pub path: PathBuf,
    /// Bytes written.
    pub size: u64,
    /// SHA-256 of extracted bytes.
    pub sha256: String,
}

fn cancelled() -> OpenDumperError {
    OpenDumperError::new(ErrorCode::Unsupported, "operation cancelled")
}

fn check_cancel(cancel: &CancelToken) -> Result<(), OpenDumperError> {
    if cancel.is_cancelled() {
        return Err(cancelled());
    }
    Ok(())
}

#[allow(clippy::needless_pass_by_value)]
struct StagingDir {
    dir: PathBuf,
    archive: PathBuf,
}

impl StagingDir {
    fn reserve(parent: &Path, output_name: &str) -> Result<Self, OpenDumperError> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        Self::reserve_with(parent, output_name, std::process::id(), nanos)
    }

    fn reserve_with(
        parent: &Path,
        output_name: &str,
        pid: u32,
        nanos: u128,
    ) -> Result<Self, OpenDumperError> {
        for attempt in 0u32..128 {
            let name = format!(".{output_name}.opendumper-zmd-staging-{pid}-{nanos}-{attempt}");
            let dir = parent.join(name);
            match fs::create_dir(&dir) {
                Ok(()) => {
                    let archive = dir.join("archive.zmd");
                    return Ok(Self { dir, archive });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    return Err(OpenDumperError::new(
                        ErrorCode::Io,
                        format!("cannot create staging directory {}: {e}", dir.display()),
                    ));
                }
            }
        }
        Err(OpenDumperError::new(
            ErrorCode::Io,
            "cannot reserve a unique staging directory for ZMD packaging".to_string(),
        ))
    }

    fn archive_path(&self) -> &Path {
        &self.archive
    }

    fn cleanup(&self) {
        // Only remove contents inside the directory we atomically created.
        if self.archive.exists() {
            let _ = fs::remove_file(&self.archive);
        }
        let _ = fs::remove_dir(&self.dir);
    }
}

fn finalize_staged_archive(
    staging: &StagingDir,
    output: &Path,
    overwrite: bool,
) -> Result<(), OpenDumperError> {
    let staging_archive = staging.archive_path();
    if overwrite {
        fs::rename(staging_archive, output).map_err(|e| {
            OpenDumperError::new(
                ErrorCode::Io,
                format!(
                    "cannot finalize staged ZMD archive {} -> {}: {e}",
                    staging_archive.display(),
                    output.display()
                ),
            )
        })?;
        staging.cleanup();
        return Ok(());
    }

    // No-clobber atomic finalization: hard_link fails if target exists.
    match fs::hard_link(staging_archive, output) {
        Ok(()) => {
            // Final output is now in place. Remove only our uniquely-owned staging path.
            // Best effort: the output is already correct.
            staging.cleanup();
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("refusing to overwrite existing path: {}", output.display()),
        )),
        Err(e) => Err(OpenDumperError::new(
            ErrorCode::Io,
            format!(
                "cannot finalize staged ZMD archive {} -> {}: {e}",
                staging_archive.display(),
                output.display()
            ),
        )),
    }
}

#[allow(clippy::needless_pass_by_value)]
fn zmd_err(err: ZmdError) -> OpenDumperError {
    let msg = err.to_string();
    let code = match &err {
        ZmdError::Io(_) | ZmdError::Zip(_) | ZmdError::Integrity { .. } => ErrorCode::Io,
        ZmdError::Json(_)
        | ZmdError::DuplicateJsonKey { .. }
        | ZmdError::Manifest(_)
        | ZmdError::NotZmd(_)
        | ZmdError::UnsafePath { .. }
        | ZmdError::DuplicateEntry(_)
        | ZmdError::EntryNameCollision { .. }
        | ZmdError::LimitExceeded { .. }
        | ZmdError::EntryNotFound(_)
        | ZmdError::EntryUnusable { .. }
        | ZmdError::UnresolvedReference { .. }
        | ZmdError::WouldOverwrite(_)
        | ZmdError::UnsafeDestination { .. }
        | ZmdError::AllocationFailed { .. } => ErrorCode::InvalidArgument,
        ZmdError::UnsupportedVersion(_)
        | ZmdError::EntryNotSeekable(_)
        | ZmdError::UnsupportedCompression { .. }
        | ZmdError::Encrypted(_)
        | ZmdError::SplitArchive
        | ZmdError::Unsupported(_)
        | ZmdError::NotImplemented(_) => ErrorCode::Unsupported,
        _ => ErrorCode::Internal,
    };
    OpenDumperError::new(code, msg).with_context("zmd-core")
}

fn role_name(role: EntryRole) -> &'static str {
    match role {
        EntryRole::Media => "media",
        EntryRole::Companion => "companion",
        EntryRole::Manual => "manual",
        EntryRole::Asset => "asset",
        EntryRole::Document => "document",
        EntryRole::Other => "other",
    }
}

fn entry_digest_from_zmd(d: zmd_core::verify::EntryDigest) -> ZmdEntryDigest {
    ZmdEntryDigest {
        name: d.name,
        size: d.size,
        crc32_expected: d.crc32_expected,
        crc32_actual: d.crc32_actual,
        sha256: d.sha256,
        crc_ok: d.crc_ok,
    }
}

fn file_name_string(path: &Path) -> Result<String, OpenDumperError> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| {
        OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!(
                "source path has no valid UTF-8 file name: {}",
                path.display()
            ),
        )
    })?;
    if name.is_empty() || name == "." || name == ".." {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("source path has an invalid file name: {}", path.display()),
        ));
    }
    Ok(name.to_string())
}

fn ensure_regular_file(path: &Path) -> Result<u64, OpenDumperError> {
    let meta = fs::metadata(path).map_err(|e| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot stat source file {}: {e}", path.display()),
        )
    })?;
    if !meta.is_file() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("source is not a regular file: {}", path.display()),
        ));
    }
    Ok(meta.len())
}

/// Collect referenced file names from a CUE sheet.
///
/// Returns the raw FILE names as they appear (relative names). This is a small
/// helper for packaging existing CUE media; it does not fully parse or validate
/// the CUE semantics.
///
/// # Errors
///
/// Returns an error when the CUE cannot be read or contains no `FILE` entries.
pub fn cue_referenced_files(cue_path: &Path) -> Result<Vec<String>, OpenDumperError> {
    let text = fs::read_to_string(cue_path).map_err(|e| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read CUE {}: {e}", cue_path.display()),
        )
    })?;
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("FILE ") {
            let name = parse_cue_quoted_name(rest).ok_or_else(|| {
                OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    format!("malformed FILE line in CUE {}: {line}", cue_path.display()),
                )
            })?;
            names.push(name.to_string());
        }
    }
    if names.is_empty() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("CUE has no FILE entries: {}", cue_path.display()),
        ));
    }
    Ok(names)
}

fn parse_cue_quoted_name(rest: &str) -> Option<&str> {
    let rest = rest.trim();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        return Some(&after_quote[..end]);
    }
    // Unquoted form: FILE name BINARY
    let mut parts = rest.rsplitn(2, char::is_whitespace);
    let _kind = parts.next()?;
    let name = parts.next()?.trim();
    if name.is_empty() { None } else { Some(name) }
}

/// Collect referenced file names from a TOC file.
///
/// Looks for DATAFILE/FILE/AUDIOFILE references. This is a small helper for
/// packaging existing TOC/BIN media.
///
/// # Errors
///
/// Returns an error when the TOC cannot be read or contains no file references.
pub fn toc_referenced_files(toc_path: &Path) -> Result<Vec<String>, OpenDumperError> {
    let text = fs::read_to_string(toc_path).map_err(|e| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read TOC {}: {e}", toc_path.display()),
        )
    })?;
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        for kw in ["DATAFILE", "FILE", "AUDIOFILE"] {
            if let Some(rest) = line.strip_prefix(kw) {
                let rest = rest.trim_start();
                let name = parse_cue_quoted_name(rest).or_else(|| {
                    // TOC form: DATAFILE "name" #offset or DATAFILE "name" // comment
                    rest.strip_prefix('"').and_then(|after| {
                        let end = after.find('"')?;
                        Some(&after[..end])
                    })
                });
                if let Some(name) = name
                    && !name.is_empty()
                {
                    names.push(name.to_string());
                }
                break;
            }
        }
    }
    if names.is_empty() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("TOC has no file references: {}", toc_path.display()),
        ));
    }
    Ok(names)
}

fn resolve_safe_companion(base_dir: &Path, name: &str) -> Result<PathBuf, OpenDumperError> {
    let rel = Path::new(name);
    if rel.is_absolute() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("referenced file name is absolute: {name}"),
        ));
    }
    if rel
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("referenced file name contains '..': {name}"),
        ));
    }
    let base = fs::canonicalize(base_dir).map_err(|e| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!(
                "cannot resolve source directory {}: {e}",
                base_dir.display()
            ),
        )
    })?;
    let path = base.join(rel);
    let canonical = fs::canonicalize(&path).map_err(|e| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot resolve referenced file {}: {e}", path.display()),
        )
    })?;
    if !canonical.starts_with(&base) {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("referenced file escapes source directory: {name}"),
        ));
    }
    Ok(canonical)
}

/// Build a [`ZmdMediaSource`] from a CUE file by discovering referenced BINs.
///
/// # Errors
///
/// Returns an error when the CUE or referenced files cannot be read or resolved safely.
pub fn media_source_from_cue(
    id: impl Into<String>,
    cue_path: &Path,
    media_type: impl Into<String>,
) -> Result<ZmdMediaSource, OpenDumperError> {
    let base = cue_path.parent().unwrap_or_else(|| Path::new("."));
    let refs = cue_referenced_files(cue_path)?;
    let mut companions = Vec::new();
    for name in refs {
        // Avoid duplicating the CUE itself if it appears (unlikely).
        let resolved = resolve_safe_companion(base, &name)?;
        let cue_canon = fs::canonicalize(cue_path).map_err(OpenDumperError::from)?;
        if resolved != cue_canon {
            companions.push(resolved);
        }
    }
    // Deduplicate while preserving order.
    let mut seen = std::collections::BTreeSet::new();
    companions.retain(|p| seen.insert(p.clone()));
    Ok(
        ZmdMediaSource::new(id, media_type, "bin-cue", cue_path.to_path_buf())
            .with_companions(companions),
    )
}

/// Build a [`ZmdMediaSource`] from a TOC file by discovering referenced data files.
///
/// # Errors
///
/// Returns an error when the TOC or referenced files cannot be read or resolved safely.
pub fn media_source_from_toc(
    id: impl Into<String>,
    toc_path: &Path,
    media_type: impl Into<String>,
) -> Result<ZmdMediaSource, OpenDumperError> {
    let base = toc_path.parent().unwrap_or_else(|| Path::new("."));
    let refs = toc_referenced_files(toc_path)?;
    let mut companions = Vec::new();
    let toc_canon = fs::canonicalize(toc_path).map_err(OpenDumperError::from)?;
    for name in refs {
        let resolved = resolve_safe_companion(base, &name)?;
        if resolved != toc_canon {
            companions.push(resolved);
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    companions.retain(|p| seen.insert(p.clone()));
    Ok(
        ZmdMediaSource::new(id, media_type, "bin-toc", toc_path.to_path_buf())
            .with_companions(companions),
    )
}

/// Build a [`ZmdMediaSource`] from a single-file medium (ISO, CHD, etc.).
///
/// # Errors
///
/// Returns an error when the source path is not a readable regular file.
pub fn media_source_from_single(
    id: impl Into<String>,
    path: &Path,
    media_type: impl Into<String>,
    format: impl Into<String>,
) -> Result<ZmdMediaSource, OpenDumperError> {
    ensure_regular_file(path)?;
    Ok(ZmdMediaSource::new(
        id,
        media_type,
        format,
        path.to_path_buf(),
    ))
}

/// Package existing media files into a ZMD archive.
///
/// Media bytes are streamed from disk via [`zmd_core::writer::ArchiveWriter::add_file`].
/// The archive is only reported as successful after manifest validation and full
/// entry verification (CRC32 + SHA-256) succeed.
///
/// # Errors
///
/// Returns a structured error when inputs are invalid, the archive cannot be
/// written, validation fails, verification fails, or cancellation is requested
/// between phases/files.
#[allow(clippy::too_many_lines)]
pub fn package_media(
    request: &ZmdPackageRequest,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(ZmdProgress),
) -> Result<ZmdPackageResult, OpenDumperError> {
    check_cancel(cancel)?;
    if request.media.is_empty() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "ZMD packaging requires at least one media source",
        ));
    }
    if request.titles.is_empty() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "ZMD packaging requires at least one game title",
        ));
    }

    progress(ZmdProgress::Started {
        output: request.output.clone(),
        media_count: request.media.len(),
    });

    // Build manifest and source plan first (no output file created yet).
    let mut manifest_media = Vec::new();
    let mut planned: Vec<(String, PathBuf, EntryRole)> = Vec::new();
    let mut seen_ids = std::collections::BTreeSet::new();
    let mut seen_entries = std::collections::BTreeSet::new();

    for (index, source) in request.media.iter().enumerate() {
        if !seen_ids.insert(source.id.clone()) {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("duplicate media id {:?}", source.id),
            ));
        }
        let dir = format!("media/{}", source.id);
        let primary_name = file_name_string(&source.primary)?;
        let primary_entry = format!("{dir}/{primary_name}");
        let mut files = vec![primary_entry.clone()];

        for companion in &source.companions {
            let cname = file_name_string(companion)?;
            let centry = format!("{dir}/{cname}");
            if !seen_entries.insert(centry.clone()) {
                return Err(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    format!("duplicate archive entry name {centry:?}"),
                ));
            }
            files.push(centry.clone());
            planned.push((centry, companion.clone(), EntryRole::Companion));
        }

        // Insert primary after companions planning only for dedup check order? No.
        // We need stable order: primary then companions in archive? Either is fine;
        // manifest files must include entry. We will add primary first.
        if !seen_entries.insert(primary_entry.clone()) {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("duplicate archive entry name {primary_entry:?}"),
            ));
        }
        // Rebuild planned for this source in primary-first order.
        // Remove companions we just pushed for this source and re-push in correct order.
        let companion_count = source.companions.len();
        let drain_start = planned.len() - companion_count;
        let companion_planned: Vec<_> = planned.drain(drain_start..).collect();
        planned.push((
            primary_entry.clone(),
            source.primary.clone(),
            EntryRole::Media,
        ));
        planned.extend(companion_planned);

        // Ensure manifest files contains primary and all companions (dedup while preserving order).
        let mut manifest_files = Vec::new();
        let mut mf_seen = std::collections::BTreeSet::new();
        for f in &files {
            if mf_seen.insert(f.clone()) {
                manifest_files.push(f.clone());
            }
        }
        // Make sure primary is included (it is first).
        if !manifest_files.iter().any(|f| f == &primary_entry) {
            manifest_files.insert(0, primary_entry.clone());
        }

        let sequence = source
            .sequence
            .or_else(|| u32::try_from(index).ok().map(|n| n + 1));
        manifest_media.push(Media {
            id: source.id.clone(),
            media_type: source.media_type.clone(),
            format: source.format.clone(),
            entry: primary_entry,
            files: manifest_files,
            sequence,
            label: source.label.clone(),
            role: source.role.clone(),
            extra: serde_json::Map::new(),
        });
    }

    let manifest = Manifest {
        format: FORMAT_MARKER.to_string(),
        version: SUPPORTED_SPEC_VERSION.to_string(),
        game: Game {
            platform: request.platform.clone(),
            titles: request.titles.clone(),
            alternative_titles: serde_json::Map::new(),
            regions: Vec::new(),
            languages: Vec::new(),
            release_date: None,
            developers: Vec::new(),
            publishers: Vec::new(),
            genres: Vec::new(),
            descriptions: serde_json::Map::new(),
            product_codes: Vec::new(),
            players: None,
            ratings: Vec::new(),
            external_ids: serde_json::Map::new(),
            extra: serde_json::Map::new(),
        },
        media: manifest_media,
        manuals: Vec::new(),
        assets: Vec::new(),
        documents: Vec::new(),
        dependencies: Vec::new(),
        extensions: serde_json::Map::new(),
        extra: serde_json::Map::new(),
    };

    // Compute source SHA-256s up front? No - better stream once when adding and
    // also record source SHA-256 by reading source files. To avoid reading each
    // source twice (once for SHA, once for add_file), we compute source SHA-256
    // in a separate streaming pass only when needed for comparison. But the spec
    // asks for SHA comparisons; we can compare archive entry SHA-256 (from verify)
    // with extracted bytes? Or with source file SHA-256. Comparing to source
    // file SHA-256 is stronger. We'll compute source SHA-256 by streaming before
    // adding (one pass) and then add_file reads again (second pass). That is two
    // streaming reads per source file - bounded memory, acceptable.
    // Alternatively compute during add by wrapping reader, but ArchiveWriter::add_file
    // takes a path and does its own open. We use add_file for atomicity/size checks.
    // So: hash source first (streaming), then add_file (streaming). Two passes, no memory growth.

    let mut source_hashes: BTreeMap<String, String> = BTreeMap::new();
    for (entry_name, source_path, _) in &planned {
        check_cancel(cancel)?;
        ensure_regular_file(source_path)?;
        let hash = sha256_file(source_path).map_err(zmd_err)?;
        source_hashes.insert(entry_name.clone(), hash);
    }

    if let Some(parent) = request.output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| {
            OpenDumperError::new(
                ErrorCode::Io,
                format!("cannot create output directory {}: {e}", parent.display()),
            )
        })?;
    }
    if !request.overwrite && request.output.exists() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!(
                "refusing to overwrite existing path: {}",
                request.output.display()
            ),
        ));
    }

    let output_name = request
        .output
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("archive.zmd");
    let parent = request.output.parent().unwrap_or_else(|| Path::new("."));
    let staging = StagingDir::reserve(parent, output_name)?;
    // Safety: the staging directory was atomically created by this call and is uniquely owned.
    // We clean it up on every failure path below.
    let result = (|| {
        let options = WriteOptions {
            // The staging path is uniquely owned; never overwrite an unrelated file.
            overwrite: false,
            force_zip64: request.force_zip64,
            ..WriteOptions::default()
        };
        let mut writer =
            ArchiveWriter::create(staging.archive_path(), manifest, options).map_err(zmd_err)?;

        let mut packaged_files = Vec::new();
        let mut bytes_written = 0_u64;
        for (entry_name, source_path, role) in &planned {
            check_cancel(cancel)?;
            let size = ensure_regular_file(source_path)?;
            progress(ZmdProgress::AddingFile {
                name: entry_name.clone(),
                source: source_path.clone(),
                size,
            });
            let written = writer
                .add_file(entry_name, source_path, *role)
                .map_err(zmd_err)?;
            bytes_written += written;
            let sha256 = source_hashes.get(entry_name).cloned().unwrap_or_default();
            packaged_files.push(ZmdPackagedFile {
                entry_name: entry_name.clone(),
                source_path: source_path.clone(),
                role: role_name(*role).to_string(),
                size: written,
                sha256,
            });
            progress(ZmdProgress::FileAdded {
                name: entry_name.clone(),
                bytes: written,
            });
        }

        check_cancel(cancel)?;
        let report = writer.finish().map_err(zmd_err)?;

        progress(ZmdProgress::Validating {
            output: request.output.clone(),
        });

        // Post-write validation (manifest structure + references + STORE constraints).
        let mut archive = ZmdArchive::open(staging.archive_path()).map_err(zmd_err)?;
        archive.validate_manifest().map_err(zmd_err)?;
        let validated = true;

        // Full verification (CRC32 + SHA-256 over all entries).
        let verify = verify_archive(&mut archive).map_err(zmd_err)?;
        if !verify.is_ok() {
            let failures = verify
                .failures
                .iter()
                .map(|f| format!("{}: {}", f.name, f.reason))
                .collect::<Vec<_>>()
                .join("; ");
            return Err(OpenDumperError::new(
                ErrorCode::Io,
                format!("ZMD verification failed after packaging: {failures}"),
            ));
        }

        // Compare archived entry SHA-256s against source SHA-256s.
        for file in &packaged_files {
            let digest = verify.digest(&file.entry_name).ok_or_else(|| {
                OpenDumperError::new(
                    ErrorCode::Internal,
                    format!(
                        "packaged entry missing from verification report: {}",
                        file.entry_name
                    ),
                )
            })?;
            if digest.sha256 != file.sha256 {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    format!(
                        "SHA-256 mismatch for {}: source {} archive {}",
                        file.entry_name, file.sha256, digest.sha256
                    ),
                ));
            }
            if !digest.crc_ok {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    format!("CRC32 mismatch for {}", file.entry_name),
                ));
            }
        }

        let verification = verify
            .entries
            .iter()
            .cloned()
            .map(entry_digest_from_zmd)
            .collect::<Vec<_>>();

        finalize_staged_archive(&staging, &request.output, request.overwrite)?;

        progress(ZmdProgress::Completed {
            output: request.output.clone(),
        });

        let mut limitations = Vec::new();
        limitations.push(
            "ZMD packaging preserves file bytes as provided; it does not verify disc content, checksums against external databases, or redump status.".to_string(),
        );
        limitations.push(format!(
            "Manifest version is {SUPPORTED_SPEC_VERSION}; this is the zmd-core draft baseline, not a ratified ZMD 1.0 conformance claim."
        ));

        Ok(ZmdPackageResult {
            output: request.output.clone(),
            manifest_sha256: report.manifest_sha256,
            media_count: report.media_count,
            files: packaged_files,
            bytes_written,
            validated,
            verified: true,
            verification,
            limitations,
        })
    })();

    if result.is_err() {
        staging.cleanup();
    }
    result
}

/// Probe a ZMD archive without reading media payloads.
///
/// This uses [`ZmdArchive::probe`] and does not rely on the file extension.
///
/// # Errors
///
/// Returns an error when the file is not a valid ZMD archive or cannot be read.
pub fn probe_zmd(path: &Path) -> Result<ZmdProbeResult, OpenDumperError> {
    let archive = ZmdArchive::open(path).map_err(zmd_err)?;
    let probe = archive.probe();
    Ok(ZmdProbeResult {
        path: path.to_path_buf(),
        format: probe.format,
        spec_version: probe.spec_version,
        platform: probe.platform,
        title: probe.title,
        titles: probe.titles,
        media_count: probe.media_count,
        media_formats: probe.media_formats,
        manifest_entry: probe.manifest_entry,
    })
}

/// Validate a ZMD archive's structure, manifest and references.
///
/// # Errors
///
/// Returns an error when the archive is invalid or cannot be read.
pub fn validate_zmd(path: &Path) -> Result<ZmdValidationReport, OpenDumperError> {
    let mut archive = ZmdArchive::open(path).map_err(zmd_err)?;
    archive.validate_manifest().map_err(zmd_err)?;
    let media_count = archive.manifest().media.len();
    let entry_count = archive.entries().len();
    let notes = vec![
        "Structural validation passed (manifest, references, entry names, STORE constraints).".to_string(),
        "Validation does not compute SHA-256 digests for all media bytes; use verify for full integrity checks.".to_string(),
    ];
    Ok(ZmdValidationReport {
        path: path.to_path_buf(),
        valid: true,
        entry_count,
        media_count,
        notes,
    })
}

/// Verify a ZMD archive by reading every entry and checking CRC32/SHA-256.
///
/// # Errors
///
/// Returns an error when the archive cannot be read or the operation is cancelled.
pub fn verify_zmd(path: &Path, cancel: &CancelToken) -> Result<ZmdVerifyReport, OpenDumperError> {
    check_cancel(cancel)?;
    let mut archive = ZmdArchive::open(path).map_err(zmd_err)?;
    // validate first so manifest/reference issues are surfaced clearly.
    archive.validate_manifest().map_err(zmd_err)?;
    check_cancel(cancel)?;
    let report = verify_archive(&mut archive).map_err(zmd_err)?;
    let entries = report
        .entries
        .iter()
        .cloned()
        .map(entry_digest_from_zmd)
        .collect();
    let failures = report
        .failures
        .iter()
        .cloned()
        .map(|f| ZmdVerifyFailure {
            name: f.name,
            reason: f.reason,
        })
        .collect();
    Ok(ZmdVerifyReport {
        path: path.to_path_buf(),
        ok: report.is_ok(),
        entries,
        failures,
    })
}

/// Extract a ZMD archive safely to a destination directory.
///
/// Extraction uses `zmd-core`'s safe extractor (path traversal rejection,
/// symlink-safe destination handling, bounded decompression/size limits).
///
/// # Errors
///
/// Returns an error when extraction fails, the archive is invalid, or cancellation is requested.
pub fn extract_zmd(
    archive_path: &Path,
    dest: &Path,
    overwrite: bool,
    cancel: &CancelToken,
) -> Result<ZmdExtractReport, OpenDumperError> {
    check_cancel(cancel)?;
    let mut archive = ZmdArchive::open(archive_path).map_err(zmd_err)?;
    archive.validate_manifest().map_err(zmd_err)?;
    check_cancel(cancel)?;
    let options = ExtractOptions {
        overwrite,
        include_manifest: true,
        limits: Limits::default(),
    };
    let report = extract_all(&mut archive, dest, &options).map_err(zmd_err)?;

    // Compute SHA-256 of extracted files for evidence (streaming).
    let mut files = Vec::new();
    for file in &report.files {
        check_cancel(cancel)?;
        let sha256 = sha256_file(&file.path).map_err(zmd_err)?;
        files.push(ZmdExtractedFile {
            name: file.name.clone(),
            path: file.path.clone(),
            size: file.size,
            sha256,
        });
    }

    Ok(ZmdExtractReport {
        archive: archive_path.to_path_buf(),
        destination: dest.to_path_buf(),
        files,
        bytes: report.bytes,
    })
}

/// Discover media sources from an existing dump path.
///
/// Accepts:
/// - a directory containing `disc.cue` or `disc.toc` (`OpenDumper` dump output)
/// - a `.cue` file (companions discovered from FILE entries)
/// - a `.toc` file (companions discovered from DATAFILE/FILE entries)
/// - a `.iso` or `.chd` file (single-file media)
///
/// The `id` is used as the media id; `sequence` defaults to 1.
///
/// # Errors
///
/// Returns an error when the input path is unsupported or referenced files cannot be resolved.
pub fn discover_media_source(
    id: impl Into<String>,
    path: &Path,
    media_type: impl Into<String>,
) -> Result<ZmdMediaSource, OpenDumperError> {
    let id = id.into();
    let media_type = media_type.into();
    let path = if path.is_dir() {
        let cue = path.join("disc.cue");
        let toc = path.join("disc.toc");
        if cue.exists() {
            cue
        } else if toc.exists() {
            toc
        } else {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("directory has no disc.cue or disc.toc: {}", path.display()),
            ));
        }
    } else {
        path.to_path_buf()
    };

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let source = match ext.as_str() {
        "cue" => media_source_from_cue(&id, &path, &media_type)?,
        "toc" => media_source_from_toc(&id, &path, &media_type)?,
        "iso" => media_source_from_single(&id, &path, &media_type, "iso")?,
        "chd" => media_source_from_single(&id, &path, &media_type, "chd")?,
        "bin" => {
            // A raw BIN alone has no sidecar metadata; package as opaque media.
            media_source_from_single(&id, &path, &media_type, "bin")?
        }
        _ => {
            return Err(OpenDumperError::new(
                ErrorCode::Unsupported,
                format!(
                    "unsupported media input for ZMD packaging: {}",
                    path.display()
                ),
            ));
        }
    };
    Ok(source.with_sequence(1))
}

/// Try to probe a path as a ZMD archive.
///
/// Returns `Ok(Some(_))` when the file is a valid ZMD archive, `Ok(None)` when
/// it is not a ZMD archive (so callers may fall back to other formats), or
/// `Err(_)` when it looks like a ZMD but is invalid/unreadable.
///
/// # Errors
///
/// Returns an error when the file appears to be ZMD but is invalid or cannot be read.
pub fn try_probe_zmd(path: &Path) -> Result<Option<ZmdProbeResult>, OpenDumperError> {
    if !path.is_file() {
        return Ok(None);
    }
    match ZmdArchive::open(path) {
        Ok(archive) => {
            let probe = archive.probe();
            Ok(Some(ZmdProbeResult {
                path: path.to_path_buf(),
                format: probe.format,
                spec_version: probe.spec_version,
                platform: probe.platform,
                title: probe.title,
                titles: probe.titles,
                media_count: probe.media_count,
                media_formats: probe.media_formats,
                manifest_entry: probe.manifest_entry,
            }))
        }
        Err(ZmdError::NotZmd(_) | ZmdError::Zip(_)) => Ok(None),
        Err(e) => Err(zmd_err(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "opendumper-zmd-unit-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn staging_reserve_skips_preexisting_candidate_and_cleanup_preserves_it() {
        let dir = temp_dir("staging-collision");
        let output_name = "game.zmd";
        let pid = 12345_u32;
        let nanos = 999_u128;

        let colliding = dir.join(format!(
            ".{output_name}.opendumper-zmd-staging-{pid}-{nanos}-0"
        ));
        fs::create_dir(&colliding).unwrap();
        let sentinel = colliding.join("sentinel.txt");
        fs::write(&sentinel, b"do not delete").unwrap();

        let staging = StagingDir::reserve_with(&dir, output_name, pid, nanos).unwrap();
        assert_ne!(staging.dir, colliding);
        assert!(colliding.exists(), "pre-existing colliding dir must remain");
        assert!(
            sentinel.exists(),
            "pre-existing colliding sentinel must remain"
        );

        // Simulate failure cleanup of the owned staging dir.
        fs::write(staging.archive_path(), b"temp").unwrap();
        staging.cleanup();
        assert!(
            !staging.dir.exists(),
            "owned staging dir should be cleaned up"
        );
        assert!(
            colliding.exists(),
            "pre-existing colliding dir must still remain"
        );
        assert!(
            sentinel.exists(),
            "pre-existing colliding sentinel must still remain"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
