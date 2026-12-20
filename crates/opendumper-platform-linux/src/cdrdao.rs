//! cdrdao integration: the first practical dumping backend.
//!
//! cdrdao does the optical reading. This adapter only detects the tool, builds
//! an argument array, runs it through the safe process runner, validates the
//! TOC and referenced data files, and commits the artifact without overwriting.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use opendumper_app::{
    CancelToken, CommandSpec, DataTrack, DataTrackMode, DiscDumper, DumpFormat, DumpProgress,
    DumpRequest, DumpResult, ExecutablePolicy, FileImage, Identification, IdentificationStatus,
    MediaType, OutputPolicy, ProcessLimits, ProcessOutput, ProcessRunner, ResolvedExecutable,
    TrackEnd, identify, plan_output, run_checked, unavailable,
};
use opendumper_core::{ErrorCode, OpenDumperError, QualityState};
use sha2::{Digest, Sha256};

use crate::artifact::WorkDirectory;
use crate::process::LinuxProcessRunner;

const VERSION_PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const OUTPUT_CAP: usize = 8 * 1024 * 1024;

/// Locate cdrdao. An explicit path wins; otherwise PATH is searched.
///
/// The explicit path is trusted operator configuration. Never pass a value
/// received from an MCP client or other untrusted caller into it.
///
/// # Errors
///
/// Returns [`ErrorCode::Unsupported`] when cdrdao is not found.
pub fn detect_cdrdao(explicit: Option<&Path>) -> Result<PathBuf, OpenDumperError> {
    if let Some(path) = explicit {
        return Ok(path.to_path_buf());
    }
    if let Some(path) = std::env::var_os("PATH") {
        for directory in std::env::split_paths(&path) {
            let candidate = directory.join("cdrdao");
            if is_executable_file(&candidate) {
                return Ok(candidate);
            }
        }
    }
    for candidate in ["/usr/bin/cdrdao", "/usr/local/bin/cdrdao"] {
        let candidate = PathBuf::from(candidate);
        if is_executable_file(&candidate) {
            return Ok(candidate);
        }
    }
    Err(OpenDumperError::new(
        ErrorCode::Unsupported,
        "cdrdao was not found; install it or pass its path",
    ))
}

/// Locate toc2cue. An explicit path wins; otherwise PATH is searched.
///
/// The explicit path is trusted operator configuration.
///
/// # Errors
///
/// Returns [`ErrorCode::Unsupported`] when toc2cue is not found.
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
        "toc2cue was not found; install cdrdao or pass its path",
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

/// cdrdao-backed dumper.
pub struct CdrdaoDumper {
    executable: ResolvedExecutable,
    toc2cue: Option<ResolvedExecutable>,
    runner: LinuxProcessRunner,
    version: String,
}

impl CdrdaoDumper {
    /// Detect cdrdao and probe its version.
    ///
    /// # Errors
    ///
    /// Returns an error when cdrdao is missing, not allowed, or cannot be
    /// executed.
    pub fn detect(explicit: Option<&Path>) -> Result<Self, OpenDumperError> {
        let path = detect_cdrdao(explicit)?;
        let policy = ExecutablePolicy::new([path.clone()]);
        let executable = policy.resolve(&path)?;
        Self::new(executable)
    }

    /// Create a dumper for an already-resolved executable.
    ///
    /// # Errors
    ///
    /// Returns an error when the version probe fails or its output cannot be
    /// understood.
    pub fn new(executable: ResolvedExecutable) -> Result<Self, OpenDumperError> {
        let runner = LinuxProcessRunner;
        let version = probe_version(runner, &executable)?;
        Ok(Self {
            executable,
            toc2cue: None,
            runner,
            version,
        })
    }

    /// Attach the toc2cue executable used for CUE output.
    #[must_use]
    pub fn with_toc2cue(mut self, toc2cue: ResolvedExecutable) -> Self {
        self.toc2cue = Some(toc2cue);
        self
    }

    /// Detected cdrdao version string.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
    }

    fn convert_to_cue(
        &self,
        toc_path: &Path,
        cue_path: &Path,
        timeout: Duration,
    ) -> Result<Vec<String>, OpenDumperError> {
        let toc2cue = self.toc2cue.as_ref().ok_or_else(|| {
            OpenDumperError::new(
                ErrorCode::Unsupported,
                "toc2cue is required for --format bin-cue",
            )
        })?;
        let spec = CommandSpec::new(toc2cue.clone())
            .arg(toc_path.as_os_str().to_os_string())
            .arg(cue_path.as_os_str().to_os_string());
        let limits = ProcessLimits::new(timeout, OUTPUT_CAP)?;
        let validator = |_output: &ProcessOutput| match fs::metadata(cue_path) {
            Ok(metadata) if metadata.is_file() && metadata.len() > 0 => Ok(()),
            _ => Err(OpenDumperError::new(
                ErrorCode::Io,
                "toc2cue did not produce a non-empty CUE file",
            )),
        };
        let output = run_checked(&self.runner, &spec, limits, &CancelToken::new(), &validator)
            .map_err(|failure| {
                let stderr = tail(&String::from_utf8_lossy(failure.output().stderr()), 1000);
                OpenDumperError::new(
                    failure.error().code(),
                    format!(
                        "toc2cue failed: {}; stderr: {stderr}",
                        failure.error().message()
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
}

fn probe_version(
    runner: LinuxProcessRunner,
    executable: &ResolvedExecutable,
) -> Result<String, OpenDumperError> {
    let spec = CommandSpec::new(executable.clone())
        .arg("read-cd")
        .arg("-h");
    let limits = ProcessLimits::new(VERSION_PROBE_TIMEOUT, 64 * 1024)?;
    let output = runner.run(&spec, limits, &CancelToken::new())?;
    // `cdrdao read-cd -h` prints to stderr and exits 1 on cdrdao 1.2.4.
    // A help probe is not a dump, so a non-zero exit is accepted, but a
    // timed-out, cancelled or truncated probe is not.
    if output.timed_out() || output.cancelled() {
        return Err(OpenDumperError::new(
            ErrorCode::Unsupported,
            "cdrdao version probe was interrupted",
        ));
    }
    // cdrdao 1.2.4 exits 1 for the help probe. Other exits and signals are
    // treated as abnormal rather than parsed as a version.
    if output.status().signal.is_some() || !matches!(output.status().code, Some(0 | 1)) {
        return Err(OpenDumperError::new(
            ErrorCode::Unsupported,
            "cdrdao version probe exited abnormally",
        ));
    }
    if output.output_truncated() {
        return Err(OpenDumperError::new(
            ErrorCode::Unsupported,
            "cdrdao version probe output was truncated",
        ));
    }
    let mut text = String::from_utf8_lossy(output.stdout()).into_owned();
    text.push_str(&String::from_utf8_lossy(output.stderr()));
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Cdrdao version ") {
            return Ok(rest.split_whitespace().next().unwrap_or(rest).to_string());
        }
    }
    Err(OpenDumperError::new(
        ErrorCode::Unsupported,
        "could not determine the cdrdao version",
    ))
}

impl DiscDumper for CdrdaoDumper {
    #[allow(clippy::too_many_lines)] // One linear dump sequence with explicit failure branches.
    fn dump(
        &self,
        request: &DumpRequest,
        policy: &OutputPolicy,
        progress: &mut dyn FnMut(DumpProgress),
    ) -> Result<DumpResult, OpenDumperError> {
        // Reject before touching the drive or creating any directory: 2352-byte
        // raw sectors cannot carry R-W subchannel data in a CUE/BIN artifact.
        if request.format() == DumpFormat::BinCue && request.options().read_subchannel() {
            return Err(OpenDumperError::new(
                ErrorCode::Unsupported,
                "subchannel data cannot be represented in CUE/BIN; use --format bin-toc",
            ));
        }
        let plan = plan_output(request.output(), policy)?;
        let root = plan.path().parent().ok_or_else(|| {
            OpenDumperError::new(ErrorCode::InvalidArgument, "output has no parent")
        })?;
        let mut work = WorkDirectory::create_in(root)?;
        let toc_name = "disc.toc";
        let data_name = "disc.bin";
        let toc_path = work.path().join(toc_name);
        let data_path = work.path().join(data_name);

        let mut spec = CommandSpec::new(self.executable.clone())
            .cwd(work.path())
            .arg("read-cd")
            .arg("--device")
            .arg(request.drive().as_os_str().to_os_string())
            .arg("--datafile")
            .arg(data_name)
            .arg("--read-raw");
        let options = request.options();
        if options.read_subchannel() {
            spec = spec.arg("--read-subchan").arg(OsString::from("rw"));
        }
        if let Some(speed) = options.read_speed() {
            spec = spec.arg("--rspeed").arg(OsString::from(speed.to_string()));
        }
        spec = spec.arg(toc_name);

        progress(DumpProgress::Started {
            backend: "cdrdao".to_string(),
            drive: request.drive().to_path_buf(),
        });

        let limits = ProcessLimits::new(options.timeout(), OUTPUT_CAP)?;
        let validator =
            |_output: &ProcessOutput| validate_artifact(&toc_path, &data_path).map(|_| ());
        let checked = run_checked(&self.runner, &spec, limits, &CancelToken::new(), &validator);

        match checked {
            Ok(_) => {
                progress(DumpProgress::BackendFinished { succeeded: true });
                let (track_count, data_bytes, validated_data) =
                    validate_artifact(&toc_path, &data_path)?;
                let mut data_sha256 = sha256(&validated_data)?;
                let mut cue_path = None;
                let mut staging: Option<PathBuf> = None;
                let mut audio_swapped = false;
                let mut cue_warnings = Vec::new();
                if request.format() == DumpFormat::BinCue {
                    let cue = work.path().join("disc.cue");
                    let toc_sha256 = sha256(&toc_path)?;
                    cue_warnings = self.convert_to_cue(&toc_path, &cue, options.timeout())?;
                    if sha256(&toc_path)? != toc_sha256 {
                        return Err(OpenDumperError::new(
                            ErrorCode::Io,
                            "the TOC changed during CUE conversion",
                        ));
                    }
                    let after = sha256(&validated_data)?;
                    if after != data_sha256 {
                        return Err(OpenDumperError::new(
                            ErrorCode::Io,
                            "the data file changed during CUE conversion",
                        ));
                    }
                    validate_cue(&toc_path, &cue, &validated_data)?;

                    let ranges = audio_ranges(&toc_path, &validated_data)?;
                    let stage = work.path().join("final");
                    fs::create_dir(&stage)?;
                    if ranges.is_empty() {
                        fs::hard_link(&validated_data, stage.join("disc.bin"))?;
                    } else {
                        let swapped = work.path().join("disc.swapped.bin");
                        swap_audio_ranges(&validated_data, &swapped, &ranges)?;
                        verify_swapped(&validated_data, &swapped, &ranges)?;
                        fs::rename(&swapped, stage.join("disc.bin"))?;
                        audio_swapped = true;
                    }
                    fs::copy(&cue, stage.join("disc.cue"))?;
                    verify_final_layout(&stage)?;
                    data_sha256 = sha256(&stage.join("disc.bin"))?;
                    progress(DumpProgress::CueValidated {
                        path: plan.path().join("disc.cue"),
                    });
                    cue_path = Some(plan.path().join("disc.cue"));
                    staging = Some(stage);
                }
                progress(DumpProgress::ArtifactValidated {
                    track_count,
                    data_bytes,
                });
                let identification = identify_best_effort(&toc_path, &validated_data);
                let commit_source = staging.as_deref().unwrap_or_else(|| work.path());
                if let Err(error) = work.commit_directory(commit_source, &plan) {
                    work.keep();
                    return Err(error);
                }
                progress(DumpProgress::Committed {
                    path: plan.path().to_path_buf(),
                });
                // The artifact is already committed. A cleanup failure must be
                // reported but must not turn a successful dump into a failure.
                let cleanup_warning = work
                    .cleanup()
                    .err()
                    .map(|error| error.message().to_string());
                let mut limitations = vec![
                    "backend exit and TOC/data consistency only; no C2, audio offset or Redump verification".to_string(),
                    "quality is READ_COMPLETE, not VERIFIED".to_string(),
                ];
                if options.read_subchannel() {
                    limitations.push("subchannel was requested but not validated".to_string());
                }
                for warning in cue_warnings {
                    limitations.push(format!("toc2cue: {warning}"));
                }
                if audio_swapped {
                    limitations.push(
                        "CD-DA audio was byte-swapped from cdrdao big-endian to little-endian PCM; data tracks are unchanged".to_string(),
                    );
                }
                if identification.status() != IdentificationStatus::Identified {
                    limitations.push(
                        "platform could not be identified; the dump remains valid".to_string(),
                    );
                }
                if let Some(warning) = cleanup_warning {
                    limitations.push(format!("temporary files were not removed: {warning}"));
                }
                Ok(DumpResult {
                    backend: "cdrdao".to_string(),
                    backend_version: self.version.clone(),
                    toc_path: cue_path
                        .as_ref()
                        .map_or_else(|| Some(plan.path().join("disc.toc")), |_| None),
                    cue_path,
                    data_path: plan.path().join("disc.bin"),
                    track_count,
                    data_bytes,
                    data_sha256,
                    quality: QualityState::ReadComplete,
                    limitations,
                    identification,
                })
            }
            Err(failure) => {
                progress(DumpProgress::BackendFinished { succeeded: false });
                let kept = work.path().to_path_buf();
                work.keep();
                let stderr = tail(&String::from_utf8_lossy(failure.output().stderr()), 2000);
                Err(OpenDumperError::new(
                    failure.error().code(),
                    format!(
                        "{}; work directory kept at {}; cdrdao stderr: {}",
                        failure.error().message(),
                        kept.display(),
                        stderr
                    ),
                ))
            }
        }
    }
}

/// Structure extracted from a cdrdao TOC, for identification.
#[derive(Debug, Clone)]
pub struct TocAnalysis {
    /// First data track, if one with a data reference exists.
    pub data_track: Option<DataTrack>,
    /// Canonical data file referenced by the TOC.
    pub data_file: Option<PathBuf>,
    /// Media type derived from track kinds.
    pub media_type: MediaType,
}

/// Read a TOC and extract the first data track and media type.
///
#[derive(Debug)]
struct TrackStart {
    number: u8,
    offset: Option<u64>,
    file: PathBuf,
}

/// This is read-only and parses the same TOC text as the artifact validator.
///
/// # Errors
///
/// Returns an error when the TOC cannot be read or a data reference is unsafe.
#[allow(clippy::too_many_lines)] // One linear TOC scan.
pub fn analyze_toc(toc_path: &Path) -> Result<TocAnalysis, OpenDumperError> {
    let text = fs::read_to_string(toc_path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read the cdrdao TOC {}: {error}", toc_path.display()),
        )
    })?;
    let base = fs::canonicalize(toc_path.parent().unwrap_or_else(|| Path::new(".")))?;
    let mut current_number = 0_u8;
    let mut current_mode: Option<TrackMode> = None;
    let mut current_data_mode = DataTrackMode::Unknown;
    let mut audio_tracks = 0_usize;
    let mut data_tracks = 0_usize;
    let mut starts: Vec<TrackStart> = Vec::new();
    let mut data_start: Option<(u8, u64, DataTrackMode, PathBuf, Option<u64>)> = None;
    let mut data_file = None;

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(mode) = line.strip_prefix("TRACK ") {
            current_number = current_number.saturating_add(1);
            if mode.starts_with("AUDIO") {
                audio_tracks += 1;
                current_mode = Some(TrackMode::Audio);
            } else {
                data_tracks += 1;
                current_mode = Some(TrackMode::Data);
                current_data_mode = if mode.contains("MODE1_RAW") {
                    DataTrackMode::Mode1Raw
                } else if mode.contains("MODE2_RAW") {
                    DataTrackMode::Mode2Raw
                } else if mode.contains("MODE1") {
                    DataTrackMode::Mode1
                } else if mode.contains("MODE2") {
                    DataTrackMode::Mode2
                } else {
                    DataTrackMode::Unknown
                };
            }
            continue;
        }
        let Some((kind, rest)) = split_reference(line) else {
            continue;
        };
        let (name, rest) = quoted_name(rest)?;
        let rest = rest.split("//").next().unwrap_or(rest);
        let name = Path::new(name);
        if name.is_absolute()
            || name
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err(invalid("TOC data reference is not a safe relative path"));
        }
        let path = fs::canonicalize(base.join(name))?;
        if !path.starts_with(&base) {
            return Err(invalid("TOC data reference escapes the work directory"));
        }

        let tokens: Vec<&str> = rest.split_whitespace().collect();
        parse_reference_args(&tokens, kind, SwapPolicy::Allow)?;
        let hashed_offset = tokens
            .iter()
            .find_map(|token| token.strip_prefix('#'))
            .map(|value| {
                value
                    .parse::<u64>()
                    .map_err(|_| invalid("invalid byte offset in TOC"))
            })
            .transpose()?;
        let track_offset = match hashed_offset {
            Some(offset) => Some(offset),
            None => match tokens.first() {
                None | Some(&"0") => Some(0),
                // A non-zero bare value may be a sample/byte position we do
                // not model; do not use it as a boundary.
                Some(_) => None,
            },
        };
        if !starts.iter().any(|start| start.number == current_number) {
            starts.push(TrackStart {
                number: current_number,
                offset: track_offset,
                file: path.clone(),
            });
        }

        if current_mode == Some(TrackMode::Data)
            && kind == ReferenceKind::Data
            && data_start.is_none()
        {
            let data_offset = hashed_offset.unwrap_or(0);
            let length_token = if tokens.first().is_some_and(|token| token.starts_with('#')) {
                tokens.get(1)
            } else {
                tokens.first()
            };
            let explicit_length = match length_token {
                Some(token) => {
                    Some(toc_bytes(token, ReferenceKind::Data)?).filter(|value| *value > 0)
                }
                None => None,
            };
            data_start = Some((
                current_number,
                data_offset,
                current_data_mode,
                path.clone(),
                explicit_length,
            ));
            data_file = Some(path);
        }
    }

    let data_track = match data_start {
        Some((number, start, mode, file, explicit_length)) => {
            let next = starts.iter().find(|track| track.number > number);
            let end = match next {
                None => match explicit_length.and_then(|length| start.checked_add(length)) {
                    Some(end) => TrackEnd::Confirmed(end),
                    None if explicit_length.is_some() => TrackEnd::Unknown,
                    None => TrackEnd::FileEnd,
                },
                Some(next) => match next.offset {
                    Some(next_offset) if next.file == file => {
                        if next_offset <= start {
                            TrackEnd::Unknown
                        } else {
                            match explicit_length {
                                Some(length) if start.checked_add(length) == Some(next_offset) => {
                                    TrackEnd::Confirmed(next_offset)
                                }
                                Some(_) => TrackEnd::Unknown,
                                None => TrackEnd::Confirmed(next_offset),
                            }
                        }
                    }
                    _ => match explicit_length.and_then(|length| start.checked_add(length)) {
                        Some(end) => TrackEnd::Confirmed(end),
                        None => TrackEnd::Unknown,
                    },
                },
            };
            Some(DataTrack::new(number, start, mode).with_end(end))
        }
        None => None,
    };
    let media_type = match (audio_tracks > 0, data_tracks > 0) {
        (true, true) => MediaType::MixedMode,
        (false, true) => MediaType::CdRom,
        (true, false) => MediaType::CdDa,
        (false, false) => MediaType::Unknown,
    };
    Ok(TocAnalysis {
        data_track,
        data_file,
        media_type,
    })
}

fn identify_best_effort(toc_path: &Path, data_path: &Path) -> Identification {
    let analysis = match analyze_toc(toc_path) {
        Ok(analysis) => analysis,
        Err(error) => {
            return unavailable(
                MediaType::Unknown,
                &format!("TOC analysis failed: {}", error.code().as_str()),
            );
        }
    };
    if analysis.data_file.is_none() {
        return unavailable(analysis.media_type, "TOC has no data file");
    }
    let mut image = match FileImage::open(data_path) {
        Ok(image) => image,
        Err(error) => {
            return unavailable(
                analysis.media_type,
                &format!("image open failed: {}", error.code().as_str()),
            );
        }
    };
    identify(
        &mut image,
        analysis.data_track.as_ref(),
        analysis.media_type,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackFormat {
    Audio,
    Mode1Raw,
    Mode2Raw,
}

impl TrackFormat {
    fn from_toc(mode: &str) -> Result<Self, OpenDumperError> {
        let mut parts = mode.split_whitespace();
        let main = parts.next().unwrap_or("");
        if parts.next().is_some() {
            return Err(invalid(
                "TOC subchannel tracks cannot be represented in the MVP CUE contract",
            ));
        }
        match main {
            "AUDIO" => Ok(Self::Audio),
            "MODE1_RAW" => Ok(Self::Mode1Raw),
            "MODE2_RAW" => Ok(Self::Mode2Raw),
            _ => Err(invalid(
                "TOC track mode cannot be represented in the MVP CUE contract",
            )),
        }
    }

    fn from_cue(mode: &str) -> Result<Self, OpenDumperError> {
        match mode {
            "AUDIO" => Ok(Self::Audio),
            "MODE1/2352" => Ok(Self::Mode1Raw),
            "MODE2/2352" => Ok(Self::Mode2Raw),
            _ => Err(invalid(
                "CUE track mode is not supported by the MVP contract",
            )),
        }
    }

    const fn is_audio(self) -> bool {
        matches!(self, Self::Audio)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PregapKind {
    None,
    Generated,
    InFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TocTrackInfo {
    format: TrackFormat,
    start_frame: u64,
    pregap_frames: u64,
    pregap_kind: PregapKind,
}

type CueTrackState = (TrackFormat, Option<u64>, Option<u64>, Option<u64>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CueTrackInfo {
    format: TrackFormat,
    start_frame: u64,
    pregap_frames: u64,
    pregap_kind: PregapKind,
}

struct TocBuilder {
    format: TrackFormat,
    start_frame: Option<u64>,
    pregap_frames: u64,
    pregap_generated: bool,
    pregap_seen: bool,
    ambiguous_pregap: bool,
}

impl TocBuilder {
    const fn new(format: TrackFormat) -> Self {
        Self {
            format,
            start_frame: None,
            pregap_frames: 0,
            pregap_generated: false,
            pregap_seen: false,
            ambiguous_pregap: false,
        }
    }

    fn finish(self) -> Result<TocTrackInfo, OpenDumperError> {
        if self.ambiguous_pregap {
            return Err(invalid(
                "TOC pregap semantics cannot be proven (START without PREGAP/ZERO/SILENCE)",
            ));
        }
        if self.pregap_seen && !self.pregap_generated {
            return Err(invalid("TOC pregap has no proven origin"));
        }
        let start_frame = self
            .start_frame
            .ok_or_else(|| invalid("TOC track has no file start"))?;
        Ok(TocTrackInfo {
            format: self.format,
            start_frame,
            pregap_frames: self.pregap_frames,
            pregap_kind: if self.pregap_frames == 0 {
                PregapKind::None
            } else {
                PregapKind::Generated
            },
        })
    }
}

#[allow(clippy::too_many_lines)] // One linear TOC grammar scan.
fn parse_toc_tracks(path: &Path) -> Result<Vec<TocTrackInfo>, OpenDumperError> {
    let text = fs::read_to_string(path)?;
    let mut tracks = Vec::new();
    let mut current: Option<TocBuilder> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(mode) = line.strip_prefix("TRACK ") {
            if let Some(builder) = current.take() {
                tracks.push(builder.finish()?);
            }
            current = Some(TocBuilder::new(TrackFormat::from_toc(mode)?));
            continue;
        }
        let Some(builder) = current.as_mut() else {
            // Global disc metadata (CD_ROM, CATALOG, CD-TEXT blocks) may
            // precede the first track, as in every cdrdao-generated TOC.
            if is_ignorable_toc(line) {
                continue;
            }
            return Err(invalid("TOC command outside a track"));
        };
        if let Some(value) = line.strip_prefix("START ") {
            let frames = parse_frames(value.trim())?;
            if !builder.pregap_seen {
                builder.ambiguous_pregap = true;
            } else if frames != builder.pregap_frames {
                return Err(invalid("TOC START disagrees with PREGAP/ZERO/SILENCE"));
            }
            continue;
        }
        if let Some(value) = line.strip_prefix("PREGAP ") {
            if builder.pregap_seen {
                return Err(invalid("duplicate TOC PREGAP"));
            }
            builder.pregap_frames = parse_frames(value.trim())?;
            builder.pregap_generated = true;
            builder.pregap_seen = true;
            continue;
        }
        if let Some(value) = line
            .strip_prefix("ZERO ")
            .or_else(|| line.strip_prefix("SILENCE "))
        {
            let value = value.split_whitespace().last().unwrap_or("");
            builder.pregap_frames = builder
                .pregap_frames
                .checked_add(parse_frames(value)?)
                .ok_or_else(|| invalid("TOC pregap overflows"))?;
            builder.pregap_generated = true;
            builder.pregap_seen = true;
            continue;
        }
        if line.starts_with("INDEX ") {
            return Err(invalid(
                "TOC INDEX is not supported by the MVP CUE contract",
            ));
        }
        if let Some((kind, rest)) = split_reference(line) {
            let (name, rest) = quoted_name(rest)?;
            let _ = name;
            let rest = rest.split("//").next().unwrap_or(rest);
            let tokens: Vec<&str> = rest.split_whitespace().collect();
            let args = parse_reference_args(&tokens, kind, SwapPolicy::Reject)?;
            let offset = args.offset.unwrap_or(0);
            if !offset.is_multiple_of(2352) {
                return Err(invalid("TOC file offset is not sector aligned"));
            }
            let mut start_frame = offset / 2352;
            if kind == ReferenceKind::Audio
                && let Some(token) = args.start
            {
                let frames = if token.contains(':') {
                    parse_msf(token)?
                } else {
                    let value = token
                        .parse::<u64>()
                        .map_err(|_| invalid("invalid TOC sample start"))?;
                    if value != 0 {
                        return Err(invalid(
                            "non-zero scalar audio sample starts are not supported",
                        ));
                    }
                    0
                };
                start_frame = start_frame
                    .checked_add(frames)
                    .ok_or_else(|| invalid("TOC track start overflows"))?;
            }
            if builder.start_frame.is_some() {
                return Err(invalid("multiple file references in one TOC track"));
            }
            builder.start_frame = Some(start_frame);
            continue;
        }
        if is_ignorable_toc(line) {
            continue;
        }
        return Err(invalid("unsupported TOC command"));
    }
    if let Some(builder) = current.take() {
        tracks.push(builder.finish()?);
    }
    Ok(tracks)
}

fn is_ignorable_toc(line: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "CD_ROM",
        "CD_DA",
        "CD_I",
        "CATALOG",
        "NO ",
        "COPY",
        "PRE_EMPHASIS",
        "TWO_CHANNEL_AUDIO",
        "FOUR_CHANNEL_AUDIO",
        "ISRC",
        "CD_TEXT",
        "LANGUAGE",
        "TITLE",
        "PERFORMER",
        "SONGWRITER",
        "MESSAGE",
        "ARRANGER",
        "DISC_ID",
        "{",
        "}",
    ];
    PREFIXES.iter().any(|prefix| line.starts_with(prefix))
}

fn parse_frames(token: &str) -> Result<u64, OpenDumperError> {
    if token.contains(':') {
        parse_msf(token)
    } else {
        token
            .parse::<u64>()
            .map_err(|_| invalid("invalid TOC frame value"))
    }
}

#[allow(clippy::too_many_lines)] // One linear CUE grammar scan.
fn parse_cue_tracks(
    path: &Path,
    expected_data: &Path,
    data_size: u64,
) -> Result<Vec<CueTrackInfo>, OpenDumperError> {
    let text = fs::read_to_string(path)?;
    let base = fs::canonicalize(path.parent().unwrap_or_else(|| Path::new(".")))?;
    let expected_data = fs::canonicalize(expected_data)?;
    let mut tracks = Vec::new();
    let mut current: Option<CueTrackState> = None;
    let mut files = 0_usize;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("REM ") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("FILE ") {
            if current.is_some() || !tracks.is_empty() || files != 0 {
                return Err(invalid("CUE FILE must appear once before any track"));
            }
            let (name, rest) = quoted_name(rest)?;
            let mut parts = rest.split_whitespace();
            if parts.next() != Some("BINARY") || parts.next().is_some() {
                return Err(invalid("CUE file type must be exactly BINARY"));
            }
            let name = Path::new(name);
            if name.is_absolute()
                || name
                    .components()
                    .any(|component| matches!(component, std::path::Component::ParentDir))
            {
                return Err(invalid("CUE file reference is not a safe relative path"));
            }
            let path = fs::canonicalize(base.join(name))?;
            if !path.starts_with(&base) || path != expected_data {
                return Err(invalid("CUE references an unexpected data file"));
            }
            files += 1;
            continue;
        }
        if let Some(rest) = line.strip_prefix("TRACK ") {
            if let Some((format, index00, index01, pregap)) = current.take() {
                tracks.push(finish_cue_track(format, index00, index01, pregap)?);
            }
            let mut parts = rest.split_whitespace();
            let number = parts
                .next()
                .ok_or_else(|| invalid("CUE track number is missing"))?
                .parse::<u8>()
                .map_err(|_| invalid("CUE track number is not a valid number"))?;
            let expected =
                u8::try_from(tracks.len() + 1).map_err(|_| invalid("too many CUE tracks"))?;
            if number != expected {
                return Err(invalid("CUE track numbers must be consecutive from 1"));
            }
            let mode = parts
                .next()
                .ok_or_else(|| invalid("CUE track mode is missing"))?;
            if parts.next().is_some() {
                return Err(invalid("unsupported extra CUE track tokens"));
            }
            current = Some((TrackFormat::from_cue(mode)?, None, None, None));
            continue;
        }
        let Some((_format, index00, index01, pregap)) = current.as_mut() else {
            if is_ignorable_cue(line) {
                continue;
            }
            return Err(invalid("CUE statement outside a track"));
        };
        if let Some(value) = line.strip_prefix("INDEX 00 ") {
            if index00.is_some() {
                return Err(invalid("duplicate CUE INDEX 00"));
            }
            *index00 = Some(parse_msf(value.trim())?);
        } else if let Some(value) = line.strip_prefix("INDEX 01 ") {
            if index01.is_some() {
                return Err(invalid("duplicate CUE INDEX 01"));
            }
            *index01 = Some(parse_msf(value.trim())?);
        } else if line.starts_with("INDEX ") {
            return Err(invalid("CUE INDEX 02 or later is not supported"));
        } else if let Some(value) = line.strip_prefix("PREGAP ") {
            if pregap.is_some() {
                return Err(invalid("duplicate CUE PREGAP"));
            }
            *pregap = Some(parse_msf(value.trim())?);
        } else if line.starts_with("POSTGAP ") {
            return Err(invalid("POSTGAP is not supported by the MVP contract"));
        } else if !is_ignorable_cue(line) {
            return Err(invalid("unsupported CUE command"));
        }
    }
    if let Some((format, index00, index01, pregap)) = current.take() {
        tracks.push(finish_cue_track(format, index00, index01, pregap)?);
    }
    if files != 1 {
        return Err(invalid("CUE must reference exactly one BINARY file"));
    }
    if tracks.is_empty() {
        return Err(invalid("CUE contains no tracks"));
    }
    let mut previous = None;
    for track in &tracks {
        let end = track
            .start_frame
            .checked_mul(2352)
            .ok_or_else(|| invalid("CUE track position overflows"))?;
        if end >= data_size {
            return Err(invalid(
                "CUE track starts at or past the end of the data file",
            ));
        }
        if let Some(previous) = previous
            && track.start_frame <= previous
        {
            return Err(invalid("CUE track starts must be strictly increasing"));
        }
        previous = Some(track.start_frame);
    }
    Ok(tracks)
}

fn is_ignorable_cue(line: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "TITLE ",
        "PERFORMER ",
        "SONGWRITER ",
        "CATALOG ",
        "ISRC ",
        "FLAGS ",
        "CDTEXTFILE ",
    ];
    PREFIXES.iter().any(|prefix| line.starts_with(prefix))
}

fn finish_cue_track(
    format: TrackFormat,
    index00: Option<u64>,
    index01: Option<u64>,
    pregap: Option<u64>,
) -> Result<CueTrackInfo, OpenDumperError> {
    let start_frame = index01.ok_or_else(|| invalid("CUE track has no INDEX 01"))?;
    if pregap.is_some() && index00.is_some() {
        return Err(invalid("CUE track has both PREGAP and INDEX 00"));
    }
    if let Some(index00) = index00 {
        if index00 >= start_frame {
            return Err(invalid("CUE INDEX 00 must be before INDEX 01"));
        }
        return Ok(CueTrackInfo {
            format,
            start_frame,
            pregap_frames: start_frame - index00,
            pregap_kind: PregapKind::InFile,
        });
    }
    if let Some(pregap) = pregap {
        return Ok(CueTrackInfo {
            format,
            start_frame,
            pregap_frames: pregap,
            pregap_kind: PregapKind::Generated,
        });
    }
    Ok(CueTrackInfo {
        format,
        start_frame,
        pregap_frames: 0,
        pregap_kind: PregapKind::None,
    })
}

fn validate_cue(
    toc_path: &Path,
    cue_path: &Path,
    expected_data: &Path,
) -> Result<(), OpenDumperError> {
    let data_size = fs::metadata(expected_data)?.len();
    let toc = parse_toc_tracks(toc_path)?;
    let cue = parse_cue_tracks(cue_path, expected_data, data_size)?;
    if toc.len() != cue.len() {
        return Err(invalid("TOC and CUE have different track counts"));
    }
    for (index, (toc, cue)) in toc.iter().zip(cue.iter()).enumerate() {
        let number = index + 1;
        if toc.format != cue.format {
            return Err(invalid(&format!("TOC/CUE track {number} mode differs")));
        }
        if toc.start_frame != cue.start_frame {
            return Err(invalid(&format!("TOC/CUE track {number} start differs")));
        }
        if toc.pregap_frames != cue.pregap_frames || toc.pregap_kind != cue.pregap_kind {
            return Err(invalid(&format!(
                "TOC/CUE track {number} pregap differs (frames or kind)"
            )));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AudioRange {
    start: u64,
    length: u64,
}

impl AudioRange {
    fn end(self) -> Result<u64, OpenDumperError> {
        self.start
            .checked_add(self.length)
            .ok_or_else(|| invalid("audio range overflows"))
    }
}

/// Validate ranges before they are used to read or write an image.
///
/// This is repeated at the swap/verify boundary so a direct caller cannot
/// bypass the checks done while the ranges are derived from the TOC.
fn validate_audio_ranges(size: u64, ranges: &[AudioRange]) -> Result<(), OpenDumperError> {
    let mut position = 0_u64;
    for range in ranges {
        if range.length == 0 {
            return Err(invalid("audio range is empty"));
        }
        if !range.start.is_multiple_of(2) || !range.length.is_multiple_of(2) {
            return Err(invalid("audio range is not 16-bit sample aligned"));
        }
        if range.start < position {
            return Err(invalid("audio ranges overlap or are not sorted"));
        }
        let end = range.end()?;
        if end > size {
            return Err(invalid("audio range extends past the data file"));
        }
        position = end;
    }
    Ok(())
}

#[allow(clippy::too_many_lines)] // One linear TOC scan with per-track state.
fn audio_ranges(toc_path: &Path, data_path: &Path) -> Result<Vec<AudioRange>, OpenDumperError> {
    let text = fs::read_to_string(toc_path)?;
    let base = fs::canonicalize(toc_path.parent().unwrap_or_else(|| Path::new(".")))?;
    let data_file = fs::canonicalize(data_path)?;
    if !data_file.starts_with(&base) {
        return Err(invalid("data file is outside the TOC directory"));
    }
    let data_size = fs::metadata(&data_file)?.len();
    let mut tracks: Vec<(u8, Option<u64>, Option<PathBuf>)> = Vec::new();
    let mut current: Option<(usize, Option<u64>, Option<u64>)> = None;
    let mut pending: Vec<(usize, Option<u64>, Option<u64>)> = Vec::new();
    let mut in_audio = false;
    let mut number = 0_u8;
    let mut ranges = Vec::new();

    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(mode) = line.strip_prefix("TRACK ") {
            number = number
                .checked_add(1)
                .ok_or_else(|| invalid("too many TOC tracks"))?;
            tracks.push((number, None, None));
            if let Some(item) = current.take() {
                pending.push(item);
            }
            in_audio = TrackFormat::from_toc(mode)?.is_audio();
            if in_audio {
                current = Some((tracks.len() - 1, None, None));
            }
            continue;
        }
        if !in_audio {
            if let Some((_kind, rest)) = split_reference(line) {
                let (name, rest) = quoted_name(rest)?;
                let name = Path::new(name);
                let safe = !name.is_absolute()
                    && !name
                        .components()
                        .any(|component| matches!(component, std::path::Component::ParentDir));
                if safe && let Ok(file) = fs::canonicalize(base.join(name)) {
                    let rest = rest.split("//").next().unwrap_or(rest);
                    let tokens: Vec<&str> = rest.split_whitespace().collect();
                    let args =
                        parse_reference_args(&tokens, ReferenceKind::Data, SwapPolicy::Reject)?;
                    let offset = args.offset.unwrap_or(0);
                    if !offset.is_multiple_of(2352) {
                        return Err(invalid("TOC file offset is not sector aligned"));
                    }
                    if let Some(track) = tracks.last_mut()
                        && track.1.is_none()
                    {
                        track.1 = Some(offset / 2352 * 2352);
                        track.2 = Some(file);
                    }
                }
            }
            continue;
        }
        if line.starts_with("INDEX ") {
            return Err(invalid("TOC INDEX in an audio track is not supported"));
        }
        if line.starts_with("START ")
            || line.starts_with("PREGAP ")
            || line.starts_with("ZERO ")
            || line.starts_with("SILENCE ")
        {
            // Generated pregap, not part of the audio file range.
            continue;
        }
        let Some((kind, rest)) = split_reference(line) else {
            if is_ignorable_toc(line) {
                continue;
            }
            return Err(invalid("unsupported TOC command in audio track"));
        };
        if kind == ReferenceKind::Data {
            return Err(invalid("data reference inside an audio track"));
        }
        let (name, rest) = quoted_name(rest)?;
        let name = Path::new(name);
        if name.is_absolute()
            || name
                .components()
                .any(|component| matches!(component, std::path::Component::ParentDir))
        {
            return Err(invalid("TOC audio reference is not a safe relative path"));
        }
        let file = fs::canonicalize(base.join(name))?;
        if !file.starts_with(&base) {
            return Err(invalid("TOC audio reference escapes the work directory"));
        }
        if file != data_file {
            return Err(invalid("TOC audio reference does not match the data file"));
        }
        let rest = rest.split("//").next().unwrap_or(rest);
        let tokens: Vec<&str> = rest.split_whitespace().collect();
        let args = parse_reference_args(&tokens, ReferenceKind::Audio, SwapPolicy::Reject)?;
        let offset = args.offset.unwrap_or(0);
        if !offset.is_multiple_of(2352) {
            return Err(invalid("TOC audio offset is not sector aligned"));
        }
        let start_token = args.start.unwrap_or("0");
        let start_frames = if start_token == "0" {
            0
        } else if start_token.contains(':') {
            parse_msf(start_token)?
        } else {
            return Err(invalid(
                "non-zero scalar audio sample starts are not supported",
            ));
        };
        let length = match args.length {
            Some(token) if token.contains(':') => Some(
                parse_msf(token)?
                    .checked_mul(2352)
                    .ok_or_else(|| invalid("audio length overflows"))?,
            ),
            Some(_) => return Err(invalid("scalar audio lengths are not supported")),
            None => None,
        };
        let start = (offset / 2352)
            .checked_add(start_frames)
            .and_then(|frames| frames.checked_mul(2352))
            .ok_or_else(|| invalid("audio range overflows"))?;
        let (_, track_start, track_file) = tracks
            .get_mut(current.as_ref().map_or(usize::MAX, |(index, _, _)| *index))
            .ok_or_else(|| invalid("audio reference without a track"))?;
        if track_start.is_some() {
            return Err(invalid("multiple audio file references in one track"));
        }
        *track_start = Some(start);
        *track_file = Some(file);
        if let Some((_, current_start, current_length)) = current.as_mut() {
            *current_start = Some(start);
            *current_length = length;
        }
    }
    if let Some(item) = current.take() {
        pending.push(item);
    }
    for (index, start, length) in pending {
        finish_audio_range(index, start, length, &tracks, data_size, &mut ranges)?;
    }
    Ok(ranges)
}

fn finish_audio_range(
    index: usize,
    start: Option<u64>,
    length: Option<u64>,
    tracks: &[(u8, Option<u64>, Option<PathBuf>)],
    data_size: u64,
    ranges: &mut Vec<AudioRange>,
) -> Result<(), OpenDumperError> {
    let Some(start) = start else {
        // Silence/zero-only audio track: no file data to swap.
        return Ok(());
    };
    if start >= data_size {
        return Err(invalid(
            "audio track starts at or past the end of the data file",
        ));
    }
    let track_end = match tracks.get(index + 1) {
        Some((_, Some(next_start), Some(next_file))) => {
            let Some((_, _, Some(track_file))) = tracks.get(index) else {
                return Err(invalid("audio track file is unknown"));
            };
            if next_file != track_file {
                None
            } else if *next_start > start {
                Some(*next_start)
            } else {
                None
            }
        }
        Some(_) => None,
        None => Some(data_size),
    };
    let Some(track_end) = track_end else {
        return Err(invalid("audio track end is unknown; refusing to convert"));
    };
    let length = match length {
        Some(length) => length,
        None => track_end
            .checked_sub(start)
            .ok_or_else(|| invalid("audio track ends before it starts"))?,
    };
    let end = start
        .checked_add(length)
        .ok_or_else(|| invalid("audio range overflows"))?;
    if end != track_end {
        return Err(invalid(
            "audio range does not match the proven track boundary",
        ));
    }
    if end > data_size {
        return Err(invalid("audio range extends past the data file"));
    }
    push_audio_range(ranges, Some(start), Some(length))
}

fn push_audio_range(
    ranges: &mut Vec<AudioRange>,
    start: Option<u64>,
    length: Option<u64>,
) -> Result<(), OpenDumperError> {
    let start = start.ok_or_else(|| invalid("audio track start is unknown"))?;
    let length = length.ok_or_else(|| invalid("audio track length is unknown"))?;
    if !start.is_multiple_of(2) || !length.is_multiple_of(2) {
        return Err(invalid("audio range is not 16-bit sample aligned"));
    }
    if length == 0 {
        return Err(invalid("audio track is empty"));
    }
    start
        .checked_add(length)
        .ok_or_else(|| invalid("audio range overflows"))?;
    if let Some(previous) = ranges.last() {
        let previous_end = previous.end()?;
        if start < previous_end {
            return Err(invalid("audio track ranges overlap"));
        }
    }
    ranges.push(AudioRange { start, length });
    Ok(())
}

fn swap_audio_ranges(
    source: &Path,
    destination: &Path,
    ranges: &[AudioRange],
) -> Result<(), OpenDumperError> {
    let size = fs::metadata(source)?.len();
    validate_audio_ranges(size, ranges)?;
    let mut input = File::open(source)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)?;
    let mut position = 0_u64;
    for range in ranges {
        let gap = range
            .start
            .checked_sub(position)
            .ok_or_else(|| invalid("audio ranges overlap or are not sorted"))?;
        copy_exact(&mut input, &mut output, gap)?;
        swap_exact(&mut input, &mut output, range.length)?;
        position = range.end()?;
    }
    copy_exact(&mut input, &mut output, size - position)?;
    output.sync_all()?;
    Ok(())
}

fn copy_exact(input: &mut File, output: &mut File, bytes: u64) -> Result<(), OpenDumperError> {
    let copied = std::io::copy(&mut input.take(bytes), output)?;
    if copied != bytes {
        return Err(invalid("short copy while processing the data file"));
    }
    Ok(())
}

fn swap_exact(input: &mut File, output: &mut File, mut bytes: u64) -> Result<(), OpenDumperError> {
    let mut buffer = vec![0_u8; 64 * 1024];
    while bytes > 0 {
        let want = usize::try_from(bytes.min(buffer.len() as u64)).unwrap_or(buffer.len());
        let want = if want.is_multiple_of(2) {
            want
        } else {
            want - 1
        };
        if want == 0 {
            return Err(invalid("audio range has an odd byte count"));
        }
        input.read_exact(&mut buffer[..want])?;
        let mut index = 0;
        while index + 1 < want {
            buffer.swap(index, index + 1);
            index += 2;
        }
        output.write_all(&buffer[..want])?;
        bytes -= u64::try_from(want).unwrap_or(u64::MAX);
    }
    Ok(())
}

fn verify_swapped(
    source: &Path,
    swapped: &Path,
    ranges: &[AudioRange],
) -> Result<(), OpenDumperError> {
    if fs::metadata(source)?.len() != fs::metadata(swapped)?.len() {
        return Err(invalid("converted data size differs from the source"));
    }
    let mut original = File::open(source)?;
    let mut converted = File::open(swapped)?;
    let size = fs::metadata(source)?.len();
    validate_audio_ranges(size, ranges)?;
    let mut position = 0_u64;
    for range in ranges {
        let gap = range
            .start
            .checked_sub(position)
            .ok_or_else(|| invalid("audio ranges overlap or are not sorted"))?;
        compare_direct(&mut original, &mut converted, gap)?;
        compare_swapped(&mut original, &mut converted, range.length)?;
        position = range.end()?;
    }
    compare_direct(&mut original, &mut converted, size - position)?;
    Ok(())
}

fn compare_direct(
    left: &mut File,
    right: &mut File,
    mut bytes: u64,
) -> Result<(), OpenDumperError> {
    let mut a = vec![0_u8; 64 * 1024];
    let mut b = vec![0_u8; 64 * 1024];
    while bytes > 0 {
        let want = usize::try_from(bytes.min(a.len() as u64)).unwrap_or(a.len());
        left.read_exact(&mut a[..want])?;
        right.read_exact(&mut b[..want])?;
        if a[..want] != b[..want] {
            return Err(invalid("non-audio data changed during CUE/BIN conversion"));
        }
        bytes -= u64::try_from(want).unwrap_or(u64::MAX);
    }
    Ok(())
}

fn compare_swapped(
    left: &mut File,
    right: &mut File,
    mut bytes: u64,
) -> Result<(), OpenDumperError> {
    let mut a = vec![0_u8; 64 * 1024];
    let mut b = vec![0_u8; 64 * 1024];
    while bytes > 0 {
        let want = usize::try_from(bytes.min(a.len() as u64)).unwrap_or(a.len());
        let want = if want.is_multiple_of(2) {
            want
        } else {
            want - 1
        };
        if want == 0 {
            return Err(invalid("audio range has an odd byte count"));
        }
        left.read_exact(&mut a[..want])?;
        right.read_exact(&mut b[..want])?;
        let mut index = 0;
        while index + 1 < want {
            a.swap(index, index + 1);
            index += 2;
        }
        if a[..want] != b[..want] {
            return Err(invalid("audio samples changed during CUE/BIN conversion"));
        }
        bytes -= u64::try_from(want).unwrap_or(u64::MAX);
    }
    Ok(())
}

fn verify_final_layout(directory: &Path) -> Result<(), OpenDumperError> {
    let mut names: Vec<String> = fs::read_dir(directory)?
        .map(|entry| entry.map(|entry| entry.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()?;
    names.sort();
    if names != ["disc.bin", "disc.cue"] {
        return Err(invalid(
            "final CUE artifact must contain exactly disc.bin and disc.cue",
        ));
    }
    let bin = directory.join("disc.bin");
    let metadata = fs::symlink_metadata(&bin)?;
    if !metadata.file_type().is_file() {
        return Err(invalid("final CUE artifact BIN is not a regular file"));
    }
    if metadata.len() == 0 {
        return Err(invalid("final CUE artifact BIN is empty"));
    }
    // The CUE is committed next to the BIN, not in the work directory where it
    // was generated. Re-check that it names exactly disc.bin and resolves to it
    // in the final layout, so a reference that only worked through a work-dir
    // symlink cannot be committed.
    let cue = directory.join("disc.cue");
    let text = fs::read_to_string(&cue)?;
    let mut files = 0_usize;
    for line in text.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("FILE ") else {
            continue;
        };
        files += 1;
        let (name, rest) = quoted_name(rest)?;
        if Path::new(name) != Path::new("disc.bin") {
            return Err(invalid("final CUE must reference disc.bin"));
        }
        let mut parts = rest.split_whitespace();
        if parts.next() != Some("BINARY") || parts.next().is_some() {
            return Err(invalid("final CUE file type must be exactly BINARY"));
        }
    }
    if files != 1 {
        return Err(invalid("final CUE must reference exactly one file"));
    }
    parse_cue_tracks(&cue, &bin, metadata.len())?;
    Ok(())
}

/// Analyze a CUE/BIN pair for identification.
///
/// # Errors
///
/// Returns an error for an unreadable CUE, an unsafe file reference, or an
/// unsupported CUE structure.
pub fn analyze_cue(cue_path: &Path) -> Result<TocAnalysis, OpenDumperError> {
    let text = fs::read_to_string(cue_path)?;
    let base = fs::canonicalize(cue_path.parent().unwrap_or_else(|| Path::new(".")))?;
    let mut data_file = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("FILE ") {
            let (name, _) = quoted_name(rest)?;
            let name = Path::new(name);
            if name.is_absolute()
                || name
                    .components()
                    .any(|component| matches!(component, std::path::Component::ParentDir))
            {
                return Err(invalid("CUE file reference is not a safe relative path"));
            }
            let path = fs::canonicalize(base.join(name))?;
            if !path.starts_with(&base) {
                return Err(invalid("CUE file reference escapes its directory"));
            }
            data_file = Some(path);
            break;
        }
    }
    let data_file = data_file.ok_or_else(|| invalid("CUE has no BINARY file"))?;
    let size = fs::metadata(&data_file)?.len();
    let tracks = parse_cue_tracks(cue_path, &data_file, size)?;
    let mut audio_tracks = 0_usize;
    let mut data_tracks = 0_usize;
    let mut data_track = None;
    for (index, track) in tracks.iter().enumerate() {
        if track.format == TrackFormat::Audio {
            audio_tracks += 1;
            continue;
        }
        data_tracks += 1;
        if data_track.is_some() {
            continue;
        }
        let start = track
            .start_frame
            .checked_mul(2352)
            .ok_or_else(|| invalid("CUE track offset overflows"))?;
        let end = match tracks.get(index + 1) {
            Some(next) => {
                let next = next
                    .start_frame
                    .checked_mul(2352)
                    .ok_or_else(|| invalid("CUE track offset overflows"))?;
                if next > start {
                    TrackEnd::Confirmed(next)
                } else {
                    TrackEnd::Unknown
                }
            }
            None => TrackEnd::FileEnd,
        };
        let mode = match track.format {
            TrackFormat::Mode1Raw => DataTrackMode::Mode1Raw,
            TrackFormat::Mode2Raw => DataTrackMode::Mode2Raw,
            TrackFormat::Audio => continue,
        };
        let number = u8::try_from(index + 1).map_err(|_| invalid("too many tracks"))?;
        data_track = Some(DataTrack::new(number, start, mode).with_end(end));
    }
    let media_type = match (audio_tracks > 0, data_tracks > 0) {
        (true, true) => MediaType::MixedMode,
        (false, true) => MediaType::CdRom,
        (true, false) => MediaType::CdDa,
        (false, false) => MediaType::Unknown,
    };
    Ok(TocAnalysis {
        data_track,
        data_file: Some(data_file),
        media_type,
    })
}

fn validate_artifact(
    toc_path: &Path,
    expected_data: &Path,
) -> Result<(usize, u64, PathBuf), OpenDumperError> {
    let text = fs::read_to_string(toc_path).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot read the cdrdao TOC {}: {error}", toc_path.display()),
        )
    })?;
    let base = fs::canonicalize(toc_path.parent().unwrap_or_else(|| Path::new(".")))?;
    let expected_data = fs::canonicalize(expected_data)?;
    let file_size = fs::metadata(&expected_data)?.len();

    let mut track_count = 0_usize;
    let mut file_references = 0_usize;
    let mut current: Option<TrackState> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if let Some(mode) = line.strip_prefix("TRACK ") {
            if let Some(track) = current.take() {
                finish_track(&track)?;
            }
            let mode = if mode.starts_with("AUDIO") {
                TrackMode::Audio
            } else if mode.starts_with("MODE") {
                TrackMode::Data
            } else {
                return Err(invalid("unsupported TRACK mode in TOC"));
            };
            current = Some(TrackState {
                mode,
                sources: 0,
                data_sources: 0,
            });
            track_count += 1;
            continue;
        }
        if line.starts_with("ZERO ") || line.starts_with("SILENCE ") {
            let track = current
                .as_mut()
                .ok_or_else(|| invalid("TOC data statement outside a track"))?;
            track.sources += 1;
            if line.starts_with("ZERO ") {
                track.data_sources += 1;
            }
            continue;
        }
        if let Some((kind, rest)) = split_reference(line) {
            let track = current
                .as_mut()
                .ok_or_else(|| invalid("TOC data reference outside a track"))?;
            track.sources += 1;
            if kind == ReferenceKind::Data {
                track.data_sources += 1;
            }
            validate_reference(kind, rest, &base, &expected_data, file_size)?;
            file_references += 1;
        }
    }
    if let Some(track) = current.take() {
        finish_track(&track)?;
    }
    if track_count == 0 {
        return Err(invalid("TOC contains no tracks"));
    }
    if file_references == 0 {
        return Err(invalid("TOC has no real data file reference"));
    }
    if file_size == 0 {
        return Err(invalid("TOC data file is empty"));
    }
    // We always ask cdrdao for raw sectors.
    if !file_size.is_multiple_of(2352) {
        return Err(invalid("raw data size is not 2352-byte aligned"));
    }
    let minimum = u64::try_from(track_count)
        .unwrap_or(u64::MAX)
        .saturating_mul(2352);
    if file_size < minimum {
        return Err(invalid("data is too small for the number of tracks"));
    }
    Ok((track_count, file_size, expected_data))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrackMode {
    Audio,
    Data,
}

struct TrackState {
    mode: TrackMode,
    sources: usize,
    data_sources: usize,
}

fn finish_track(track: &TrackState) -> Result<(), OpenDumperError> {
    if track.sources == 0 {
        return Err(invalid("TOC track has no data source"));
    }
    if track.mode == TrackMode::Data && track.data_sources == 0 {
        return Err(invalid("TOC data track has no data reference"));
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReferenceKind {
    Data,
    Audio,
}

fn split_reference(line: &str) -> Option<(ReferenceKind, &str)> {
    if let Some(rest) = line.strip_prefix("DATAFILE ") {
        return Some((ReferenceKind::Data, rest));
    }
    if let Some(rest) = line.strip_prefix("FILE ") {
        return Some((ReferenceKind::Audio, rest));
    }
    if let Some(rest) = line.strip_prefix("AUDIOFILE ") {
        return Some((ReferenceKind::Audio, rest));
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TocReferenceArgs<'a> {
    offset: Option<u64>,
    start: Option<&'a str>,
    length: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SwapPolicy {
    Allow,
    Reject,
}

/// Parse the arguments after a TOC file name with one grammar for every
/// caller: `[SWAP] [#offset] [start] [length]`.
///
/// `DATAFILE` takes at most one value (a length in bytes or MSF); audio
/// references take at most a start and a length. Duplicate offsets, offsets
/// after a value, extra values and unknown tokens are rejected instead of
/// being silently ignored by one parser and rejected by another.
fn parse_reference_args<'a>(
    tokens: &[&'a str],
    kind: ReferenceKind,
    swap: SwapPolicy,
) -> Result<TocReferenceArgs<'a>, OpenDumperError> {
    let mut index = 0;
    if tokens.first() == Some(&"SWAP") {
        if swap == SwapPolicy::Reject {
            return Err(invalid("TOC SWAP is not supported"));
        }
        index = 1;
    }
    let offset = match tokens.get(index).and_then(|token| token.strip_prefix('#')) {
        Some(value) => {
            index += 1;
            Some(
                value
                    .parse::<u64>()
                    .map_err(|_| invalid("invalid byte offset in TOC"))?,
            )
        }
        None => None,
    };
    let mut values = Vec::new();
    for token in &tokens[index..] {
        if token.starts_with('#') {
            return Err(invalid(
                "TOC byte offset must appear once before start and length",
            ));
        }
        if !token
            .chars()
            .all(|character| character.is_ascii_digit() || character == ':')
        {
            return Err(invalid("unsupported TOC file reference token"));
        }
        values.push(*token);
    }
    let limit = match kind {
        ReferenceKind::Data => 1,
        ReferenceKind::Audio => 2,
    };
    if values.len() > limit {
        return Err(invalid("too many values in TOC file reference"));
    }
    let (start, length) = match kind {
        ReferenceKind::Data => (None, values.first().copied()),
        ReferenceKind::Audio => (values.first().copied(), values.get(1).copied()),
    };
    Ok(TocReferenceArgs {
        offset,
        start,
        length,
    })
}

fn validate_reference(
    kind: ReferenceKind,
    rest: &str,
    base: &Path,
    expected_data: &Path,
    file_size: u64,
) -> Result<(), OpenDumperError> {
    let (name, rest) = quoted_name(rest)?;
    // cdrdao appends "// length in bytes: ..." comments to some references.
    let rest = rest.split("//").next().unwrap_or(rest);
    let name = Path::new(name);
    if name.is_absolute() {
        return Err(invalid("TOC data reference must be relative"));
    }
    if name
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(invalid("TOC data reference must not contain '..'"));
    }
    let path = fs::canonicalize(base.join(name))?;
    if !path.starts_with(base) {
        return Err(invalid("TOC data reference escapes the work directory"));
    }
    if path != expected_data {
        return Err(invalid("TOC references an unexpected data file"));
    }

    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let args = parse_reference_args(&tokens, kind, SwapPolicy::Allow)?;
    let end = match kind {
        ReferenceKind::Data => {
            let length = match args.length {
                Some(token) => toc_bytes(token, kind)?,
                None => file_size,
            };
            args.offset
                .unwrap_or(0)
                .checked_add(length)
                .ok_or_else(|| invalid("TOC data range overflows"))?
        }
        ReferenceKind::Audio => {
            let start = match args.start {
                Some(token) => toc_bytes(token, kind)?,
                None => 0,
            };
            let length = match args.length {
                Some(token) => Some(toc_bytes(token, kind)?),
                None => None,
            };
            args.offset
                .unwrap_or(0)
                .checked_add(start)
                .and_then(|value| value.checked_add(length.unwrap_or(file_size)))
                .ok_or_else(|| invalid("TOC audio range overflows"))?
        }
    };
    if end > file_size {
        return Err(invalid(
            "TOC reference extends past the end of the data file",
        ));
    }
    Ok(())
}

fn quoted_name(rest: &str) -> Result<(&str, &str), OpenDumperError> {
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix('"') else {
        return Err(invalid("TOC data reference is not quoted"));
    };
    let Some(end) = rest.find('"') else {
        return Err(invalid("TOC data reference is not terminated"));
    };
    Ok((&rest[..end], &rest[end + 1..]))
}

fn toc_bytes(token: &str, kind: ReferenceKind) -> Result<u64, OpenDumperError> {
    if token.contains(':') {
        let frames = parse_msf(token)?;
        return frames
            .checked_mul(2352)
            .ok_or_else(|| invalid("TOC MSF length overflows"));
    }
    let value = token
        .parse::<u64>()
        .map_err(|_| invalid("invalid TOC length"))?;
    match (kind, value) {
        (_, 0) => Ok(0),
        // DATAFILE scalar lengths are bytes. FILE scalar values are audio
        // samples and are not modelled; refuse rather than guess.
        (ReferenceKind::Data, bytes) => Ok(bytes),
        (ReferenceKind::Audio, _) => Err(invalid(
            "unsupported scalar audio sample value in TOC; only MSF or 0 is handled",
        )),
    }
}

fn parse_msf(value: &str) -> Result<u64, OpenDumperError> {
    let mut parts = value.split(':');
    let minutes = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .ok_or_else(|| invalid("invalid MSF value in TOC"))?;
    let seconds = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .ok_or_else(|| invalid("invalid MSF value in TOC"))?;
    let frames = parts
        .next()
        .and_then(|part| part.parse::<u64>().ok())
        .ok_or_else(|| invalid("invalid MSF value in TOC"))?;
    if parts.next().is_some() || seconds >= 60 || frames >= 75 {
        return Err(invalid("invalid MSF value in TOC"));
    }
    minutes
        .checked_mul(60)
        .and_then(|value| value.checked_add(seconds))
        .and_then(|value| value.checked_mul(75))
        .and_then(|value| value.checked_add(frames))
        .ok_or_else(|| invalid("MSF value overflows"))
}

fn sha256(path: &Path) -> Result<String, OpenDumperError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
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

fn tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("...{}", &text[start..])
}

fn invalid(message: &str) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::InvalidArgument, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendumper_app::{DumpOptions, Platform};
    use std::os::unix::fs::PermissionsExt;
    use std::sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
    };

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "opd-cdrdao-test-{}-{name}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("scratch");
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

    struct Fixtures {
        success: PathBuf,
        failure: PathBuf,
        empty: PathBuf,
        missing_data: PathBuf,
        args: PathBuf,
        absolute_data: PathBuf,
        misaligned: PathBuf,
        multi_reference: PathBuf,
        absolute_file: PathBuf,
        parent_dir: PathBuf,
        different_bin: PathBuf,
        past_end: PathBuf,
        overflow: PathBuf,
        no_data_ref: PathBuf,
        valid_mixed: PathBuf,
        bad_version: PathBuf,
        toc2cue_ok: PathBuf,
        toc2cue_fail: PathBuf,
        toc2cue_mismatch: PathBuf,
        toc2cue_corrupt: PathBuf,
        toc2cue_toc_corrupt: PathBuf,
        toc2cue_audio: PathBuf,
        audio_toc: PathBuf,
        zero_only: PathBuf,
        silence_only: PathBuf,
        mixed_refs: PathBuf,
    }

    /// Create all fake executables once, before any test can spawn them.
    /// Writing an executable while another thread forks can cause ETXTBSY.
    #[allow(clippy::too_many_lines)] // One place that writes all fake executables before any spawn.
    fn fixtures() -> &'static Fixtures {
        static FIXTURES: OnceLock<Fixtures> = OnceLock::new();
        FIXTURES.get_or_init(|| {
            let dir =
                std::env::temp_dir().join(format!("opd-cdrdao-fixtures-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("fixtures dir");
            let version = r#"if [ "$1" = "read-cd" ] && [ "$2" = "-h" ]; then
  echo "Cdrdao version 1.2.3 - (C) test" >&2
  exit 1
fi
"#;
            let success = format!(
                "{version}{}",
                r#"data=""
toc=""
prev=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  prev="$a"
  toc="$a"
done
dd if=/dev/zero of="$data" bs=2352 count=1 2>/dev/null
{
  echo "TRACK MODE1_RAW"
  echo "DATAFILE \"$(basename "$data")\" 0"
} > "$toc"
exit 0"#
            );
            let failure = format!("{version}echo \"simulated cdrdao failure\" >&2\nexit 1");
            let empty = format!("{version}exit 0");
            let missing_data = format!(
                "{version}{}",
                r#"data=""; toc=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  prev="$a"; toc="$a"
done
dd if=/dev/zero of="$data" bs=2352 count=1 2>/dev/null
printf 'TRACK MODE1_RAW\nDATAFILE "missing.bin" 0\n' > "$toc"
exit 0"#
            );
            let multi_reference = format!(
                "{version}{}",
                r#"data=""; toc=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  prev="$a"; toc="$a"
done
dd if=/dev/zero of="$data" bs=2352 count=2 2>/dev/null
{
  echo "TRACK AUDIO"
  echo "FILE \"$(basename "$data")\" 0 00:00:01"
  echo "TRACK MODE1_RAW"
  echo "DATAFILE \"$(basename "$data")\" #2352 00:00:01"
} > "$toc"
exit 0"#
            );
            let ref_fixture = |toc_body: &str, extra: &str| {
                let body = format!(
                    r#"toc=""
for a in "$@"; do toc="$a"; done
dd if=/dev/zero of=disc.bin bs=2352 count=2 2>/dev/null
{extra}
cat > "$toc" <<'TOC'
{toc_body}
TOC
exit 0"#
                );
                format!("{version}{body}")
            };
            let absolute_file = ref_fixture("TRACK AUDIO\nFILE \"/etc/passwd\" 0 00:00:01", "");
            let parent_dir = ref_fixture("TRACK AUDIO\nFILE \"../outside.bin\" 0 00:00:01", "");
            let different_bin = ref_fixture(
                "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01\nTRACK MODE1_RAW\nDATAFILE \"other.bin\" 00:00:01",
                "dd if=/dev/zero of=other.bin bs=2352 count=1 2>/dev/null",
            );
            let past_end = ref_fixture("TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #999999 00:00:01", "");
            let overflow = ref_fixture(
                "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #18446744073709551615 00:00:01",
                "",
            );
            let no_data_ref = ref_fixture("TRACK MODE1_RAW\nPREGAP 00:02:00", "");
            let valid_mixed = ref_fixture(
                "TRACK AUDIO\nPREGAP 00:02:00\nFILE \"disc.bin\" 0 00:00:01\nINDEX 01 00:00:00\nTRACK MODE1_RAW\nZERO MODE1_RAW 00:02:00\nDATAFILE \"disc.bin\" #2352 00:00:01",
                "",
            );
            let bad_version = r#"echo "Cdrdao version 1.2.3" >&2
exit 2"#
                .to_string();
            let toc2cue_ok = r#"dir=$(dirname "$1")
cat > "$2" <<'CUE'
FILE "disc.bin" BINARY
  TRACK 01 MODE1/2352
    INDEX 01 00:00:00
CUE
exit 0"#;
            let toc2cue_fail = r#"echo "simulated toc2cue failure" >&2
exit 1"#;
            let toc2cue_mismatch = r#"cat > "$2" <<'CUE'
FILE "disc.bin" BINARY
  TRACK 01 MODE1/2352
    INDEX 01 00:00:01
CUE
exit 0"#;
            let toc2cue_corrupt = r#"dir=$(dirname "$1")
printf 'x' >> "$dir/disc.bin"
cat > "$2" <<'CUE'
FILE "disc.bin" BINARY
  TRACK 01 MODE1/2352
    INDEX 01 00:00:00
CUE
exit 0"#;
            let toc2cue_toc_corrupt = r#"printf '// tampered\n' >> "$1"
cat > "$2" <<'CUE'
FILE "disc.bin" BINARY
  TRACK 01 MODE1/2352
    INDEX 01 00:00:00
CUE
exit 0"#;
            let toc2cue_audio = r#"cat > "$2" <<'CUE'
FILE "disc.bin" BINARY
  TRACK 01 AUDIO
    INDEX 01 00:00:00
  TRACK 02 MODE1/2352
    INDEX 01 00:00:01
CUE
exit 0"#;
            let audio_toc = format!(
                "{version}{}",
                r#"data=""; toc=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  prev="$a"; toc="$a"
done
dd if=/dev/zero of="$data" bs=2352 count=2 2>/dev/null
{
  echo "TRACK AUDIO"
  echo "FILE \"$(basename "$data")\" 0 00:00:01"
  echo "TRACK MODE1_RAW"
  echo "DATAFILE \"$(basename "$data")\" #2352 00:00:01"
} > "$toc"
exit 0"#
            );
            let zero_only = ref_fixture("TRACK MODE1_RAW\nZERO MODE1_RAW 00:00:01", "");
            let silence_only = ref_fixture("TRACK AUDIO\nSILENCE 00:00:01", "");
            let mixed_refs = ref_fixture(
                "TRACK AUDIO\nSILENCE 00:00:01\nFILE \"disc.bin\" 0 00:00:01\nTRACK MODE1_RAW\nZERO MODE1_RAW 00:02:00\nDATAFILE \"disc.bin\" #2352 00:00:01",
                "",
            );
            let args = format!(
                "{version}{}",
                r#"data=""; toc=""; prev=""; device=""; sub=0; speed=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  if [ "$prev" = "--device" ]; then device="$a"; fi
  if [ "$prev" = "--read-subchan" ]; then sub=1; fi
  if [ "$prev" = "--rspeed" ]; then speed="$a"; fi
  prev="$a"; toc="$a"
done
[ "$device" = "/dev/sr9" ] || { echo "bad device $device" >&2; exit 1; }
[ "$sub" = "1" ] || { echo "missing subchan" >&2; exit 1; }
[ "$speed" = "8" ] || { echo "bad speed" >&2; exit 1; }
dd if=/dev/zero of="$data" bs=2352 count=1 2>/dev/null
printf 'TRACK MODE1_RAW\nDATAFILE "%s" 0\n' "$(basename "$data")" > "$toc"
exit 0"#
            );
            let write = |name: &str, body: &str| {
                let path = dir.join(name);
                fs::write(&path, format!("#!/bin/sh\n{body}")).expect("script");
                let mut permissions = fs::metadata(&path).expect("metadata").permissions();
                permissions.set_mode(0o755);
                fs::set_permissions(&path, permissions).expect("chmod");
                path
            };
            let absolute_data = format!(
                "{version}{}",
                r#"data=""; toc=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  prev="$a"; toc="$a"
done
dd if=/dev/zero of="$data" bs=2352 count=1 2>/dev/null
printf 'TRACK MODE1_RAW\nDATAFILE "%s" 0\n' "$(pwd)/$(basename "$data")" > "$toc"
exit 0"#
            );
            let misaligned = format!(
                "{version}{}",
                r#"data=""; toc=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--datafile" ]; then data="$a"; fi
  prev="$a"; toc="$a"
done
printf 'x' > "$data"
printf 'TRACK MODE1_RAW\nDATAFILE "%s" 0\n' "$(basename "$data")" > "$toc"
exit 0"#
            );
            Fixtures {
                success: write("success", &success),
                failure: write("failure", &failure),
                empty: write("empty", &empty),
                missing_data: write("missing_data", &missing_data),
                args: write("args", &args),
                absolute_data: write("absolute_data", &absolute_data),
                misaligned: write("misaligned", &misaligned),
                multi_reference: write("multi_reference", &multi_reference),
                absolute_file: write("absolute_file", &absolute_file),
                parent_dir: write("parent_dir", &parent_dir),
                different_bin: write("different_bin", &different_bin),
                past_end: write("past_end", &past_end),
                overflow: write("overflow", &overflow),
                no_data_ref: write("no_data_ref", &no_data_ref),
                valid_mixed: write("valid_mixed", &valid_mixed),
                bad_version: write("bad_version", &bad_version),
                toc2cue_ok: write("toc2cue_ok", toc2cue_ok),
                toc2cue_fail: write("toc2cue_fail", toc2cue_fail),
                toc2cue_mismatch: write("toc2cue_mismatch", toc2cue_mismatch),
                toc2cue_corrupt: write("toc2cue_corrupt", toc2cue_corrupt),
                toc2cue_toc_corrupt: write("toc2cue_toc_corrupt", toc2cue_toc_corrupt),
                toc2cue_audio: write("toc2cue_audio", toc2cue_audio),
                audio_toc: write("audio_toc", &audio_toc),
                zero_only: write("zero_only", &zero_only),
                silence_only: write("silence_only", &silence_only),
                mixed_refs: write("mixed_refs", &mixed_refs),
            }
        })
    }

    fn fake_cdrdao(script: &Path) -> ResolvedExecutable {
        ExecutablePolicy::new([script.to_path_buf()])
            .resolve(script)
            .expect("resolved fake cdrdao")
    }

    fn run_dump(
        script: &Path,
        name: &str,
    ) -> (
        Scratch,
        Result<DumpResult, OpenDumperError>,
        Vec<DumpProgress>,
    ) {
        let scratch = Scratch::new(name);
        let dumper = CdrdaoDumper::new(fake_cdrdao(script)).expect("dumper");
        let output = scratch.path().join("out");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let request = DumpRequest::new("/dev/sr0", &output);
        let mut progress = Vec::new();
        let result = dumper.dump(&request, &policy, &mut |event| progress.push(event));
        (scratch, result, progress)
    }

    #[test]
    fn successful_dump_is_validated_and_committed() {
        let (scratch, result, progress) = run_dump(&fixtures().success, "success");
        let result = result.expect("dump");
        assert_eq!(result.backend, "cdrdao");
        assert_eq!(result.backend_version, "1.2.3");
        assert_eq!(result.track_count, 1);
        assert_eq!(result.data_bytes, 2352);
        assert_eq!(result.quality, QualityState::ReadComplete);
        assert!(result.toc_path.as_ref().expect("toc").is_file());
        assert!(result.data_path.is_file());
        assert!(scratch.path().join("out").is_dir());
        assert!(
            progress
                .iter()
                .any(|event| matches!(event, DumpProgress::Committed { .. }))
        );
    }

    #[test]
    fn backend_failure_keeps_partial_work_and_reports_stderr() {
        let (scratch, result, _) = run_dump(&fixtures().failure, "failure");
        let error = result.expect_err("must fail");
        assert!(error.message().contains("simulated cdrdao failure"));
        assert!(error.message().contains("work directory kept"));
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn zero_exit_without_artifact_is_not_success() {
        let (scratch, result, _) = run_dump(&fixtures().empty, "empty");
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::Io);
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn toc_referencing_missing_data_is_rejected() {
        let (scratch, result, _) = run_dump(&fixtures().missing_data, "missing-data");
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::Io);
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn repeated_references_to_the_same_image_are_accepted() {
        let (_scratch, result, _) = run_dump(&fixtures().multi_reference, "multi-reference");
        let result = result.expect("dump");
        assert_eq!(result.track_count, 2);
        assert_eq!(result.data_bytes, 4704);
    }

    fn run_cue_dump(
        name: &str,
        toc2cue: Option<&Path>,
    ) -> (Scratch, Result<DumpResult, OpenDumperError>) {
        run_cue_dump_with(&fixtures().success, toc2cue, name)
    }

    fn run_cue_dump_with(
        cdrdao: &Path,
        toc2cue: Option<&Path>,
        name: &str,
    ) -> (Scratch, Result<DumpResult, OpenDumperError>) {
        let scratch = Scratch::new(name);
        let mut dumper = CdrdaoDumper::new(fake_cdrdao(cdrdao)).expect("dumper");
        if let Some(script) = toc2cue {
            dumper = dumper.with_toc2cue(fake_cdrdao(script));
        }
        let output = scratch.path().join("out");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let request = DumpRequest::new("/dev/sr0", &output).with_format(DumpFormat::BinCue);
        let result = dumper.dump(&request, &policy, &mut |_| {});
        (scratch, result)
    }

    #[test]
    fn audio_cue_output_is_converted_and_validated() {
        let (scratch, result) = run_cue_dump_with(
            &fixtures().audio_toc,
            Some(&fixtures().toc2cue_audio),
            "cue-audio",
        );
        let result = result.expect("audio cue dump");
        assert!(result.cue_path.expect("cue").is_file());
        assert!(result.toc_path.is_none());
        let output = scratch.path().join("out");
        let mut names: Vec<_> = fs::read_dir(&output)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["disc.bin", "disc.cue"]);
    }

    #[test]
    fn toc_modified_by_toc2cue_is_rejected() {
        let (scratch, result) =
            run_cue_dump("cue-toc-corrupt", Some(&fixtures().toc2cue_toc_corrupt));
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::Io);
        assert!(error.message().contains("TOC changed"));
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn cue_output_is_generated_and_validated() {
        let (scratch, result) = run_cue_dump("cue-ok", Some(&fixtures().toc2cue_ok));
        let result = result.expect("cue dump");
        let cue = result.cue_path.expect("cue path");
        assert!(cue.is_file());
        assert!(result.toc_path.is_none());
        assert!(result.data_path.is_file());
        assert!(scratch.path().join("out").is_dir());
    }

    #[test]
    fn cue_output_requires_toc2cue() {
        let (scratch, result) = run_cue_dump("cue-missing", None);
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::Unsupported);
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn toc2cue_failure_is_not_success() {
        let (scratch, result) = run_cue_dump("cue-fail", Some(&fixtures().toc2cue_fail));
        let error = result.expect_err("must fail");
        assert!(error.message().contains("simulated toc2cue failure"));
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn cue_toc_mismatch_is_rejected() {
        let (scratch, result) = run_cue_dump("cue-mismatch", Some(&fixtures().toc2cue_mismatch));
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn cue_conversion_that_changes_the_bin_is_rejected() {
        let (scratch, result) = run_cue_dump("cue-corrupt", Some(&fixtures().toc2cue_corrupt));
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::Io);
        assert!(!scratch.path().join("out").exists());
    }

    fn validate_pair(toc: &str, cue: &str, sectors: u64) -> Result<(), OpenDumperError> {
        let scratch = Scratch::new("pair");
        let bin = scratch.path().join("disc.bin");
        fs::write(&bin, vec![0_u8; usize::try_from(sectors * 2352).unwrap()]).expect("bin");
        let toc_path = scratch.path().join("disc.toc");
        let cue_path = scratch.path().join("disc.cue");
        fs::write(&toc_path, toc).expect("toc");
        fs::write(&cue_path, cue).expect("cue");
        validate_cue(&toc_path, &cue_path, &bin)
    }

    #[test]
    fn mixed_mode_pregap_equivalence_is_kind_aware() {
        let toc = "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01\nTRACK MODE1_RAW\nZERO MODE1_RAW 00:02:00\nDATAFILE \"disc.bin\" #2352 00:00:01\nSTART 00:02:00\n";
        let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n  TRACK 02 MODE1/2352\n    PREGAP 00:02:00\n    INDEX 01 00:00:01\n";
        validate_pair(toc, cue, 10).expect("equivalent");

        let wrong_kind = "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n  TRACK 02 MODE1/2352\n    INDEX 00 00:00:00\n    INDEX 01 00:00:01\n";
        assert!(validate_pair(toc, wrong_kind, 10).is_err());
    }

    #[test]
    fn duplicate_cue_track_number_is_rejected() {
        let toc = "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 0\n";
        let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:01\n";
        assert!(validate_pair(toc, cue, 10).is_err());
    }

    #[test]
    fn cue_index_02_is_rejected() {
        let toc = "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 0\n";
        let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n    INDEX 02 00:00:01\n";
        assert!(validate_pair(toc, cue, 10).is_err());
    }

    #[test]
    fn cue_start_at_bin_end_is_rejected() {
        let toc = "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 0\n";
        let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:10\n";
        assert!(validate_pair(toc, cue, 10).is_err());
    }

    #[test]
    fn swap_audio_is_reversible_on_synthetic_pcm() {
        let scratch = Scratch::new("swap");
        let source = scratch.path().join("source.bin");
        let original = [0x12_u8, 0x34, 0xFF, 0x00, 0x80, 0x01, 0x00, 0x00];
        fs::write(&source, original).expect("source");
        let ranges = [AudioRange {
            start: 2,
            length: 4,
        }];
        let swapped = scratch.path().join("swapped.bin");
        swap_audio_ranges(&source, &swapped, &ranges).expect("swap");
        verify_swapped(&source, &swapped, &ranges).expect("verify");
        assert_eq!(
            fs::read(&swapped).unwrap(),
            [0x12, 0x34, 0x00, 0xFF, 0x01, 0x80, 0x00, 0x00]
        );
        let back = scratch.path().join("back.bin");
        swap_audio_ranges(&swapped, &back, &ranges).expect("reverse");
        assert_eq!(fs::read(&back).unwrap(), original);
    }

    #[test]
    fn analyze_cue_builds_a_data_track_and_identifies() {
        let scratch = Scratch::new("cue-analyze");
        let mut bin = vec![0_u8; 4 * 2352];
        let offset = 2352 + 16 + 0x20;
        bin[offset..offset + 23].copy_from_slice(b"PC Engine CD-ROM SYSTEM");
        fs::write(scratch.path().join("disc.bin"), &bin).expect("bin");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"disc.bin\" BINARY\n  TRACK 01 MODE1/2352\n    INDEX 01 00:00:00\n",
        )
        .expect("cue");
        let analysis = analyze_cue(&cue).expect("analysis");
        assert_eq!(analysis.media_type, MediaType::CdRom);
        let track = analysis.data_track.expect("data track");
        assert_eq!(track.start_byte(), 0);
        assert_eq!(track.end(), TrackEnd::FileEnd);
        assert_eq!(track.mode(), DataTrackMode::Mode1Raw);
        let mut image = FileImage::open(analysis.data_file.expect("file")).expect("image");
        let identification = identify(&mut image, Some(&track), analysis.media_type);
        assert_eq!(identification.platform(), Platform::PcEngineCdRom2);
    }

    #[test]
    #[ignore = "set OPD_EXTERNAL_TOC/BIN to validate external audio swapping"]
    fn swaps_external_real_media_audio_reversibly() {
        let toc = std::env::var("OPD_EXTERNAL_TOC").expect("OPD_EXTERNAL_TOC");
        let bin = std::env::var("OPD_EXTERNAL_BIN").expect("OPD_EXTERNAL_BIN");
        let bin = PathBuf::from(bin);
        let ranges = audio_ranges(Path::new(&toc), &bin).expect("audio ranges");
        assert!(
            !ranges.is_empty(),
            "real Mixed Mode disc must contain audio"
        );
        let scratch = Scratch::new("external-audio");
        let swapped = scratch.path().join("swapped.bin");
        swap_audio_ranges(&bin, &swapped, &ranges).expect("swap");
        verify_swapped(&bin, &swapped, &ranges).expect("verified swap");
        let back = scratch.path().join("back.bin");
        swap_audio_ranges(&swapped, &back, &ranges).expect("reverse");
        assert_eq!(sha256(&back).unwrap(), sha256(&bin).unwrap());
    }

    #[test]
    #[ignore = "set OPD_EXTERNAL_TOC/BIN/CUE to validate an external artifact"]
    fn validates_an_external_real_media_cue() {
        let toc = std::env::var("OPD_EXTERNAL_TOC").expect("OPD_EXTERNAL_TOC");
        let bin = std::env::var("OPD_EXTERNAL_BIN").expect("OPD_EXTERNAL_BIN");
        let cue = std::env::var("OPD_EXTERNAL_CUE").expect("OPD_EXTERNAL_CUE");
        validate_cue(Path::new(&toc), Path::new(&cue), Path::new(&bin))
            .expect("external CUE must match the TOC");
    }

    #[test]
    #[ignore = "set OPD_EXTERNAL_TOC and OPD_EXTERNAL_BIN to validate an external artifact"]
    fn validates_an_external_real_media_artifact() {
        let toc = std::env::var("OPD_EXTERNAL_TOC").expect("OPD_EXTERNAL_TOC");
        let bin = std::env::var("OPD_EXTERNAL_BIN").expect("OPD_EXTERNAL_BIN");
        let (tracks, bytes, path) = validate_artifact(Path::new(&toc), Path::new(&bin))
            .expect("external artifact must validate");
        assert!(tracks > 0);
        assert!(bytes > 0);
        assert_eq!(path, fs::canonicalize(bin).unwrap());

        let analysis = analyze_toc(Path::new(&toc)).expect("layout");
        let track = analysis.data_track.expect("data track");
        assert_eq!(track.start_byte(), 8_104_992);
        assert_eq!(track.end(), TrackEnd::Confirmed(224_540_736));
        assert_eq!(track.mode(), DataTrackMode::Mode1Raw);
    }

    #[test]
    fn zero_only_and_silence_only_tocs_are_rejected() {
        for (script, name) in [
            (&fixtures().zero_only, "zero-only"),
            (&fixtures().silence_only, "silence-only"),
        ] {
            let (_scratch, result, _) = run_dump(script, name);
            let error = result.expect_err("must fail without a real file reference");
            assert_eq!(error.code(), ErrorCode::InvalidArgument);
        }
    }

    #[test]
    fn zero_and_silence_mixed_with_a_real_reference_are_accepted() {
        let (_scratch, result, _) = run_dump(&fixtures().mixed_refs, "mixed-refs");
        let result = result.expect("dump");
        assert_eq!(result.track_count, 2);
    }

    #[test]
    fn legitimate_mixed_mode_toc_is_accepted() {
        let (_scratch, result, _) = run_dump(&fixtures().valid_mixed, "valid-mixed");
        let result = result.expect("dump");
        assert_eq!(result.track_count, 2);
    }

    #[test]
    fn absolute_file_reference_is_rejected() {
        let (_scratch, result, _) = run_dump(&fixtures().absolute_file, "absolute-file");
        assert_eq!(
            result.expect_err("must fail").code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn parent_directory_reference_is_rejected() {
        let (_scratch, result, _) = run_dump(&fixtures().parent_dir, "parent-dir");
        assert_eq!(
            result.expect_err("must fail").code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn reference_to_a_different_bin_is_rejected() {
        let (_scratch, result, _) = run_dump(&fixtures().different_bin, "different-bin");
        assert_eq!(
            result.expect_err("must fail").code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn reference_past_the_bin_end_is_rejected() {
        let (_scratch, result, _) = run_dump(&fixtures().past_end, "past-end");
        assert_eq!(
            result.expect_err("must fail").code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn overflowing_reference_is_rejected() {
        let (_scratch, result, _) = run_dump(&fixtures().overflow, "overflow");
        assert_eq!(
            result.expect_err("must fail").code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn data_track_without_a_reference_is_rejected() {
        let (_scratch, result, _) = run_dump(&fixtures().no_data_ref, "no-data-ref");
        assert_eq!(
            result.expect_err("must fail").code(),
            ErrorCode::InvalidArgument
        );
    }

    #[test]
    fn abnormal_version_probe_exit_is_rejected() {
        let Err(error) = CdrdaoDumper::new(fake_cdrdao(&fixtures().bad_version)) else {
            panic!("abnormal version probe must fail");
        };
        assert_eq!(error.code(), ErrorCode::Unsupported);
    }

    #[test]
    fn absolute_datafile_is_rejected() {
        let (scratch, result, _) = run_dump(&fixtures().absolute_data, "absolute-data");
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn misaligned_raw_data_is_rejected() {
        let (scratch, result, _) = run_dump(&fixtures().misaligned, "misaligned");
        let error = result.expect_err("must fail");
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        assert!(!scratch.path().join("out").exists());
    }

    #[test]
    fn existing_output_is_not_overwritten() {
        let scratch = Scratch::new("existing");
        let dumper = CdrdaoDumper::new(fake_cdrdao(&fixtures().success)).expect("dumper");
        let output = scratch.path().join("out");
        fs::create_dir(&output).expect("existing output");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let request = DumpRequest::new("/dev/sr0", &output);
        let error = dumper
            .dump(&request, &policy, &mut |_| {})
            .expect_err("must refuse");
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
        assert!(output.is_dir());
    }

    #[test]
    fn output_outside_allowed_root_is_refused() {
        let scratch = Scratch::new("outside");
        let dumper = CdrdaoDumper::new(fake_cdrdao(&fixtures().success)).expect("dumper");
        let root = scratch.path().join("root");
        fs::create_dir(&root).expect("root");
        let output = scratch.path().join("outside").join("out");
        fs::create_dir(scratch.path().join("outside")).expect("outside");
        let policy = OutputPolicy::new([root]);
        let request = DumpRequest::new("/dev/sr0", &output);
        let error = dumper
            .dump(&request, &policy, &mut |_| {})
            .expect_err("must refuse");
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn drive_and_options_are_passed_as_arguments() {
        let scratch = Scratch::new("args");
        let dumper = CdrdaoDumper::new(fake_cdrdao(&fixtures().args)).expect("dumper");
        let output = scratch.path().join("out");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let options = DumpOptions::new().with_subchannel(true).with_read_speed(8);
        let request = DumpRequest::new("/dev/sr9", &output).with_options(options);
        let result = dumper.dump(&request, &policy, &mut |_| {}).expect("dump");
        assert_eq!(result.backend_version, "1.2.3");
    }

    fn write_layout(scratch: &Scratch, toc_body: &str) -> PathBuf {
        let data = scratch.path().join("disc.bin");
        fs::write(&data, vec![0_u8; 8 * 2352]).expect("data");
        let toc = scratch.path().join("disc.toc");
        fs::write(&toc, toc_body).expect("toc");
        toc
    }

    #[test]
    fn analyze_toc_extracts_data_track_and_range() {
        let scratch = Scratch::new("analyze");
        let toc = write_layout(
            &scratch,
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01\nTRACK MODE2_RAW\nDATAFILE \"disc.bin\" #2352 00:00:01\nTRACK AUDIO\nFILE \"disc.bin\" #4704 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.media_type, MediaType::MixedMode);
        let track = analysis.data_track.expect("data track");
        assert_eq!(track.number(), 2);
        assert_eq!(track.start_byte(), 2352);
        assert_eq!(track.end(), TrackEnd::Confirmed(4704));
        assert_eq!(track.mode(), DataTrackMode::Mode2Raw);
    }

    #[test]
    fn analyze_toc_data_only_has_no_end() {
        let scratch = Scratch::new("analyze-data");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #0 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.media_type, MediaType::CdRom);
        let track = analysis.data_track.expect("data track");
        assert_eq!(track.start_byte(), 0);
        assert_eq!(track.end(), TrackEnd::Confirmed(2352));
        assert_eq!(track.mode(), DataTrackMode::Mode1Raw);
    }

    #[test]
    fn analyze_toc_audio_only() {
        let scratch = Scratch::new("analyze-audio");
        let toc = write_layout(&scratch, "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01\n");
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.media_type, MediaType::CdDa);
        assert!(analysis.data_track.is_none());
    }

    #[test]
    fn analyze_toc_ignores_hash_in_comment() {
        let scratch = Scratch::new("analyze-comment");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 0 // #9999\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.data_track.expect("data track").start_byte(), 0);
    }

    #[test]
    fn best_effort_identification_never_panics() {
        let scratch = Scratch::new("best-effort");
        let missing_toc = scratch.path().join("missing.toc");
        let identification = identify_best_effort(&missing_toc, &missing_toc);
        assert_eq!(identification.status(), IdentificationStatus::Unknown);

        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #0 00:00:01\n",
        );
        let identification = identify_best_effort(&toc, &scratch.path().join("missing.bin"));
        assert_eq!(identification.status(), IdentificationStatus::Unknown);
    }

    #[test]
    fn analyze_toc_unknown_when_next_track_offset_is_unknown() {
        let scratch = Scratch::new("analyze-unknown");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\"\nTRACK AUDIO\nFILE \"disc.bin\" 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.data_track.expect("data").end(), TrackEnd::Unknown);
    }

    #[test]
    fn analyze_toc_unknown_on_offset_regression() {
        let scratch = Scratch::new("analyze-regression");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:01\nTRACK AUDIO\nFILE \"disc.bin\" #0 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.data_track.expect("data").end(), TrackEnd::Unknown);
    }

    #[test]
    fn analyze_toc_does_not_use_another_file_as_boundary() {
        let scratch = Scratch::new("analyze-other-file");
        fs::write(scratch.path().join("other.bin"), vec![0_u8; 2352]).expect("other");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #0 00:00:01\nTRACK AUDIO\nFILE \"other.bin\" #9999 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        // The explicit DATAFILE length is used; the other file's offset is not.
        assert_eq!(
            analysis.data_track.expect("data").end(),
            TrackEnd::Confirmed(2352)
        );
    }

    #[test]
    fn analyze_toc_rejects_contradicting_length_and_boundary() {
        let scratch = Scratch::new("analyze-contradiction");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #0 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #2352 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(analysis.data_track.expect("data").end(), TrackEnd::Unknown);
    }

    #[test]
    fn analyze_toc_uses_length_when_next_boundary_unknown() {
        let scratch = Scratch::new("analyze-length");
        let toc = write_layout(
            &scratch,
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #0 00:00:01\nTRACK AUDIO\nFILE \"disc.bin\" 00:00:01\n",
        );
        let analysis = analyze_toc(&toc).expect("analysis");
        assert_eq!(
            analysis.data_track.expect("data").end(),
            TrackEnd::Confirmed(2352)
        );
    }

    // ---------------------------------------------------------------------
    // Independent audio-range oracle.
    //
    // Expected ranges are hand-written literals and the expected bytes come
    // from `oracle_swap`, which only uses those literals. Neither calls the
    // production range extraction or byte swap to derive expectations.
    // ---------------------------------------------------------------------

    const SECTOR: usize = 2352;

    /// Deterministic, asymmetric byte pattern so a wrong range is visible.
    fn oracle_image(sectors: usize) -> Vec<u8> {
        (0..sectors * SECTOR)
            .map(|index| u8::try_from((index * 37 + 11) % 251).expect("byte"))
            .collect()
    }

    /// Reference swap: byte-pair swap inside each explicit range only.
    fn oracle_swap(data: &[u8], ranges: &[(u64, u64)]) -> Vec<u8> {
        let mut out = data.to_vec();
        for &(start, length) in ranges {
            let start = usize::try_from(start).expect("start");
            let end = start + usize::try_from(length).expect("length");
            assert!(end <= out.len());
            let mut index = start;
            while index + 1 < end {
                out.swap(index, index + 1);
                index += 2;
            }
        }
        out
    }

    fn write_oracle_input(
        scratch: &Scratch,
        toc: &str,
        sectors: usize,
    ) -> (PathBuf, PathBuf, Vec<u8>) {
        let bin = scratch.path().join("disc.bin");
        let data = oracle_image(sectors);
        fs::write(&bin, &data).expect("bin");
        let toc_path = scratch.path().join("disc.toc");
        fs::write(&toc_path, toc).expect("toc");
        (toc_path, bin, data)
    }

    fn assert_audio_case(name: &str, toc: &str, sectors: usize, expected: &[(u64, u64)]) {
        let scratch = Scratch::new(name);
        let (toc_path, bin, data) = write_oracle_input(&scratch, toc, sectors);
        let ranges = audio_ranges(&toc_path, &bin).expect("audio ranges");
        let actual: Vec<(u64, u64)> = ranges
            .iter()
            .map(|range| (range.start, range.length))
            .collect();
        assert_eq!(actual, expected, "extracted ranges");

        let swapped = scratch.path().join("swapped.bin");
        swap_audio_ranges(&bin, &swapped, &ranges).expect("swap");
        verify_swapped(&bin, &swapped, &ranges).expect("verify");
        assert_eq!(
            fs::read(&swapped).expect("read"),
            oracle_swap(&data, expected),
            "converted bytes"
        );

        let back = scratch.path().join("back.bin");
        swap_audio_ranges(&swapped, &back, &ranges).expect("reverse");
        assert_eq!(fs::read(&back).expect("read"), data, "reversible");
    }

    fn assert_audio_rejected(name: &str, toc: &str, sectors: usize) {
        let scratch = Scratch::new(name);
        let (toc_path, bin, _) = write_oracle_input(&scratch, toc, sectors);
        assert!(
            audio_ranges(&toc_path, &bin).is_err(),
            "TOC must be refused: {toc}"
        );
    }

    #[test]
    fn oracle_audio_only_final_track() {
        assert_audio_case(
            "oracle-audio-only",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:05\n",
            5,
            &[(0, 5 * 2352)],
        );
    }

    #[test]
    fn oracle_data_then_audio() {
        assert_audio_case(
            "oracle-data-audio",
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #4704 0 00:00:04\n",
            6,
            &[(4704, 4 * 2352)],
        );
    }

    #[test]
    fn oracle_audio_then_data_final_track_is_data() {
        assert_audio_case(
            "oracle-audio-data",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:04\n",
            6,
            &[(0, 2 * 2352)],
        );
    }

    #[test]
    fn oracle_data_audio_data() {
        assert_audio_case(
            "oracle-data-audio-data",
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #4704 0 00:00:03\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #11760 00:00:04\n",
            9,
            &[(4704, 3 * 2352)],
        );
    }

    #[test]
    fn oracle_audio_audio() {
        assert_audio_case(
            "oracle-audio-audio",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #4704 0 00:00:03\n",
            5,
            &[(0, 4704), (4704, 3 * 2352)],
        );
    }

    #[test]
    fn oracle_multiple_mixed_tracks() {
        assert_audio_case(
            "oracle-mixed",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #9408 0 00:00:03\nTRACK MODE2_RAW\nDATAFILE \"disc.bin\" #16464 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #21168 0 00:00:04\n",
            13,
            &[(0, 4704), (9408, 7056), (21168, 9408)],
        );
    }

    #[test]
    fn oracle_pregap_is_not_file_audio() {
        assert_audio_case(
            "oracle-pregap",
            "TRACK AUDIO\nPREGAP 00:00:02\nFILE \"disc.bin\" 0 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:02\n",
            4,
            &[(0, 2 * 2352)],
        );
    }

    #[test]
    fn oracle_silence_only_track_has_no_file_range() {
        assert_audio_case(
            "oracle-silence-only",
            "TRACK AUDIO\nSILENCE 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" 00:00:02\n",
            2,
            &[],
        );
    }

    #[test]
    fn oracle_data_track_bytes_are_unchanged() {
        let scratch = Scratch::new("oracle-data-unchanged");
        let toc = "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" #4704 0 00:00:03\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #11760 00:00:02\n";
        let (toc_path, bin, data) = write_oracle_input(&scratch, toc, 7);
        let ranges = audio_ranges(&toc_path, &bin).expect("ranges");
        let swapped = scratch.path().join("swapped.bin");
        swap_audio_ranges(&bin, &swapped, &ranges).expect("swap");
        let converted = fs::read(&swapped).expect("read");
        assert_eq!(converted.len(), data.len());
        // Hand-written data-track spans: track 1 and track 3.
        for span in [0..2 * SECTOR, 5 * SECTOR..7 * SECTOR] {
            assert_eq!(converted[span.clone()], data[span], "data must not change");
        }
        // The audio span is the only one that differs.
        assert_ne!(
            converted[2 * SECTOR..5 * SECTOR],
            data[2 * SECTOR..5 * SECTOR]
        );
    }

    #[test]
    fn audio_ranges_rejects_unknown_next_boundary() {
        assert_audio_rejected(
            "reject-unknown-boundary",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\nTRACK AUDIO\nSILENCE 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:02\n",
            4,
        );
    }

    #[test]
    fn audio_ranges_rejects_unknown_next_boundary_without_explicit_length() {
        assert_audio_rejected(
            "reject-unknown-boundary-no-length",
            "TRACK AUDIO\nFILE \"disc.bin\" 0\nTRACK AUDIO\nSILENCE 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:02\n",
            4,
        );
    }

    #[test]
    fn audio_ranges_rejects_explicit_length_past_boundary() {
        assert_audio_rejected(
            "reject-length-past",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #7056 00:00:01\n",
            5,
        );
    }

    #[test]
    fn audio_ranges_rejects_explicit_length_before_boundary() {
        assert_audio_rejected(
            "reject-length-before",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01\nTRACK MODE1_RAW\nDATAFILE \"disc.bin\" #4704 00:00:02\n",
            5,
        );
    }

    #[test]
    fn audio_ranges_rejects_boundary_in_another_file() {
        let scratch = Scratch::new("reject-other-file");
        let bin = scratch.path().join("disc.bin");
        fs::write(&bin, oracle_image(4)).expect("bin");
        fs::write(scratch.path().join("other.bin"), oracle_image(2)).expect("other");
        let toc = scratch.path().join("disc.toc");
        fs::write(
            &toc,
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\nTRACK MODE1_RAW\nDATAFILE \"other.bin\" #0 00:00:02\n",
        )
        .expect("toc");
        assert!(audio_ranges(&toc, &bin).is_err());
    }

    #[test]
    fn audio_ranges_rejects_audio_reference_to_another_file() {
        let scratch = Scratch::new("reject-audio-other-file");
        let bin = scratch.path().join("disc.bin");
        fs::write(&bin, oracle_image(2)).expect("bin");
        fs::write(scratch.path().join("other.bin"), oracle_image(2)).expect("other");
        let toc = scratch.path().join("disc.toc");
        fs::write(&toc, "TRACK AUDIO\nFILE \"other.bin\" 0 00:00:02\n").expect("toc");
        assert!(audio_ranges(&toc, &bin).is_err());
    }

    #[test]
    fn audio_ranges_rejects_range_past_the_bin() {
        assert_audio_rejected(
            "reject-past-bin",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:10\n",
            5,
        );
    }

    #[test]
    fn audio_ranges_rejects_start_at_or_past_the_bin() {
        assert_audio_rejected(
            "reject-start-past-bin",
            "TRACK AUDIO\nFILE \"disc.bin\" #4704 00:00:01\n",
            2,
        );
    }

    #[test]
    fn audio_ranges_rejects_unaligned_start() {
        assert_audio_rejected(
            "reject-unaligned",
            "TRACK AUDIO\nFILE \"disc.bin\" #2353 00:00:01\n",
            2,
        );
    }

    #[test]
    fn audio_ranges_rejects_overflowing_start() {
        let offset = (u64::MAX / 2352) * 2352;
        let scratch = Scratch::new("reject-overflow");
        let (toc_path, bin, _) = write_oracle_input(
            &scratch,
            &format!("TRACK AUDIO\nFILE \"disc.bin\" #{offset} 00:00:01\n"),
            2,
        );
        let error = audio_ranges(&toc_path, &bin).expect_err("must overflow");
        assert!(
            error.message().contains("overflows"),
            "expected an overflow error, got {}",
            error.message()
        );
    }

    #[test]
    fn audio_ranges_rejects_unaligned_data_offset() {
        assert_audio_rejected(
            "reject-unaligned-data",
            "TRACK MODE1_RAW\nDATAFILE \"disc.bin\" #2353 00:00:01\n",
            2,
        );
    }

    #[test]
    fn audio_ranges_rejects_invalid_toc_forms() {
        let cases = [
            "TRACK AUDIO\nINDEX 01 00:00:00\nFILE \"disc.bin\" 0 00:00:01\n",
            "TRACK AUDIO\nDATAFILE \"disc.bin\" 00:00:01\n",
            "TRACK AUDIO\nFILE \"/etc/passwd\" 0 00:00:01\n",
            "TRACK AUDIO\nFILE \"../disc.bin\" 0 00:00:01\n",
            "TRACK AUDIO\nFILE \"disc.bin\" SWAP 0 00:00:01\n",
            "TRACK AUDIO\nBOGUS COMMAND\nFILE \"disc.bin\" 0 00:00:01\n",
        ];
        for (index, toc) in cases.iter().enumerate() {
            assert_audio_rejected(&format!("reject-form-{index}"), toc, 4);
        }
    }

    #[test]
    fn swap_rejects_invalid_ranges_without_creating_output() {
        let scratch = Scratch::new("swap-invalid");
        let source = scratch.path().join("source.bin");
        fs::write(&source, vec![0_u8; 16]).expect("source");
        let cases: [&[AudioRange]; 6] = [
            &[
                AudioRange {
                    start: 2,
                    length: 4,
                },
                AudioRange {
                    start: 4,
                    length: 2,
                },
            ],
            &[
                AudioRange {
                    start: 4,
                    length: 2,
                },
                AudioRange {
                    start: 0,
                    length: 2,
                },
            ],
            &[AudioRange {
                start: 0,
                length: 3,
            }],
            &[AudioRange {
                start: 0,
                length: 0,
            }],
            &[AudioRange {
                start: 0,
                length: 18,
            }],
            &[AudioRange {
                start: 1,
                length: 2,
            }],
        ];
        for (index, ranges) in cases.iter().enumerate() {
            let destination = scratch.path().join(format!("out-{index}.bin"));
            assert!(
                swap_audio_ranges(&source, &destination, ranges).is_err(),
                "case {index}"
            );
            assert!(!destination.exists(), "no partial output for case {index}");
        }
    }

    #[test]
    fn push_audio_range_rejects_overflow_and_overlap() {
        let mut ranges = Vec::new();
        assert!(push_audio_range(&mut ranges, Some(u64::MAX - 1), Some(4)).is_err());
        assert_eq!(ranges.len(), 0);
        push_audio_range(&mut ranges, Some(0), Some(4)).expect("first");
        assert!(push_audio_range(&mut ranges, Some(2), Some(2)).is_err());
        push_audio_range(&mut ranges, Some(4), Some(2)).expect("adjacent");
    }

    #[test]
    fn global_toc_metadata_before_tracks_is_accepted() {
        // cdrdao prints the disc type first: CD_ROM, CD_DA or CD_I.
        for disc_type in ["CD_ROM", "CD_DA", "CD_I"] {
            let toc = format!(
                "{disc_type}\n\nCATALOG \"0000000000000\"\n\n// Track 1\nTRACK AUDIO\nNO COPY\nTWO_CHANNEL_AUDIO\nFILE \"disc.bin\" 0 00:00:01\n"
            );
            let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n";
            validate_pair(&toc, cue, 10)
                .unwrap_or_else(|error| panic!("{disc_type} must be accepted: {error:?}"));
        }
    }

    #[test]
    fn track_commands_outside_a_track_are_still_rejected() {
        let toc = "START 00:00:02\nTRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01\n";
        let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n";
        assert!(validate_pair(toc, cue, 10).is_err());
    }

    #[test]
    fn start_only_toc_is_refused_explicitly() {
        let toc = "TRACK AUDIO\nSTART 00:00:02\nFILE \"disc.bin\" 0 00:00:02\n";
        let cue = "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    PREGAP 00:00:02\n    INDEX 01 00:00:02\n";
        let error = validate_pair(toc, cue, 10).expect_err("must refuse");
        assert!(error.message().contains("cannot be proven"));
    }

    #[test]
    fn toc_reference_grammar_is_strict() {
        fn audio<'a>(tokens: &[&'a str]) -> Result<TocReferenceArgs<'a>, OpenDumperError> {
            parse_reference_args(tokens, ReferenceKind::Audio, SwapPolicy::Reject)
        }
        fn data<'a>(tokens: &[&'a str]) -> Result<TocReferenceArgs<'a>, OpenDumperError> {
            parse_reference_args(tokens, ReferenceKind::Data, SwapPolicy::Reject)
        }
        // Forms cdrdao 1.2.4 actually emits.
        assert_eq!(
            audio(&["0", "00:45:71"]).expect("start and length").start,
            Some("0")
        );
        assert_eq!(
            audio(&["#224540736", "0", "02:38:21"])
                .expect("offset, start, length")
                .offset,
            Some(224_540_736)
        );
        assert_eq!(
            audio(&["#224540736", "02:38:21", "03:31:17"])
                .expect("offset and MSF start")
                .length,
            Some("03:31:17")
        );
        assert_eq!(
            data(&["#8104992", "20:26:72"])
                .expect("data offset and length")
                .offset,
            Some(8_104_992)
        );
        assert_eq!(
            data(&["20:26:72"]).expect("data length").length,
            Some("20:26:72")
        );
        // Duplicate offsets, offsets after values, extra values and junk.
        for tokens in [
            &["#4704", "#9408"][..],
            &["#4704", "0", "00:00:02", "00:00:03"][..],
            &["#4704", "0", "#9408"][..],
            &["0", "#4704"][..],
            &["SWAP", "0"][..],
            &["0", "junk"][..],
        ] {
            assert!(audio(tokens).is_err(), "audio {tokens:?} must be refused");
        }
        assert!(data(&["00:00:02", "0"]).is_err(), "data takes one value");
        assert!(
            parse_reference_args(&["SWAP", "0"], ReferenceKind::Audio, SwapPolicy::Allow).is_ok(),
            "TOC/BIN artifact validation keeps accepting SWAP"
        );
    }

    #[test]
    fn audio_ranges_rejects_duplicate_and_extra_reference_args() {
        for (index, toc) in [
            "TRACK AUDIO\nFILE \"disc.bin\" #0 #2352 00:00:01\n",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:01 00:00:02\n",
            "TRACK AUDIO\nFILE \"disc.bin\" 0 #2352 00:00:01\n",
        ]
        .iter()
        .enumerate()
        {
            assert_audio_rejected(&format!("reject-ref-args-{index}"), toc, 4);
        }
    }

    fn final_layout_scratch(name: &str, cue: &str) -> Scratch {
        let scratch = Scratch::new(name);
        fs::write(scratch.path().join("disc.bin"), vec![0_u8; 2 * 2352]).expect("bin");
        fs::write(scratch.path().join("disc.cue"), cue).expect("cue");
        scratch
    }

    const AUDIO_ONLY_CUE: &str =
        "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n";

    #[test]
    fn final_layout_accepts_a_disc_bin_reference() {
        let scratch = final_layout_scratch("final-ok", AUDIO_ONLY_CUE);
        verify_final_layout(scratch.path()).expect("valid layout");
    }

    #[test]
    fn final_layout_rejects_unsafe_or_missing_references() {
        for (index, cue) in [
            "FILE \"./disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
            "FILE \"/etc/passwd\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
            "FILE \"../disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
            "FILE \"missing.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
            "FILE \"disc.bin\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
            "FILE \"disc.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:01\n  TRACK 02 AUDIO\n    INDEX 01 00:00:01\n",
        ]
        .iter()
        .enumerate()
        {
            let scratch = final_layout_scratch(&format!("final-bad-{index}"), cue);
            assert!(
                verify_final_layout(scratch.path()).is_err(),
                "case {index} must be refused"
            );
        }
    }

    #[test]
    fn final_layout_rejects_a_cue_that_only_resolved_through_a_symlink() {
        let scratch = Scratch::new("final-alias");
        let bin = scratch.path().join("disc.bin");
        fs::write(&bin, vec![0_u8; 2 * 2352]).expect("bin");
        std::os::unix::fs::symlink(&bin, scratch.path().join("alias.bin")).expect("symlink");
        let toc = scratch.path().join("disc.toc");
        fs::write(&toc, "TRACK AUDIO\nFILE \"disc.bin\" 0 00:00:02\n").expect("toc");
        let cue = scratch.path().join("disc.cue");
        fs::write(
            &cue,
            "FILE \"alias.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n",
        )
        .expect("cue");
        // The alias resolves inside the work directory ...
        validate_cue(&toc, &cue, &bin).expect("alias resolves in the work directory");
        // ... but the committed CUE must stand on its own.
        assert!(verify_final_layout(scratch.path()).is_err());
    }

    #[test]
    fn moved_final_cue_remains_inspectable() {
        let scratch = Scratch::new("final-move");
        let stage = scratch.path().join("stage");
        fs::create_dir(&stage).expect("stage");
        fs::write(stage.join("disc.bin"), vec![0_u8; 2 * 2352]).expect("bin");
        fs::write(stage.join("disc.cue"), AUDIO_ONLY_CUE).expect("cue");
        verify_final_layout(&stage).expect("valid");
        let moved = scratch.path().join("moved");
        fs::rename(&stage, &moved).expect("move");
        let analysis = analyze_cue(&moved.join("disc.cue")).expect("inspect after move");
        assert_eq!(analysis.media_type, MediaType::CdDa);
    }

    #[test]
    fn subchannel_track_modes_are_rejected_for_cue() {
        assert!(TrackFormat::from_toc("AUDIO RW").is_err());
        assert!(TrackFormat::from_toc("MODE1_RAW RW_RAW").is_err());
        assert!(TrackFormat::from_toc("AUDIO").is_ok());
        assert!(TrackFormat::from_toc("MODE2_RAW").is_ok());
    }

    #[test]
    fn subchannel_with_cue_output_is_rejected_before_the_backend() {
        let scratch = Scratch::new("cue-subchannel");
        // The backend would fail if it were reached: this test proves the
        // subchannel combination is rejected before any backend work.
        let dumper = CdrdaoDumper::new(fake_cdrdao(&fixtures().failure)).expect("dumper");
        let output = scratch.path().join("out");
        let policy = OutputPolicy::new([scratch.path().to_path_buf()]);
        let request = DumpRequest::new("/dev/sr0", &output)
            .with_format(DumpFormat::BinCue)
            .with_options(DumpOptions::new().with_subchannel(true));
        let error = dumper
            .dump(&request, &policy, &mut |_| {})
            .expect_err("must reject");
        assert_eq!(error.code(), ErrorCode::Unsupported);
        assert!(
            error.message().contains("subchannel"),
            "expected the early subchannel rejection, got {}",
            error.message()
        );
        assert!(!output.exists());
        let leftovers: Vec<String> = fs::read_dir(scratch.path())
            .expect("read dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .filter(|name| name.starts_with("opd-work-"))
            .collect();
        assert!(
            leftovers.is_empty(),
            "no work directory may be created: {leftovers:?}"
        );
    }
}
