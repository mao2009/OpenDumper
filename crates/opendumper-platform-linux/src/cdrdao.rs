//! cdrdao integration: the first practical dumping backend.
//!
//! cdrdao does the optical reading. This adapter only detects the tool, builds
//! an argument array, runs it through the safe process runner, validates the
//! TOC and referenced data files, and commits the artifact without overwriting.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use opendumper_app::{
    CancelToken, CommandSpec, DiscDumper, DumpProgress, DumpRequest, DumpResult, ExecutablePolicy,
    OutputPolicy, ProcessLimits, ProcessOutput, ProcessRunner, ResolvedExecutable, plan_output,
    run_checked,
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
            runner,
            version,
        })
    }

    /// Detected cdrdao version string.
    #[must_use]
    pub fn version(&self) -> &str {
        &self.version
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
    fn dump(
        &self,
        request: &DumpRequest,
        policy: &OutputPolicy,
        progress: &mut dyn FnMut(DumpProgress),
    ) -> Result<DumpResult, OpenDumperError> {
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
                let data_sha256 = sha256(&validated_data)?;
                progress(DumpProgress::ArtifactValidated {
                    track_count,
                    data_bytes,
                });
                if let Err(error) = work.commit_directory(work.path(), &plan) {
                    work.keep();
                    return Err(error);
                }
                progress(DumpProgress::Committed {
                    path: plan.path().to_path_buf(),
                });
                let mut limitations = vec![
                    "backend exit and TOC/data consistency only; no C2, audio offset or Redump verification".to_string(),
                    "quality is READ_COMPLETE, not VERIFIED".to_string(),
                ];
                if options.read_subchannel() {
                    limitations.push("subchannel was requested but not validated".to_string());
                }
                Ok(DumpResult {
                    backend: "cdrdao".to_string(),
                    backend_version: self.version.clone(),
                    toc_path: plan.path().join("disc.toc"),
                    data_path: plan.path().join("disc.bin"),
                    track_count,
                    data_bytes,
                    data_sha256,
                    quality: QualityState::ReadComplete,
                    limitations,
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
    let mut track_count = 0_usize;
    let mut references = 0_usize;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with("TRACK ") {
            track_count += 1;
        }
        // cdrdao emits FILE for audio and DATAFILE for data tracks, often
        // repeating the same image with byte offsets.
        let Some(rest) = line
            .strip_prefix("DATAFILE ")
            .or_else(|| line.strip_prefix("FILE "))
        else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(rest) = rest.strip_prefix('"') else {
            return Err(invalid("TOC data reference is not quoted"));
        };
        let Some(end) = rest.find('"') else {
            return Err(invalid("TOC data reference is not terminated"));
        };
        let name = Path::new(&rest[..end]);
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
        if !path.starts_with(&base) {
            return Err(invalid("TOC data reference escapes the work directory"));
        }
        if path != expected_data {
            return Err(invalid("TOC references an unexpected data file"));
        }
        references += 1;
    }
    if track_count == 0 {
        return Err(invalid("TOC contains no tracks"));
    }
    if references == 0 {
        return Err(invalid("TOC references no data file"));
    }
    let data_bytes = fs::metadata(&expected_data)?.len();
    if data_bytes == 0 {
        return Err(invalid("TOC data file is empty"));
    }
    // We always ask cdrdao for raw sectors.
    if !data_bytes.is_multiple_of(2352) {
        return Err(invalid("raw data size is not 2352-byte aligned"));
    }
    let minimum = u64::try_from(track_count)
        .unwrap_or(u64::MAX)
        .saturating_mul(2352);
    if data_bytes < minimum {
        return Err(invalid("data is too small for the number of tracks"));
    }
    Ok((track_count, data_bytes, expected_data))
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
    use opendumper_app::DumpOptions;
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
        assert!(result.toc_path.is_file());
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
}
