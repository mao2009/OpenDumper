//! Safe external process contracts.
//!
//! OS-specific spawning lives in a platform crate. This module defines the
//! allowlist, command shape, cancellation, limits and result types shared by
//! CLI and MCP.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use opendumper_core::{ErrorCode, OpenDumperError};

/// Allowlist of executables that may be launched.
///
/// The list is trusted configuration. A caller-supplied path is never added to
/// it. Matching is done on canonical absolute paths, not string prefixes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExecutablePolicy {
    allowed: Vec<PathBuf>,
}

impl ExecutablePolicy {
    /// Create a policy. An empty policy allows nothing.
    #[must_use]
    pub fn new(allowed: impl IntoIterator<Item = PathBuf>) -> Self {
        Self {
            allowed: allowed.into_iter().collect(),
        }
    }

    /// Resolve and validate a requested executable.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidArgument`] for a relative path, a missing
    /// file, a non-executable file, or a path outside the allowlist.
    pub fn resolve(&self, requested: &Path) -> Result<ResolvedExecutable, OpenDumperError> {
        if !requested.is_absolute() {
            return Err(invalid("executable path must be absolute"));
        }
        if self.allowed.is_empty() {
            return Err(invalid("no executables are allowed"));
        }
        let canonical = std::fs::canonicalize(requested).map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                invalid("executable does not exist")
            } else {
                OpenDumperError::from(error)
            }
        })?;
        let metadata = std::fs::metadata(&canonical)?;
        if !metadata.is_file() {
            return Err(invalid("executable is not a regular file"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if metadata.permissions().mode() & 0o111 == 0 {
                return Err(invalid("file is not executable"));
            }
        }
        for allowed in &self.allowed {
            if std::fs::canonicalize(allowed).is_ok_and(|allowed| allowed == canonical) {
                return Ok(ResolvedExecutable(canonical));
            }
        }
        Err(invalid("executable is not in the allowlist"))
    }
}

/// An executable that passed [`ExecutablePolicy`].
///
/// The field is private and there is no public constructor: only the policy
/// can produce one, so the allowlist cannot be bypassed by building a
/// [`CommandSpec`] from an arbitrary path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedExecutable(PathBuf);

impl ResolvedExecutable {
    /// Canonical executable path.
    #[must_use]
    pub fn as_path(&self) -> &Path {
        &self.0
    }
}

/// A command to execute directly, never through a shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    program: ResolvedExecutable,
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    env: BTreeMap<OsString, OsString>,
}

impl CommandSpec {
    /// Create a command for an already-resolved executable.
    #[must_use]
    pub fn new(program: ResolvedExecutable) -> Self {
        Self {
            program,
            args: Vec::new(),
            cwd: None,
            env: BTreeMap::new(),
        }
    }

    /// Append one argument verbatim (no shell parsing).
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// Append several arguments.
    #[must_use]
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args.extend(args.into_iter().map(Into::into));
        self
    }

    /// Set the working directory.
    #[must_use]
    pub fn cwd(mut self, cwd: impl Into<PathBuf>) -> Self {
        self.cwd = Some(cwd.into());
        self
    }

    /// Set one environment variable for the child.
    #[must_use]
    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Executable.
    #[must_use]
    pub fn program(&self) -> &Path {
        self.program.as_path()
    }

    /// Arguments.
    #[must_use]
    pub fn arguments(&self) -> &[OsString] {
        &self.args
    }

    /// Working directory.
    #[must_use]
    pub fn working_directory(&self) -> Option<&Path> {
        self.cwd.as_deref()
    }

    /// Extra environment.
    #[must_use]
    pub fn environment(&self) -> &BTreeMap<OsString, OsString> {
        &self.env
    }
}

/// Cooperative cancellation token.
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    /// Create a token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Request cancellation.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    /// Whether cancellation was requested.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// Resource limits for one process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessLimits {
    timeout: Duration,
    max_output_bytes: usize,
}

impl ProcessLimits {
    /// Create limits.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidArgument`] for a zero timeout or zero
    /// output limit.
    pub fn new(timeout: Duration, max_output_bytes: usize) -> Result<Self, OpenDumperError> {
        if timeout.is_zero() {
            return Err(invalid("timeout must be greater than zero"));
        }
        if max_output_bytes == 0 {
            return Err(invalid("output limit must be greater than zero"));
        }
        Ok(Self {
            timeout,
            max_output_bytes,
        })
    }

    /// Deadline.
    #[must_use]
    pub const fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Per-stream output cap.
    #[must_use]
    pub const fn max_output_bytes(&self) -> usize {
        self.max_output_bytes
    }
}

impl Default for ProcessLimits {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(60),
            max_output_bytes: 8 * 1024 * 1024,
        }
    }
}

/// Exit information, including a signal when the process was killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitStatusInfo {
    /// Exit code when the process exited normally.
    pub code: Option<i32>,
    /// Signal number when the process was terminated by a signal.
    pub signal: Option<i32>,
    /// Whether the process reported success.
    pub success: bool,
}

/// Result of one external process.
///
/// The boolean flags are independent facts (timeout, cancellation, truncation,
/// group termination); an enum would not make illegal combinations impossible.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug)]
pub struct ProcessOutput {
    status: ExitStatusInfo,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    timed_out: bool,
    cancelled: bool,
    output_truncated: bool,
    group_terminated: bool,
}

impl ProcessOutput {
    /// Record a result.
    #[must_use]
    pub fn new(
        status: ExitStatusInfo,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
        timed_out: bool,
        cancelled: bool,
        output_truncated: bool,
    ) -> Self {
        Self {
            status,
            stdout,
            stderr,
            timed_out,
            cancelled,
            output_truncated,
            group_terminated: false,
        }
    }

    /// Record whether the whole process group was confirmed gone.
    #[must_use]
    pub fn with_group_terminated(mut self, terminated: bool) -> Self {
        self.group_terminated = terminated;
        self
    }

    /// Exit information.
    #[must_use]
    pub const fn status(&self) -> ExitStatusInfo {
        self.status
    }

    /// Captured stdout.
    #[must_use]
    pub fn stdout(&self) -> &[u8] {
        &self.stdout
    }

    /// Captured stderr.
    #[must_use]
    pub fn stderr(&self) -> &[u8] {
        &self.stderr
    }

    /// Whether the deadline was reached.
    #[must_use]
    pub const fn timed_out(&self) -> bool {
        self.timed_out
    }

    /// Whether cancellation was honoured.
    #[must_use]
    pub const fn cancelled(&self) -> bool {
        self.cancelled
    }

    /// Whether either stream hit the output cap.
    #[must_use]
    pub const fn output_truncated(&self) -> bool {
        self.output_truncated
    }

    /// Whether the process group was confirmed terminated.
    #[must_use]
    pub const fn group_terminated(&self) -> bool {
        self.group_terminated
    }

    /// True only for a normal, successful exit that was neither timed out,
    /// cancelled nor truncated, and whose process group was confirmed gone.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status.success
            && !self.timed_out
            && !self.cancelled
            && !self.output_truncated
            && self.group_terminated
    }
}

/// Platform implementation of process execution.
pub trait ProcessRunner {
    /// Run one process.
    ///
    /// # Errors
    ///
    /// Returns an error when the process cannot be started, or when the
    /// platform cannot manage it safely.
    fn run(
        &self,
        spec: &CommandSpec,
        limits: ProcessLimits,
        cancel: &CancelToken,
    ) -> Result<ProcessOutput, OpenDumperError>;
}

/// Hook that validates produced artifacts before a run is accepted.
pub trait OutputValidator {
    /// Validate the output.
    ///
    /// # Errors
    ///
    /// Returns an error when the artifact is missing, incomplete or invalid.
    fn validate(&self, output: &ProcessOutput) -> Result<(), OpenDumperError>;
}

impl<F> OutputValidator for F
where
    F: Fn(&ProcessOutput) -> Result<(), OpenDumperError>,
{
    fn validate(&self, output: &ProcessOutput) -> Result<(), OpenDumperError> {
        self(output)
    }
}

/// A checked process failure that keeps the output for partial-artifact
/// handling.
#[derive(Debug)]
pub struct CheckedProcessError {
    output: Box<ProcessOutput>,
    error: OpenDumperError,
}

impl CheckedProcessError {
    /// The process output (may contain partial data).
    #[must_use]
    pub const fn output(&self) -> &ProcessOutput {
        &self.output
    }

    /// The failure reason.
    #[must_use]
    pub const fn error(&self) -> &OpenDumperError {
        &self.error
    }
}

/// Run a process and accept it only when it exited successfully and the
/// validator accepted the artifact.
///
/// A zero exit code alone is never enough.
///
/// # Errors
///
/// Returns [`CheckedProcessError`] for timeout, cancellation, a non-zero exit,
/// truncated output, or validation failure. The output is retained.
pub fn run_checked(
    runner: &dyn ProcessRunner,
    spec: &CommandSpec,
    limits: ProcessLimits,
    cancel: &CancelToken,
    validator: &dyn OutputValidator,
) -> Result<ProcessOutput, CheckedProcessError> {
    let output = match runner.run(spec, limits, cancel) {
        Ok(output) => output,
        Err(error) => {
            return Err(CheckedProcessError {
                output: Box::new(ProcessOutput::new(
                    ExitStatusInfo {
                        code: None,
                        signal: None,
                        success: false,
                    },
                    Vec::new(),
                    Vec::new(),
                    false,
                    false,
                    false,
                )),
                error,
            });
        }
    };

    let failure = if output.timed_out() {
        Some(OpenDumperError::new(
            ErrorCode::Io,
            "external process timed out",
        ))
    } else if output.cancelled() {
        Some(OpenDumperError::new(
            ErrorCode::Io,
            "external process was cancelled",
        ))
    } else if output.output_truncated() {
        Some(OpenDumperError::new(
            ErrorCode::Io,
            "external process output exceeded the limit",
        ))
    } else if !output.group_terminated() {
        Some(OpenDumperError::new(
            ErrorCode::Io,
            "external process group could not be terminated",
        ))
    } else if !output.status().success {
        Some(OpenDumperError::new(
            ErrorCode::Io,
            format!(
                "external process failed (code={:?}, signal={:?})",
                output.status().code,
                output.status().signal
            ),
        ))
    } else {
        None
    };
    if let Some(error) = failure {
        return Err(CheckedProcessError {
            output: Box::new(output),
            error,
        });
    }

    match validator.validate(&output) {
        Ok(()) => Ok(output),
        Err(error) => Err(CheckedProcessError {
            output: Box::new(output),
            error,
        }),
    }
}

fn invalid(message: &str) -> OpenDumperError {
    OpenDumperError::new(ErrorCode::InvalidArgument, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(path: &str) -> ResolvedExecutable {
        ExecutablePolicy::new([PathBuf::from(path)])
            .resolve(Path::new(path))
            .expect("test executable")
    }

    struct FakeRunner(Result<ProcessOutput, ErrorCode>);

    impl ProcessRunner for FakeRunner {
        fn run(
            &self,
            _spec: &CommandSpec,
            _limits: ProcessLimits,
            _cancel: &CancelToken,
        ) -> Result<ProcessOutput, OpenDumperError> {
            match &self.0 {
                Ok(output) => Ok(ProcessOutput::new(
                    output.status(),
                    output.stdout().to_vec(),
                    output.stderr().to_vec(),
                    output.timed_out(),
                    output.cancelled(),
                    output.output_truncated(),
                )
                .with_group_terminated(output.group_terminated())),
                Err(code) => Err(OpenDumperError::new(*code, "fake")),
            }
        }
    }

    fn success_output() -> ProcessOutput {
        ProcessOutput::new(
            ExitStatusInfo {
                code: Some(0),
                signal: None,
                success: true,
            },
            b"out".to_vec(),
            b"err".to_vec(),
            false,
            false,
            false,
        )
        .with_group_terminated(true)
    }

    #[test]
    fn rejects_relative_executable() {
        let policy = ExecutablePolicy::new([PathBuf::from("/bin/echo")]);
        let error = policy.resolve(Path::new("echo")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn rejects_executable_outside_allowlist() {
        let policy = ExecutablePolicy::new([PathBuf::from("/bin/echo")]);
        let error = policy.resolve(Path::new("/bin/sleep")).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn rejects_missing_executable() {
        let policy = ExecutablePolicy::new([PathBuf::from("/bin/echo")]);
        let error = policy
            .resolve(Path::new("/nonexistent/opd-tool"))
            .unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn accepts_allowed_executable() {
        let policy = ExecutablePolicy::new([PathBuf::from("/bin/echo")]);
        assert!(policy.resolve(Path::new("/bin/echo")).is_ok());
    }

    #[test]
    fn empty_allowlist_allows_nothing() {
        let policy = ExecutablePolicy::default();
        assert!(policy.resolve(Path::new("/bin/echo")).is_err());
    }

    #[test]
    fn command_spec_preserves_arguments_verbatim() {
        let spec = CommandSpec::new(resolved("/bin/echo"))
            .arg("a b")
            .arg("; rm -rf /")
            .env("LC_ALL", "C");
        assert_eq!(spec.arguments().len(), 2);
        assert_eq!(spec.arguments()[1], "; rm -rf /");
        assert_eq!(
            spec.environment().get(&OsString::from("LC_ALL")).unwrap(),
            "C"
        );
    }

    #[test]
    fn zero_limits_are_rejected() {
        assert!(ProcessLimits::new(Duration::ZERO, 1).is_err());
        assert!(ProcessLimits::new(Duration::from_secs(1), 0).is_err());
    }

    #[test]
    fn checked_run_rejects_non_zero_exit() {
        let runner = FakeRunner(Ok(ProcessOutput::new(
            ExitStatusInfo {
                code: Some(1),
                signal: None,
                success: false,
            },
            Vec::new(),
            Vec::new(),
            false,
            false,
            false,
        )));
        let spec = CommandSpec::new(resolved("/bin/false"));
        let result = run_checked(
            &runner,
            &spec,
            ProcessLimits::default(),
            &CancelToken::new(),
            &|_: &ProcessOutput| Ok(()),
        );
        assert!(result.is_err());
    }

    #[test]
    fn checked_run_rejects_validation_failure_even_on_exit_zero() {
        let runner = FakeRunner(Ok(success_output()));
        let spec = CommandSpec::new(resolved("/bin/echo"));
        let result = run_checked(
            &runner,
            &spec,
            ProcessLimits::default(),
            &CancelToken::new(),
            &|_: &ProcessOutput| Err(OpenDumperError::new(ErrorCode::Io, "artifact incomplete")),
        );
        assert!(result.is_err());
    }

    #[test]
    fn checked_run_accepts_success_and_valid_artifact() {
        let runner = FakeRunner(Ok(success_output()));
        let spec = CommandSpec::new(resolved("/bin/echo"));
        let output = run_checked(
            &runner,
            &spec,
            ProcessLimits::default(),
            &CancelToken::new(),
            &|_: &ProcessOutput| Ok(()),
        )
        .expect("valid run");
        assert_eq!(output.stdout(), b"out");
        assert_eq!(output.stderr(), b"err");
    }

    #[test]
    fn is_success_requires_group_termination() {
        let output = ProcessOutput::new(
            ExitStatusInfo {
                code: Some(0),
                signal: None,
                success: true,
            },
            Vec::new(),
            Vec::new(),
            false,
            false,
            false,
        );
        assert!(!output.is_success());
        assert!(output.with_group_terminated(true).is_success());
    }

    #[test]
    fn checked_run_rejects_timeout() {
        let runner = FakeRunner(Ok(ProcessOutput::new(
            ExitStatusInfo {
                code: Some(0),
                signal: None,
                success: true,
            },
            Vec::new(),
            Vec::new(),
            true,
            false,
            false,
        )));
        let spec = CommandSpec::new(resolved("/bin/sleep"));
        let result = run_checked(
            &runner,
            &spec,
            ProcessLimits::default(),
            &CancelToken::new(),
            &|_: &ProcessOutput| Ok(()),
        );
        assert!(result.is_err());
    }

    #[test]
    fn cancel_token_is_shared() {
        let token = CancelToken::new();
        let clone = token.clone();
        clone.cancel();
        assert!(token.is_cancelled());
    }
}
