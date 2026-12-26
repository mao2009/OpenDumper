//! CHD conversion and restore via `libchdman-rs` (MAME CHD core).
//!
//! This module keeps CHD format handling behind the existing backend boundary:
//! it does not implement a custom CHD format and it does not download or bundle
//! `chdman`. The authoritative writer/reader is `libchdman-rs` (vendored MAME
//! CHD source, BSD-3-Clause). Interoperability with official `chdman` is a
//! verification target, not a claim made by this module alone.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use libchdman_rs::Chd;
use libchdman_rs::cd::{self, CdCreateOptions};
use opendumper_app::{
    CancelToken, CommandSpec, ExecutablePolicy, OutputKind, OutputPolicy, OutputRequest,
    ProcessLimits, ProcessOutput, ResolvedExecutable, plan_output,
};
use opendumper_core::{ErrorCode, OpenDumperError};
use sha2::{Digest, Sha256};

use crate::artifact::WorkDirectory;
use crate::process::LinuxProcessRunner;

const TOC2CUE_OUTPUT_CAP: usize = 8 * 1024 * 1024;

/// Source image kind accepted by conversion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceImageKind {
    /// CUE sheet plus referenced BIN track files.
    Cue,
    /// cdrdao TOC plus referenced BIN data file.
    Toc,
    /// MAME CHD image.
    Chd,
}

/// Result of a CHD creation or restore operation.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChdConversionResult {
    /// Operation kind (`create` or `extract`).
    pub operation: String,
    /// Input path as provided.
    pub source: PathBuf,
    /// Final committed output path (file or directory).
    pub output: PathBuf,
    /// SHA-256 of the primary output file (CHD for create, BIN for extract).
    pub output_sha256: String,
    /// Output bytes of the primary output file.
    pub output_bytes: u64,
    /// Track count reported by CHD metadata when available.
    pub track_count: Option<u32>,
    /// CHD version when available.
    pub chd_version: Option<u32>,
    /// Information that was not preserved or not verified.
    pub limitations: Vec<String>,
}

/// Result of a CHD metadata/integrity verification.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChdVerificationResult {
    /// Input CHD path.
    pub source: PathBuf,
    /// SHA-256 of the CHD file itself.
    pub file_sha256: String,
    /// CHD file size in bytes.
    pub file_bytes: u64,
    /// CHD version.
    pub chd_version: u32,
    /// Logical bytes reported by CHD header.
    pub logical_bytes: u64,
    /// Hunk size in bytes.
    pub hunk_bytes: u32,
    /// Hunk count.
    pub hunk_count: u32,
    /// Track count reported by CHD metadata when available.
    pub track_count: Option<u32>,
    /// Whether this CHD is CD/GD-ROM shaped.
    pub is_cd: bool,
    /// Verification method actually performed.
    pub verification: String,
    /// Information that was not verified.
    pub limitations: Vec<String>,
}

/// Detect the source image kind from a path.
///
/// # Errors
///
/// Returns [`ErrorCode::InvalidArgument`] when the kind cannot be determined.
pub fn detect_source_kind(path: &Path) -> Result<SourceImageKind, OpenDumperError> {
    if path.is_dir() {
        let cue = path.join("disc.cue");
        let toc = path.join("disc.toc");
        if cue.is_file() {
            return Ok(SourceImageKind::Cue);
        }
        if toc.is_file() {
            return Ok(SourceImageKind::Toc);
        }
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "directory contains neither disc.cue nor disc.toc",
        ));
    }
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("cue") => Ok(SourceImageKind::Cue),
        Some("toc") => Ok(SourceImageKind::Toc),
        Some("chd") => Ok(SourceImageKind::Chd),
        Some("bin") => Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "BIN alone is not accepted: track structure cannot be determined (provide CUE or TOC)",
        )),
        Some("iso") => Err(OpenDumperError::new(
            ErrorCode::Unsupported,
            "ISO input is not supported by CHD convert; provide CUE/BIN or TOC/BIN",
        )),
        _ => Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "cannot determine image type from extension; expected .cue, .toc, or .chd",
        )),
    }
}

fn sha256(path: &Path) -> Result<String, OpenDumperError> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = std::io::Read::read(&mut file, &mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(encoded, "{byte:02x}");
    }
    Ok(encoded)
}

fn file_len(path: &Path) -> Result<u64, OpenDumperError> {
    Ok(fs::metadata(path)?.len())
}

fn reject_symlink(path: &Path, label: &str) -> Result<(), OpenDumperError> {
    let metadata = fs::symlink_metadata(path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot stat {label} {}: {error}", path.display()),
        )
    })?;
    if metadata.file_type().is_symlink() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("{label} must not be a symlink: {}", path.display()),
        ));
    }
    if !metadata.is_file() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("{label} is not a regular file: {}", path.display()),
        ));
    }
    Ok(())
}

fn canonical_file(path: &Path, label: &str) -> Result<PathBuf, OpenDumperError> {
    reject_symlink(path, label)?;
    let canonical = fs::canonicalize(path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot resolve {label} {}: {error}", path.display()),
        )
    })?;
    reject_symlink(&canonical, label)?;
    Ok(canonical)
}

fn canonical_file_within(
    path: &Path,
    allowed_root: &Path,
    label: &str,
) -> Result<PathBuf, OpenDumperError> {
    let canonical = canonical_file(path, label)?;
    let root = fs::canonicalize(allowed_root).map_err(OpenDumperError::from)?;
    if !canonical.starts_with(&root) {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("{label} escapes the source directory: {}", path.display()),
        ));
    }
    Ok(canonical)
}

fn resolve_source_input(path: &Path) -> Result<(SourceImageKind, PathBuf), OpenDumperError> {
    let kind = detect_source_kind(path)?;
    let file = if path.is_dir() {
        match kind {
            SourceImageKind::Cue => path.join("disc.cue"),
            SourceImageKind::Toc => path.join("disc.toc"),
            SourceImageKind::Chd => {
                return Err(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    "CHD directory input is not supported",
                ));
            }
        }
    } else {
        path.to_path_buf()
    };
    let file = canonical_file(&file, "source image")?;
    Ok((kind, file))
}

/// Locate `toc2cue` (trusted operator configuration / PATH).
///
/// # Errors
///
/// Returns [`ErrorCode::Unsupported`] when `toc2cue` is not found.
pub fn detect_toc2cue(explicit: Option<&Path>) -> Result<PathBuf, OpenDumperError> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join("toc2cue");
            if is_executable_file(&candidate) {
                return Ok(candidate);
            }
        }
    }
    for candidate in ["/usr/bin/toc2cue", "/usr/local/bin/toc2cue"] {
        let candidate = PathBuf::from(candidate);
        if is_executable_file(&candidate) {
            return Ok(candidate);
        }
    }
    Err(OpenDumperError::new(
        ErrorCode::Unsupported,
        "toc2cue was not found; install cdrdao or pass --toc2cue",
    ))
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn run_toc2cue(
    toc2cue: &ResolvedExecutable,
    toc_path: &Path,
    cue_path: &Path,
    timeout: Duration,
) -> Result<Vec<String>, OpenDumperError> {
    let cwd = toc_path.parent().ok_or_else(|| {
        OpenDumperError::new(ErrorCode::InvalidArgument, "TOC has no parent directory")
    })?;
    let spec = CommandSpec::new(toc2cue.clone())
        .cwd(cwd)
        .arg(toc_path.as_os_str().to_os_string())
        .arg(cue_path.as_os_str().to_os_string());
    let limits = ProcessLimits::new(timeout, TOC2CUE_OUTPUT_CAP)?;
    let validator = |_output: &ProcessOutput| match fs::metadata(cue_path) {
        Ok(metadata) if metadata.is_file() && metadata.len() > 0 => Ok(()),
        _ => Err(OpenDumperError::new(
            ErrorCode::Io,
            "toc2cue did not produce a non-empty CUE file",
        )),
    };
    let output = opendumper_app::run_checked(
        &LinuxProcessRunner,
        &spec,
        limits,
        &CancelToken::new(),
        &validator,
    )
    .map_err(|failure| {
        let stderr = String::from_utf8_lossy(failure.output().stderr());
        let tail: String = stderr
            .chars()
            .rev()
            .take(1000)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        OpenDumperError::new(
            failure.error().code(),
            format!(
                "toc2cue failed: {}; stderr: {}",
                failure.error().message(),
                tail
            ),
        )
    })?;
    let stderr = String::from_utf8_lossy(output.stderr());
    Ok(stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToString::to_string)
        .collect())
}

fn resolve_toc2cue(explicit: Option<&Path>) -> Result<ResolvedExecutable, OpenDumperError> {
    let path = detect_toc2cue(explicit)?;
    let policy = ExecutablePolicy::new([path.clone()]);
    policy.resolve(&path)
}

/// Convert a CUE/BIN or TOC/BIN image to CHD.
///
/// The source image is never modified. The output is written to a temporary file
/// and committed atomically; an existing destination is never overwritten.
///
/// # Errors
///
/// Returns an error for unsupported input, missing toc2cue (for TOC input),
/// invalid output policy, CHD creation failure, or commit failure.
pub fn create_chd_from_image(
    source: &Path,
    output: &Path,
    policy: &OutputPolicy,
    toc2cue: Option<&Path>,
) -> Result<ChdConversionResult, OpenDumperError> {
    let (kind, source_file) = resolve_source_input(source)?;
    if matches!(kind, SourceImageKind::Chd) {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "source is already a CHD; use --format bin-cue to restore",
        ));
    }

    let request = OutputRequest::new(output, OutputKind::File);
    let plan = plan_output(&request, policy)?;
    let parent = plan
        .path()
        .parent()
        .ok_or_else(|| OpenDumperError::new(ErrorCode::InvalidArgument, "output has no parent"))?;
    let mut work = WorkDirectory::create_in(parent)?;

    let mut limitations = vec![
        "CHD created by libchdman-rs (MAME CHD core); official chdman interop was not executed in this run".to_string(),
        "no physical-media or emulator acceptance was performed in this run".to_string(),
        "progress/cancel callbacks are not wired to CLI/API; conversion runs until completion or process termination".to_string(),
    ];

    let cue_path = match kind {
        SourceImageKind::Cue => source_file.clone(),
        SourceImageKind::Toc => {
            let toc2cue_exe = resolve_toc2cue(toc2cue)?;
            let temp_cue = work.path().join("disc.cue");
            let warnings = run_toc2cue(
                &toc2cue_exe,
                &source_file,
                &temp_cue,
                Duration::from_secs(60),
            )?;
            for warning in warnings {
                limitations.push(format!("toc2cue: {warning}"));
            }
            // toc2cue writes a BIN filename based on the TOC's FILE directive.
            // Ensure the referenced BIN exists relative to the temp CUE.
            // toc2cue keeps the original BIN name; we need the BIN next to the CUE.
            link_referenced_bins(&source_file, &temp_cue, work.path(), &mut limitations)?;
            limitations.push(
                "TOC was converted to a temporary CUE via toc2cue before CHD creation; TOC-specific metadata may not be representable in CHD".to_string(),
            );
            temp_cue
        }
        SourceImageKind::Chd => unreachable!(),
    };

    // Ensure the CUE's referenced files are accessible. For a CUE source we
    // create symlink-free hard links/copies into the work dir only when needed.
    let cue_for_chd = if kind == SourceImageKind::Cue {
        prepare_cue_in_workdir(&source_file, work.path(), &mut limitations)?
    } else {
        cue_path
    };

    let temp_chd = work.path().join("out.chd");
    let mut progress = |_p: libchdman_rs::CompressionProgress| {};
    let cancel = || false;
    cd::create_from_cue(
        &cue_for_chd,
        &temp_chd,
        CdCreateOptions::default(),
        &mut progress,
        &cancel,
    )
    .map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Internal,
            format!("libchdman-rs createcd failed: {error:?}"),
        )
    })?;

    let (track_count, chd_version) = inspect_chd(&temp_chd)?;
    let output_sha256 = sha256(&temp_chd)?;
    let output_bytes = file_len(&temp_chd)?;

    if let Err(error) = work.commit_file(&temp_chd, &plan) {
        work.keep();
        return Err(error);
    }
    if let Err(error) = work.cleanup() {
        limitations.push(format!(
            "temporary files were not removed: {}",
            error.message()
        ));
    }

    Ok(ChdConversionResult {
        operation: "create".to_string(),
        source: source_file,
        output: plan.path().to_path_buf(),
        output_sha256,
        output_bytes,
        track_count,
        chd_version,
        limitations,
    })
}

fn inspect_chd(path: &Path) -> Result<(Option<u32>, Option<u32>), OpenDumperError> {
    let path_str = path
        .to_str()
        .ok_or_else(|| OpenDumperError::new(ErrorCode::InvalidArgument, "CHD path is not UTF-8"))?;
    let chd = Chd::open(path_str, false, None).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Internal,
            format!("cannot open created CHD: {error:?}"),
        )
    })?;
    let info = chd.info().map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Internal,
            format!("cannot read CHD info: {error:?}"),
        )
    })?;
    let track_count = if info.is_cd || info.is_gd {
        Some(info.track_count)
    } else {
        None
    };
    Ok((track_count, Some(info.version)))
}

fn parse_cue_file_names(cue_path: &Path) -> Result<Vec<String>, OpenDumperError> {
    let text = fs::read_to_string(cue_path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read CUE {}: {error}", cue_path.display()),
        )
    })?;
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("FILE ") {
            // FILE "name" BINARY
            if let Some(start) = rest.find('"') {
                let rest = &rest[start + 1..];
                if let Some(end) = rest.find('"') {
                    let name = &rest[..end];
                    if !name.is_empty() {
                        names.push(name.to_string());
                    }
                }
            }
        }
    }
    Ok(names)
}

fn parse_toc_datafile_names(toc_path: &Path) -> Result<Vec<String>, OpenDumperError> {
    let text = fs::read_to_string(toc_path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read TOC {}: {error}", toc_path.display()),
        )
    })?;
    let mut names = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("//") || line.is_empty() {
            continue;
        }
        // DATAFILE "name" ...
        // FILE "name" ...
        let rest = line
            .strip_prefix("DATAFILE ")
            .or_else(|| line.strip_prefix("FILE "))
            .or_else(|| line.strip_prefix("AUDIOFILE "));
        let Some(rest) = rest else { continue };
        if let Some(start) = rest.find('"') {
            let rest = &rest[start + 1..];
            if let Some(end) = rest.find('"') {
                let name = &rest[..end];
                if !name.is_empty() && !names.iter().any(|n| n == name) {
                    names.push(name.to_string());
                }
            }
        }
    }
    Ok(names)
}

fn parse_cue_msf_frames(value: &str) -> Option<u32> {
    let mut parts = value.split(':');
    let (mm, ss, ff, None) = (parts.next()?, parts.next()?, parts.next()?, parts.next()) else {
        return None;
    };
    if mm.len() != 2 || ss.len() != 2 || ff.len() != 2 {
        return None;
    }
    let (mm, ss, ff) = (
        mm.parse::<u32>().ok()?,
        ss.parse::<u32>().ok()?,
        ff.parse::<u32>().ok()?,
    );
    if ss >= 60 || ff >= 75 {
        return None;
    }
    Some(mm * 60 * 75 + ss * 75 + ff)
}

#[allow(clippy::too_many_lines)] // One linear structural scan over libchdman-rs CUE output.
fn validate_extracted_cue_references_bin(
    cue_path: &Path,
    expected_bin_name: &str,
) -> Result<(), OpenDumperError> {
    let names = parse_cue_file_names(cue_path)?;
    if names.len() != 1 || names[0] != expected_bin_name {
        return Err(OpenDumperError::new(
            ErrorCode::Io,
            format!(
                "extractcd produced CUE with unexpected FILE reference(s): expected [\"{expected_bin_name}\"], got {names:?}"
            ),
        ));
    }

    let text = fs::read_to_string(cue_path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read extracted CUE {}: {error}", cue_path.display()),
        )
    })?;
    let mut saw_track = false;
    let mut track_has_index01 = false;
    let mut expected_track_num: u32 = 1;
    let mut index00_frames: Option<u32> = None;
    let mut index01_frames: Option<u32> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("TRACK ") {
            if saw_track && !track_has_index01 {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    "extractcd produced CUE with TRACK missing INDEX 01",
                ));
            }
            let mut parts = rest.split_whitespace();
            let number = parts.next().unwrap_or("");
            let mode = parts.next();
            if mode.is_none() || parts.next().is_some() {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    format!("extractcd produced CUE with malformed TRACK line: {line}"),
                ));
            }
            let track_num = number.parse::<u32>().map_err(|_| {
                OpenDumperError::new(
                    ErrorCode::Io,
                    format!("extractcd produced CUE with invalid TRACK number: {line}"),
                )
            })?;
            if track_num != expected_track_num {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    format!(
                        "extractcd produced CUE with non-sequential TRACK number: expected {expected_track_num:02}, got {line}"
                    ),
                ));
            }
            saw_track = true;
            track_has_index01 = false;
            index00_frames = None;
            index01_frames = None;
            expected_track_num += 1;
        } else if let Some(rest) = line.strip_prefix("INDEX ") {
            if !saw_track {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    "extractcd produced CUE with INDEX outside TRACK",
                ));
            }
            let mut parts = rest.split_whitespace();
            let num = parts.next().unwrap_or("");
            let msf = parts.next().unwrap_or("");
            if parts.next().is_some() {
                return Err(OpenDumperError::new(
                    ErrorCode::Io,
                    format!("extractcd produced CUE with invalid INDEX entry: {line}"),
                ));
            }
            let frames = parse_cue_msf_frames(msf).ok_or_else(|| {
                OpenDumperError::new(
                    ErrorCode::Io,
                    format!("extractcd produced CUE with invalid INDEX entry: {line}"),
                )
            })?;
            match num {
                "00" => {
                    if index00_frames.is_some() {
                        return Err(OpenDumperError::new(
                            ErrorCode::Io,
                            "extractcd produced CUE with duplicate INDEX 00",
                        ));
                    }
                    if let Some(index01) = index01_frames
                        && frames >= index01
                    {
                        return Err(OpenDumperError::new(
                            ErrorCode::Io,
                            "extractcd produced CUE with INDEX 00 not before INDEX 01",
                        ));
                    }
                    index00_frames = Some(frames);
                }
                "01" => {
                    if index01_frames.is_some() {
                        return Err(OpenDumperError::new(
                            ErrorCode::Io,
                            "extractcd produced CUE with duplicate INDEX 01",
                        ));
                    }
                    if let Some(index00) = index00_frames
                        && index00 >= frames
                    {
                        return Err(OpenDumperError::new(
                            ErrorCode::Io,
                            "extractcd produced CUE with INDEX 00 not before INDEX 01",
                        ));
                    }
                    index01_frames = Some(frames);
                    track_has_index01 = true;
                }
                _ => {
                    return Err(OpenDumperError::new(
                        ErrorCode::Io,
                        format!("extractcd produced CUE with unsupported INDEX number: {num}"),
                    ));
                }
            }
        }
    }
    if saw_track && !track_has_index01 {
        return Err(OpenDumperError::new(
            ErrorCode::Io,
            "extractcd produced CUE with TRACK missing INDEX 01",
        ));
    }
    if !saw_track {
        return Err(OpenDumperError::new(
            ErrorCode::Io,
            "extractcd produced CUE missing TRACK/INDEX structure",
        ));
    }
    Ok(())
}

fn safe_join(base: &Path, name: &str) -> Result<PathBuf, OpenDumperError> {
    let rel = Path::new(name);
    if rel.is_absolute()
        || rel.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("referenced file name is not a safe relative path: {name}"),
        ));
    }
    let base = fs::canonicalize(base).map_err(OpenDumperError::from)?;
    let joined = base.join(rel);
    // The target may not exist yet for destination; for source we canonicalize.
    Ok(joined)
}

fn link_or_copy(src: &Path, dst: &Path) -> Result<(), OpenDumperError> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    if fs::hard_link(src, dst).is_ok() {
        Ok(())
    } else {
        fs::copy(src, dst)?;
        Ok(())
    }
}

fn link_referenced_bins(
    original_toc: &Path,
    generated_cue: &Path,
    work_dir: &Path,
    limitations: &mut Vec<String>,
) -> Result<(), OpenDumperError> {
    let toc_dir = original_toc.parent().ok_or_else(|| {
        OpenDumperError::new(ErrorCode::InvalidArgument, "TOC has no parent directory")
    })?;
    let bin_names = parse_toc_datafile_names(original_toc)?;
    let cue_names = parse_cue_file_names(generated_cue)?;
    // Link the actual BIN files referenced by TOC into work dir using the names
    // referenced by the generated CUE (toc2cue usually preserves the basename).
    for name in &bin_names {
        let src = safe_join(toc_dir, name)?;
        let src = canonical_file_within(&src, toc_dir, "referenced BIN")?;
        // Place at work_dir/<basename> and also at any cue-referenced name if different.
        let base_name = Path::new(name).file_name().ok_or_else(|| {
            OpenDumperError::new(ErrorCode::InvalidArgument, "BIN name has no basename")
        })?;
        let dst = work_dir.join(base_name);
        if !dst.exists() {
            link_or_copy(&src, &dst)?;
        }
    }
    // Ensure every CUE-referenced file exists in work dir.
    for name in &cue_names {
        let rel = Path::new(name);
        if rel.is_absolute()
            || rel
                .components()
                .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("CUE references unsafe path: {name}"),
            ));
        }
        let dst = work_dir.join(rel);
        if dst.exists() {
            continue;
        }
        // Try to find it next to the original TOC.
        let src = safe_join(toc_dir, name)?;
        if src.exists() {
            let src = canonical_file_within(&src, toc_dir, "referenced BIN")?;
            link_or_copy(&src, &dst)?;
        } else {
            // Try basename match from TOC bin names.
            let base = rel.file_name().and_then(|s| s.to_str()).unwrap_or("");
            let mut found = false;
            for bin_name in &bin_names {
                let bin_base = Path::new(bin_name)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("");
                if bin_base == base {
                    let src = safe_join(toc_dir, bin_name)?;
                    let src = canonical_file_within(&src, toc_dir, "referenced BIN")?;
                    link_or_copy(&src, &dst)?;
                    found = true;
                    break;
                }
            }
            if !found {
                return Err(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    format!("CUE references missing file: {name}"),
                ));
            }
        }
    }
    if bin_names.is_empty() {
        limitations.push(
            "TOC contained no DATAFILE/FILE reference; CUE conversion may be incomplete"
                .to_string(),
        );
    }
    Ok(())
}

fn prepare_cue_in_workdir(
    source_cue: &Path,
    work_dir: &Path,
    limitations: &mut Vec<String>,
) -> Result<PathBuf, OpenDumperError> {
    let cue_dir = source_cue.parent().ok_or_else(|| {
        OpenDumperError::new(ErrorCode::InvalidArgument, "CUE has no parent directory")
    })?;
    let cue_name = source_cue
        .file_name()
        .ok_or_else(|| OpenDumperError::new(ErrorCode::InvalidArgument, "CUE has no file name"))?;
    let dst_cue = work_dir.join(cue_name);
    link_or_copy(&canonical_file(source_cue, "source CUE")?, &dst_cue)?;

    let names = parse_cue_file_names(source_cue)?;
    if names.is_empty() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "CUE does not reference any FILE; track structure cannot be determined",
        ));
    }
    for name in &names {
        let rel = Path::new(name);
        if rel.is_absolute()
            || rel.components().any(|c| {
                matches!(
                    c,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )
            })
        {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                format!("CUE references unsafe path: {name}"),
            ));
        }
        let src = safe_join(cue_dir, name)?;
        let src = canonical_file_within(&src, cue_dir, "referenced BIN")?;
        let dst = work_dir.join(rel);
        if !dst.exists() {
            link_or_copy(&src, &dst)?;
        }
    }
    let _ = limitations; // reserved for future warnings
    Ok(dst_cue)
}

/// Restore a CHD image to CUE/BIN.
///
/// The source CHD is never modified. Output is written to a temporary directory
/// and committed atomically; an existing destination is never overwritten.
///
/// # Errors
///
/// Returns an error for invalid input, unsupported CHD type, extraction failure,
/// or commit failure.
pub fn extract_chd_to_cuebin(
    source: &Path,
    output: &Path,
    policy: &OutputPolicy,
) -> Result<ChdConversionResult, OpenDumperError> {
    let (kind, source_file) = resolve_source_input(source)?;
    if kind != SourceImageKind::Chd {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "restore expects a .chd source image",
        ));
    }

    let request = OutputRequest::new(output, OutputKind::Directory);
    let plan = plan_output(&request, policy)?;
    let root = plan
        .path()
        .parent()
        .ok_or_else(|| OpenDumperError::new(ErrorCode::InvalidArgument, "output has no parent"))?;
    let mut work = WorkDirectory::create_in(root)?;

    let (track_count, chd_version) = inspect_chd(&source_file)?;
    let temp_cue = work.path().join("disc.cue");
    let temp_bin = work.path().join("disc.bin");

    let mut progress = |_bytes: u64| {};
    cd::extract_to_cue(&source_file, &temp_cue, &temp_bin, &mut progress).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Internal,
            format!("libchdman-rs extractcd failed: {error:?}"),
        )
    })?;

    // Validate basic outputs exist.
    let cue_meta = fs::metadata(&temp_cue).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("extractcd did not produce CUE: {error}"),
        )
    })?;
    let bin_meta = fs::metadata(&temp_bin).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("extractcd did not produce BIN: {error}"),
        )
    })?;
    if !cue_meta.is_file() || cue_meta.len() == 0 {
        return Err(OpenDumperError::new(
            ErrorCode::Io,
            "extractcd produced an empty CUE",
        ));
    }
    if !bin_meta.is_file() || bin_meta.len() == 0 {
        return Err(OpenDumperError::new(
            ErrorCode::Io,
            "extractcd produced an empty BIN",
        ));
    }
    validate_extracted_cue_references_bin(&temp_cue, "disc.bin")?;

    // Commit as a directory containing disc.cue + disc.bin.
    let stage = work.path().join("final");
    fs::create_dir(&stage)?;
    fs::rename(&temp_cue, stage.join("disc.cue"))?;
    fs::rename(&temp_bin, stage.join("disc.bin"))?;

    let output_sha256 = sha256(&stage.join("disc.bin"))?;
    let output_bytes = file_len(&stage.join("disc.bin"))?;

    if let Err(error) = work.commit_directory(&stage, &plan) {
        work.keep();
        return Err(error);
    }

    let mut limitations = vec![
        "CHD extracted by libchdman-rs (MAME CHD core); official chdman interop was not executed in this run".to_string(),
        "no physical-media or emulator acceptance was performed in this run".to_string(),
        "extracted CUE/BIN represents the CHD content; source CHD was not modified".to_string(),
        "progress callback is not wired to CLI/API; extraction runs until completion or process termination".to_string(),
    ];
    if track_count.is_some() {
        limitations.push("track count is reported from CHD metadata; CUE/INDEX/pregap semantics should be verified against the source".to_string());
    }
    if let Err(error) = work.cleanup() {
        push_cleanup_limitation(&mut limitations, &error);
    }

    Ok(ChdConversionResult {
        operation: "extract".to_string(),
        source: source_file,
        output: plan.path().to_path_buf(),
        output_sha256,
        output_bytes,
        track_count,
        chd_version,
        limitations,
    })
}

fn push_cleanup_limitation(limitations: &mut Vec<String>, error: &OpenDumperError) {
    limitations.push(format!(
        "temporary work directory could not be removed: {error}"
    ));
}

/// Validate a CHD file can be opened and report basic metadata.
///
/// This is a lightweight integrity/metadata check (not a full sector compare).
///
/// # Errors
///
/// Returns an error when the CHD cannot be opened or read.
pub fn validate_chd(source: &Path) -> Result<ChdConversionResult, OpenDumperError> {
    let (kind, source_file) = resolve_source_input(source)?;
    if kind != SourceImageKind::Chd {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "validate_chd expects a .chd source image",
        ));
    }
    let path_str = source_file
        .to_str()
        .ok_or_else(|| OpenDumperError::new(ErrorCode::InvalidArgument, "CHD path is not UTF-8"))?;
    let chd = Chd::open(path_str, false, None).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("cannot open CHD: {error:?}"),
        )
    })?;
    let info = chd.info().map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Internal,
            format!("cannot read CHD info: {error:?}"),
        )
    })?;
    let track_count = if info.is_cd || info.is_gd {
        Some(info.track_count)
    } else {
        None
    };
    let output_sha256 = sha256(&source_file)?;
    let output_bytes = file_len(&source_file)?;
    Ok(ChdConversionResult {
        operation: "validate".to_string(),
        source: source_file.clone(),
        output: source_file,
        output_sha256,
        output_bytes,
        track_count,
        chd_version: Some(info.version),
        limitations: vec![
            "metadata/open validation only; no libchdman-rs full verify and no chdman --verify interop performed".to_string(),
        ],
    })
}

/// Verify a CHD file's metadata and data integrity using `libchdman-rs`.
///
/// This performs library CHD integrity verification (`Chd::verify()`), which
/// recomputes and checks the CHD raw SHA. It is not `chdman --verify`
/// interoperability and it does not validate against original media or emulators.
///
/// # Errors
///
/// Returns an error when the CHD cannot be opened, metadata cannot be read, or
/// integrity verification fails.
pub fn verify_chd(source: &Path) -> Result<ChdVerificationResult, OpenDumperError> {
    let (kind, source_file) = resolve_source_input(source)?;
    if kind != SourceImageKind::Chd {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "verify_chd expects a .chd source image",
        ));
    }
    let path_str = source_file
        .to_str()
        .ok_or_else(|| OpenDumperError::new(ErrorCode::InvalidArgument, "CHD path is not UTF-8"))?;
    let chd = Chd::open(path_str, false, None).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::InvalidArgument,
            format!("cannot open CHD: {error:?}"),
        )
    })?;
    let info = chd.info().map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Internal,
            format!("cannot read CHD info: {error:?}"),
        )
    })?;
    chd.verify().map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("CHD integrity verification failed (libchdman-rs): {error:?}"),
        )
    })?;

    let track_count = if info.is_cd || info.is_gd {
        Some(info.track_count)
    } else {
        None
    };
    let file_sha256 = sha256(&source_file)?;
    let file_bytes = file_len(&source_file)?;
    Ok(ChdVerificationResult {
        source: source_file,
        file_sha256,
        file_bytes,
        chd_version: info.version,
        logical_bytes: info.logical_bytes,
        hunk_bytes: info.hunk_bytes,
        hunk_count: info.hunk_count,
        track_count,
        is_cd: info.is_cd || info.is_gd,
        verification: "libchdman-rs Chd::verify() raw SHA check".to_string(),
        limitations: vec![
            "library CHD integrity verification only; not official chdman --verify interoperability".to_string(),
            "no original-media, Redump, or emulator acceptance verification performed".to_string(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "opendumper-chd-test-{}-{name}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write_minimal_mode1_cue_bin(dir: &Path) -> PathBuf {
        let mut data = Vec::new();
        for i in 0..300u32 {
            let mut sector = vec![0_u8; 2352];
            sector[0] = 0x00;
            for b in &mut sector[1..11] {
                *b = 0xff;
            }
            sector[11] = 0x00;
            sector[15] = 0x01; // MODE1
            let lba = i + 150;
            let m =
                u8::try_from(lba / (75 * 60)).expect("synthetic LBA minutes must fit in BCD byte");
            let sec = u8::try_from((lba / 75) % 60).expect("seconds must fit in u8");
            let fr = u8::try_from(lba % 75).expect("frames must fit in u8");
            sector[12] = ((m / 10) << 4) | (m % 10);
            sector[13] = ((sec / 10) << 4) | (sec % 10);
            sector[14] = ((fr / 10) << 4) | (fr % 10);
            data.extend_from_slice(&sector);
        }
        fs::write(dir.join("disc.bin"), &data).unwrap();
        fs::write(
            dir.join("disc.cue"),
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();
        dir.join("disc.cue")
    }

    #[test]
    fn converts_cue_bin_to_chd_and_restores() {
        let scratch = Scratch::new("roundtrip");
        let cue = write_minimal_mode1_cue_bin(scratch.path());
        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);

        let created = create_chd_from_image(&cue, &out_chd, &policy, None).unwrap();
        assert_eq!(created.operation, "create");
        assert_eq!(created.track_count, Some(1));
        assert!(out_chd.exists());
        assert!(!scratch.path().join("out.chd.tmp").exists());

        let restored_dir = scratch.path().join("restored");
        let restored = extract_chd_to_cuebin(&out_chd, &restored_dir, &policy).unwrap();
        assert_eq!(restored.operation, "extract");
        let original = fs::read(scratch.path().join("disc.bin")).unwrap();
        let roundtrip = fs::read(restored_dir.join("disc.bin")).unwrap();
        assert_eq!(original, roundtrip);
    }

    #[test]
    fn rejects_bin_without_track_structure() {
        let scratch = Scratch::new("bin");
        let bin = scratch.path().join("disc.bin");
        fs::write(&bin, vec![0_u8; 2352]).unwrap();
        let err = detect_source_kind(&bin).unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn refuses_overwrite() {
        let scratch = Scratch::new("overwrite");
        let cue = write_minimal_mode1_cue_bin(scratch.path());
        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        create_chd_from_image(&cue, &out_chd, &policy, None).unwrap();
        let err = create_chd_from_image(&cue, &out_chd, &policy, None).unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn verify_chd_reports_metadata_and_passes_for_valid_image() {
        let scratch = Scratch::new("verify-ok");
        let cue = write_minimal_mode1_cue_bin(scratch.path());
        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        create_chd_from_image(&cue, &out_chd, &policy, None).unwrap();

        let result = verify_chd(&out_chd).unwrap();
        assert_eq!(result.chd_version, 5);
        assert_eq!(result.track_count, Some(1));
        assert!(result.is_cd);
        assert_eq!(result.logical_bytes, 300 * 2448);
        assert!(result.hunk_count > 0);
        assert_eq!(
            result.verification,
            "libchdman-rs Chd::verify() raw SHA check"
        );
        assert!(
            result
                .limitations
                .iter()
                .any(|m| m.contains("library CHD integrity verification only"))
        );
    }

    #[test]
    fn verify_chd_rejects_corrupted_image() {
        let scratch = Scratch::new("verify-bad");
        let cue = write_minimal_mode1_cue_bin(scratch.path());
        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        create_chd_from_image(&cue, &out_chd, &policy, None).unwrap();

        let mut bytes = fs::read(&out_chd).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        fs::write(&out_chd, &bytes).unwrap();

        let err = verify_chd(&out_chd).unwrap_err();
        assert!(matches!(
            err.code(),
            ErrorCode::Io | ErrorCode::InvalidArgument
        ));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_intermediate_symlink_escape_and_accepts_nested_relative() {
        use std::os::unix::fs::symlink;

        let scratch = Scratch::new("symlink-escape");
        let inside = scratch.path().join("inside");
        let outside = scratch.path().join("outside");
        let nested = inside.join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::create_dir_all(&outside).unwrap();

        let mut data = Vec::new();
        for i in 0..150u32 {
            let mut sector = vec![0_u8; 2352];
            sector[0] = 0x00;
            for b in &mut sector[1..11] {
                *b = 0xff;
            }
            sector[11] = 0x00;
            sector[15] = 0x01;
            let lba = i + 150;
            let m =
                u8::try_from(lba / (75 * 60)).expect("synthetic LBA minutes must fit in BCD byte");
            let sec = u8::try_from((lba / 75) % 60).expect("seconds must fit in u8");
            let fr = u8::try_from(lba % 75).expect("frames must fit in u8");
            sector[12] = ((m / 10) << 4) | (m % 10);
            sector[13] = ((sec / 10) << 4) | (sec % 10);
            sector[14] = ((fr / 10) << 4) | (fr % 10);
            data.extend_from_slice(&sector);
        }
        fs::write(outside.join("track.bin"), &data).unwrap();
        symlink(&outside, inside.join("alias")).unwrap();
        fs::write(
            inside.join("disc.cue"),
            "FILE \"alias/track.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();

        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let err = create_chd_from_image(
            &inside.join("disc.cue"),
            &scratch.path().join("out.chd"),
            &policy,
            None,
        )
        .unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidArgument);
        assert!(err.message().contains("escapes the source directory"));

        fs::write(nested.join("track.bin"), &data).unwrap();
        fs::write(
            inside.join("nested.cue"),
            "FILE \"nested/track.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();
        let created = create_chd_from_image(
            &inside.join("nested.cue"),
            &scratch.path().join("nested.chd"),
            &policy,
            None,
        )
        .unwrap();
        assert_eq!(created.track_count, Some(1));
    }

    #[test]
    fn cleanup_failure_becomes_limitation_not_error() {
        let mut limitations = vec!["existing".to_string()];
        let error = OpenDumperError::new(ErrorCode::Io, "permission denied");
        push_cleanup_limitation(&mut limitations, &error);
        assert_eq!(limitations.len(), 2);
        assert_eq!(limitations[0], "existing");
        assert!(
            limitations[1].contains("temporary work directory could not be removed:"),
            "limitation must describe cleanup failure: {}",
            limitations[1]
        );
        assert!(
            limitations[1].contains("permission denied"),
            "limitation must include the underlying error: {}",
            limitations[1]
        );
    }

    fn write_mode1_bin(path: &Path, sectors: u32, fill: u8) {
        let mut data = Vec::new();
        for i in 0..sectors {
            let mut sector = vec![fill; 2352];
            sector[0] = 0x00;
            for b in &mut sector[1..11] {
                *b = 0xff;
            }
            sector[11] = 0x00;
            sector[15] = 0x01; // MODE1
            let lba = i + 150;
            let m =
                u8::try_from(lba / (75 * 60)).expect("synthetic LBA minutes must fit in BCD byte");
            let sec = u8::try_from((lba / 75) % 60).expect("seconds must fit in u8");
            let fr = u8::try_from(lba % 75).expect("frames must fit in u8");
            sector[12] = ((m / 10) << 4) | (m % 10);
            sector[13] = ((sec / 10) << 4) | (sec % 10);
            sector[14] = ((fr / 10) << 4) | (fr % 10);
            data.extend_from_slice(&sector);
        }
        fs::write(path, &data).unwrap();
    }

    #[test]
    fn cue_same_basename_different_dirs_roundtrips_distinct_bytes() {
        // CR-01 probe: two different BIN sources share the same basename in different
        // directories. The CUE references them by different relative paths.
        let scratch = Scratch::new("same-basename-cue");
        let a = scratch.path().join("a");
        let b = scratch.path().join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        write_mode1_bin(&a.join("track.bin"), 150, 0xA1);
        write_mode1_bin(&b.join("track.bin"), 150, 0xB2);

        // Canonical sources are distinct.
        let a_can = fs::canonicalize(a.join("track.bin")).unwrap();
        let b_can = fs::canonicalize(b.join("track.bin")).unwrap();
        assert_ne!(a_can, b_can, "sources must be distinct files");
        let a_bytes = fs::read(&a_can).unwrap();
        let b_bytes = fs::read(&b_can).unwrap();
        assert_ne!(a_bytes, b_bytes, "source bytes must differ");

        fs::write(
            scratch.path().join("disc.cue"),
            "FILE \"a/track.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\nFILE \"b/track.bin\" BINARY\n  TRACK 02 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();

        // Observe staging destinations through the actual CUE staging helper.
        let work = scratch.path().join("work");
        fs::create_dir_all(&work).unwrap();
        let mut limitations = Vec::new();
        let staged_cue =
            prepare_cue_in_workdir(&scratch.path().join("disc.cue"), &work, &mut limitations)
                .unwrap();
        assert!(staged_cue.exists());
        // Staging destinations preserve relative paths (no basename collapse).
        let staged_a = work.join("a/track.bin");
        let staged_b = work.join("b/track.bin");
        assert!(staged_a.exists(), "staged a/track.bin missing");
        assert!(staged_b.exists(), "staged b/track.bin missing");
        assert_eq!(fs::read(&staged_a).unwrap(), a_bytes);
        assert_eq!(fs::read(&staged_b).unwrap(), b_bytes);

        // Actual conversion path.
        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let created =
            create_chd_from_image(&scratch.path().join("disc.cue"), &out_chd, &policy, None)
                .unwrap();
        assert_eq!(created.operation, "create");

        let restored = scratch.path().join("restored");
        let extract = extract_chd_to_cuebin(&out_chd, &restored, &policy).unwrap();
        assert_eq!(extract.operation, "extract");

        // Restored BIN must contain both tracks' distinct bytes in order.
        let restored_bin = fs::read(restored.join("disc.bin")).unwrap();
        assert_eq!(restored_bin.len(), a_bytes.len() + b_bytes.len());
        assert_eq!(&restored_bin[..a_bytes.len()], a_bytes.as_slice());
        assert_eq!(&restored_bin[a_bytes.len()..], b_bytes.as_slice());

        // Generated/restored CUE references.
        let restored_cue = fs::read_to_string(restored.join("disc.cue")).unwrap();
        assert!(restored_cue.contains("TRACK 01"));
        assert!(restored_cue.contains("TRACK 02"));
        assert_eq!(fs::read(&a_can).unwrap(), a_bytes, "source A changed");
        assert_eq!(fs::read(&b_can).unwrap(), b_bytes, "source B changed");
    }

    #[test]
    fn toc_nested_single_source_roundtrips_and_staging_is_unambiguous() {
        // CR-01 probe (TOC path): nested path + basename-preserving toc2cue output.
        // Confirms no same-basename collision when there is a single canonical source.
        let scratch = Scratch::new("toc-nested");
        let nested = scratch.path().join("nested");
        fs::create_dir_all(&nested).unwrap();
        // 150 sectors = 2 seconds
        write_mode1_bin(&nested.join("track.bin"), 150, 0xC3);
        let source_bytes = fs::read(nested.join("track.bin")).unwrap();

        let toc = scratch.path().join("disc.toc");
        fs::write(
            &toc,
            "CD_ROM\n\n// Track 1\nTRACK MODE1_RAW\nNO COPY\nNO PRE_EMPHASIS\nTWO_CHANNEL_AUDIO\nDATAFILE \"nested/track.bin\" 00:02:00\n",
        )
        .unwrap();

        // Confirm toc2cue is available (actual conversion path dependency).
        let toc2cue_exe = match resolve_toc2cue(None) {
            Ok(exe) => exe,
            Err(e) => {
                eprintln!("skipping TOC path probe: {e}");
                return;
            }
        };

        // Observe generated CUE refs and staging destinations via actual helpers.
        let work = scratch.path().join("work");
        fs::create_dir_all(&work).unwrap();
        let temp_cue = work.join("disc.cue");
        let warnings = run_toc2cue(&toc2cue_exe, &toc, &temp_cue, Duration::from_secs(30)).unwrap();
        let generated_cue = fs::read_to_string(&temp_cue).unwrap();
        assert!(
            generated_cue.contains("FILE \"nested/track.bin\" BINARY")
                || generated_cue.contains("FILE \"track.bin\" BINARY"),
            "unexpected toc2cue CUE: {generated_cue}"
        );

        let mut limitations = warnings;
        link_referenced_bins(&toc, &temp_cue, &work, &mut limitations).unwrap();

        // The CUE-referenced path must exist in staging and match canonical source bytes.
        let cue_names = parse_cue_file_names(&temp_cue).unwrap();
        assert_ne!(cue_names.len(), 0);
        for name in &cue_names {
            let staged = work.join(name);
            assert!(staged.exists(), "staged CUE ref missing: {name}");
            assert_eq!(
                fs::read(&staged).unwrap(),
                source_bytes,
                "staged bytes mismatch for {name}"
            );
        }

        // Also verify the canonical source is the expected one.
        let toc_names = parse_toc_datafile_names(&toc).unwrap();
        assert_eq!(toc_names, vec!["nested/track.bin".to_string()]);
        let canonical = canonical_file_within(
            &scratch.path().join("nested/track.bin"),
            scratch.path(),
            "referenced BIN",
        )
        .unwrap();
        assert_eq!(fs::read(&canonical).unwrap(), source_bytes);

        // Actual full conversion path.
        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let created = create_chd_from_image(&toc, &out_chd, &policy, None).unwrap();
        assert_eq!(created.operation, "create");
        let restored = scratch.path().join("restored");
        extract_chd_to_cuebin(&out_chd, &restored, &policy).unwrap();
        let restored_bin = fs::read(restored.join("disc.bin")).unwrap();
        assert_eq!(restored_bin, source_bytes);
        assert_eq!(
            fs::read(&canonical).unwrap(),
            source_bytes,
            "source BIN changed"
        );
    }

    #[test]
    fn toc_duplicate_same_source_reference_roundtrips() {
        // CR-01 probe: same source BIN referenced twice by TOC (legal duplicate reference).
        let scratch = Scratch::new("toc-dup-same-source");
        write_mode1_bin(&scratch.path().join("disc.bin"), 300, 0xD4);
        let source_bytes = fs::read(scratch.path().join("disc.bin")).unwrap();
        let toc = scratch.path().join("disc.toc");
        fs::write(
            &toc,
            "CD_ROM\n\nTRACK MODE1_RAW\nNO COPY\nNO PRE_EMPHASIS\nTWO_CHANNEL_AUDIO\nDATAFILE \"disc.bin\" 00:02:00\n\nTRACK MODE1_RAW\nNO COPY\nNO PRE_EMPHASIS\nTWO_CHANNEL_AUDIO\nDATAFILE \"disc.bin\" #150 00:02:00\n",
        )
        .unwrap();

        if resolve_toc2cue(None).is_err() {
            eprintln!("skipping TOC path probe: toc2cue not found");
            return;
        }

        // Parser dedupes identical source names.
        let names = parse_toc_datafile_names(&toc).unwrap();
        assert_eq!(names, vec!["disc.bin".to_string()]);

        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let out_chd = scratch.path().join("out.chd");
        let created = create_chd_from_image(&toc, &out_chd, &policy, None).unwrap();
        assert_eq!(created.operation, "create");

        let restored = scratch.path().join("restored");
        extract_chd_to_cuebin(&out_chd, &restored, &policy).unwrap();
        let restored_bin = fs::read(restored.join("disc.bin")).unwrap();
        assert_eq!(restored_bin, source_bytes);
        let restored_cue = fs::read_to_string(restored.join("disc.cue")).unwrap();
        assert!(restored_cue.contains("TRACK 01"));
        assert!(restored_cue.contains("TRACK 02"));
    }

    #[cfg(unix)]
    #[test]
    fn cue_same_basename_symlink_is_rejected_not_collided() {
        use std::os::unix::fs::symlink;

        // CR-01 probe (symlink case): same basename in different dirs, second is symlink.
        let scratch = Scratch::new("same-basename-symlink");
        let a = scratch.path().join("a");
        let b = scratch.path().join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        write_mode1_bin(&a.join("track.bin"), 150, 0xA1);
        write_mode1_bin(&scratch.path().join("real_other.bin"), 150, 0xB2);
        symlink(scratch.path().join("real_other.bin"), b.join("track.bin")).unwrap();

        fs::write(
            scratch.path().join("disc.cue"),
            "FILE \"a/track.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\nFILE \"b/track.bin\" BINARY\n  TRACK 02 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();

        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let err = create_chd_from_image(
            &scratch.path().join("disc.cue"),
            &scratch.path().join("out.chd"),
            &policy,
            None,
        )
        .unwrap_err();
        assert_eq!(err.code(), ErrorCode::InvalidArgument);
        let msg = err.message().to_ascii_lowercase();
        assert!(
            msg.contains("symlink") || msg.contains("escapes"),
            "unexpected error: {msg}"
        );
        assert!(!scratch.path().join("out.chd").exists());
    }

    #[test]
    fn toc_same_basename_different_sources_is_rejected_before_staging_collision() {
        // CR-01 actual conversion path (TOC): two different-source BINs with the same
        // basename in different dirs. This is the latent link_referenced_bins collision
        // shape; the actual toc2cue gate must reject it before staging.
        let scratch = Scratch::new("toc-same-basename-collision");
        let t1 = scratch.path().join("track1");
        let t2 = scratch.path().join("track2");
        fs::create_dir_all(&t1).unwrap();
        fs::create_dir_all(&t2).unwrap();
        write_mode1_bin(&t1.join("audio.bin"), 150, 0x11);
        write_mode1_bin(&t2.join("audio.bin"), 150, 0x22);

        let t1_bytes = fs::read(t1.join("audio.bin")).unwrap();
        let t2_bytes = fs::read(t2.join("audio.bin")).unwrap();
        assert_ne!(t1_bytes, t2_bytes, "synthetic source bytes must differ");
        let t1_can = fs::canonicalize(t1.join("audio.bin")).unwrap();
        let t2_can = fs::canonicalize(t2.join("audio.bin")).unwrap();
        assert_ne!(t1_can, t2_can, "canonical sources must differ");

        let toc = scratch.path().join("disc.toc");
        fs::write(
            &toc,
            "CD_ROM\n\nTRACK MODE1_RAW\nNO COPY\nNO PRE_EMPHASIS\nTWO_CHANNEL_AUDIO\nDATAFILE \"track1/audio.bin\" 00:02:00\n\nTRACK MODE1_RAW\nNO COPY\nNO PRE_EMPHASIS\nTWO_CHANNEL_AUDIO\nDATAFILE \"track2/audio.bin\" 00:02:00\n",
        )
        .unwrap();

        if resolve_toc2cue(None).is_err() {
            eprintln!("skipping TOC path probe: toc2cue not found");
            return;
        }

        let out_chd = scratch.path().join("out.chd");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let err = create_chd_from_image(&toc, &out_chd, &policy, None).unwrap_err();

        // Actual path evidence: toc2cue rejects this multi-datafile TOC before our
        // staging runs, so the latent basename-collision code path is not reachable.
        let msg = err.message().to_ascii_lowercase();
        assert!(
            msg.contains("toc2cue"),
            "expected toc2cue rejection, got: {}",
            err.message()
        );
        assert!(
            msg.contains("multiple data files"),
            "expected toc2cue multi-datafile rejection detail, got: {}",
            err.message()
        );

        // No output CHD and source files remain byte-identical.
        assert!(
            !out_chd.exists(),
            "output CHD must not be created on rejection"
        );
        assert!(
            !scratch.path().join("out.chd.tmp").exists(),
            "no temp output must remain"
        );
        assert_eq!(fs::read(t1.join("audio.bin")).unwrap(), t1_bytes);
        assert_eq!(fs::read(t2.join("audio.bin")).unwrap(), t2_bytes);
    }

    #[test]
    fn extracted_cue_validation_accepts_expected_disc_bin_reference() {
        let scratch = Scratch::new("cue-ok");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();
        validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap();
    }

    #[test]
    fn extracted_cue_validation_rejects_missing_file_reference() {
        let scratch = Scratch::new("cue-missing-file");
        let cue = scratch.path().join("disc.cue");
        fs::write(&cue, "REM malformed cue with no FILE line\n").unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("unexpected FILE reference"));
    }

    #[test]
    fn extracted_cue_validation_rejects_wrong_bin_name() {
        let scratch = Scratch::new("cue-wrong-name");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"other.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("other.bin"));
    }

    #[test]
    fn extracted_cue_validation_rejects_multiple_file_references() {
        let scratch = Scratch::new("cue-multi-file");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\nFILE \"disc2.bin\" BINARY\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("unexpected FILE reference"));
    }

    #[test]
    fn extracted_cue_validation_rejects_correct_file_but_missing_track_index() {
        let scratch = Scratch::new("cue-no-track");
        let cue = scratch.path().join("disc.cue");
        fs::write(&cue, "FILE \"disc.bin\" BINARY\n").unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("missing TRACK/INDEX structure"));
    }

    #[test]
    fn extracted_cue_validation_rejects_invalid_index_msf() {
        let scratch = Scratch::new("cue-bad-index");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 99:99:99\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("invalid INDEX entry"));
    }

    #[test]
    fn extracted_cue_validation_rejects_track_missing_index01() {
        let scratch = Scratch::new("cue-missing-index01");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 00 00:00:00\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("TRACK missing INDEX 01"));
    }

    #[test]
    fn extracted_cue_validation_rejects_non_sequential_track_number() {
        let scratch = Scratch::new("cue-bad-track-num");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 02 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("non-sequential TRACK number"));
    }

    #[test]
    fn extracted_cue_validation_rejects_duplicate_index01() {
        let scratch = Scratch::new("cue-dup-index01");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n    INDEX 01 00:01:00\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("duplicate INDEX 01"));
    }

    #[test]
    fn extracted_cue_validation_rejects_index00_not_before_index01() {
        let scratch = Scratch::new("cue-index00-after");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 00 00:02:00\n    INDEX 01 00:01:00\n",
        )
        .unwrap();
        let err = validate_extracted_cue_references_bin(&cue, "disc.bin").unwrap_err();
        assert_eq!(err.code(), ErrorCode::Io);
        assert!(err.message().contains("INDEX 00 not before INDEX 01"));
    }
}
