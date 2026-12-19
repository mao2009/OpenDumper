//! Linux implementation of safe external process execution.
//!
//! The executable is always launched directly (never through a shell) in its
//! own process group. Both output pipes are drained concurrently so a child
//! cannot deadlock on a full pipe. Timeout and cancellation terminate the whole
//! group and wait until it is gone.

use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use nix::errno::Errno;
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;
use opendumper_app::{
    CancelToken, CommandSpec, ExitStatusInfo, ProcessLimits, ProcessOutput, ProcessRunner,
};
use opendumper_core::{ErrorCode, OpenDumperError};

const POLL_INTERVAL: Duration = Duration::from_millis(10);
const GROUP_GRACE: Duration = Duration::from_secs(2);
const POST_STOP_READ_BUDGET: u32 = 64;

/// Linux process runner.
#[derive(Debug, Clone, Copy, Default)]
pub struct LinuxProcessRunner;

impl ProcessRunner for LinuxProcessRunner {
    #[allow(clippy::too_many_lines)] // One linear sequence: spawn, drain, wait, kill, join.
    fn run(
        &self,
        spec: &CommandSpec,
        limits: ProcessLimits,
        cancel: &CancelToken,
    ) -> Result<ProcessOutput, OpenDumperError> {
        let mut command = Command::new(spec.program());
        command
            .args(spec.arguments())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Own process group: the child and all descendants share the id.
            .process_group(0);
        if let Some(cwd) = spec.working_directory() {
            command.current_dir(cwd);
        }
        for (key, value) in spec.environment() {
            command.env(key, value);
        }

        if cancel.is_cancelled() {
            return Ok(ProcessOutput::new(
                ExitStatusInfo {
                    code: None,
                    signal: None,
                    success: false,
                },
                Vec::new(),
                Vec::new(),
                false,
                true,
                false,
            )
            .with_group_terminated(true));
        }
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                OpenDumperError::new(ErrorCode::InvalidArgument, "executable does not exist")
            } else {
                OpenDumperError::from(error)
            }
        })?;
        let pgid = i32::try_from(child.id()).map_err(|_| {
            OpenDumperError::new(ErrorCode::Internal, "child pid does not fit in i32")
        })?;

        let Some(stdout) = child.stdout.take() else {
            terminate_group(pgid, &mut child);
            let _ = child.wait();
            return Err(OpenDumperError::new(
                ErrorCode::Internal,
                "stdout pipe missing",
            ));
        };
        let Some(stderr) = child.stderr.take() else {
            terminate_group(pgid, &mut child);
            let _ = child.wait();
            return Err(OpenDumperError::new(
                ErrorCode::Internal,
                "stderr pipe missing",
            ));
        };
        if let Err(error) = set_nonblocking(&stdout) {
            terminate_group(pgid, &mut child);
            let _ = child.wait();
            return Err(error);
        }
        if let Err(error) = set_nonblocking(&stderr) {
            terminate_group(pgid, &mut child);
            let _ = child.wait();
            return Err(error);
        }
        let cap = limits.max_output_bytes();
        let stop = Arc::new(AtomicBool::new(false));
        let stdout_stop = Arc::clone(&stop);
        let stderr_stop = Arc::clone(&stop);
        let stdout_reader = thread::spawn(move || read_limited(stdout, cap, &stdout_stop));
        let stderr_reader = thread::spawn(move || read_limited(stderr, cap, &stderr_stop));

        let deadline = Instant::now()
            .checked_add(limits.timeout())
            .ok_or_else(|| {
                OpenDumperError::new(ErrorCode::InvalidArgument, "timeout is too large")
            })?;
        let mut timed_out = false;
        let mut cancelled = false;
        let status_result = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {}
                Err(error) => {
                    terminate_group(pgid, &mut child);
                    let _ = child.wait();
                    break Err(OpenDumperError::from(error));
                }
            }
            if cancel.is_cancelled() {
                cancelled = true;
                terminate_group(pgid, &mut child);
                break child.wait().map_err(OpenDumperError::from);
            }
            if Instant::now() >= deadline {
                timed_out = true;
                terminate_group(pgid, &mut child);
                break child.wait().map_err(OpenDumperError::from);
            }
            thread::sleep(POLL_INTERVAL);
        };
        let status = match status_result {
            Ok(status) => status,
            Err(error) => {
                stop.store(true, Ordering::SeqCst);
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(error);
            }
        };

        // Even after a normal exit, descendants must not survive. Kill the
        // group and wait until the kernel reports it gone.
        let group_terminated = reap_group(pgid);
        // Let readers exit even if a session-escaping descendant still holds a
        // pipe open. Non-blocking reads make this bounded.
        stop.store(true, Ordering::SeqCst);

        let (stdout, stdout_truncated) = stdout_reader
            .join()
            .map_err(|_| OpenDumperError::new(ErrorCode::Internal, "stdout reader panicked"))?
            .map_err(OpenDumperError::from)?;
        let (stderr, stderr_truncated) = stderr_reader
            .join()
            .map_err(|_| OpenDumperError::new(ErrorCode::Internal, "stderr reader panicked"))?
            .map_err(OpenDumperError::from)?;

        Ok(ProcessOutput::new(
            exit_info(status),
            stdout,
            stderr,
            timed_out,
            cancelled,
            stdout_truncated || stderr_truncated,
        )
        .with_group_terminated(group_terminated))
    }
}

fn terminate_group(pgid: i32, child: &mut Child) {
    // SIGKILL cannot be ignored. ESRCH means the group is already gone.
    let _ = killpg(Pid::from_raw(pgid), Signal::SIGKILL);
    let _ = child.kill();
}

/// Poll until the process group is gone.
///
/// Residual risk: after the leader is reaped, the kernel may in principle
/// reuse its pid/pgid before this probe. The window is tiny but not zero;
/// closing it fully needs `waitid(WNOWAIT)` and is tracked for Issue #9.
fn reap_group(pgid: i32) -> bool {
    let deadline = Instant::now() + GROUP_GRACE;
    loop {
        if matches!(
            killpg(Pid::from_raw(pgid), Signal::SIGKILL),
            Err(Errno::ESRCH)
        ) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn set_nonblocking(fd: impl AsFd) -> Result<(), OpenDumperError> {
    let flags = fcntl(&fd, FcntlArg::F_GETFL).map_err(|error| {
        OpenDumperError::new(ErrorCode::Io, format!("cannot read pipe flags: {error}"))
    })?;
    let flags = OFlag::from_bits_truncate(flags) | OFlag::O_NONBLOCK;
    fcntl(&fd, FcntlArg::F_SETFL(flags)).map_err(|error| {
        OpenDumperError::new(
            ErrorCode::Io,
            format!("cannot set non-blocking pipe: {error}"),
        )
    })?;
    Ok(())
}

fn read_limited(
    mut reader: impl Read,
    cap: usize,
    stop: &AtomicBool,
) -> std::io::Result<(Vec<u8>, bool)> {
    let mut collected = Vec::new();
    let mut truncated = false;
    let mut buffer = [0_u8; 8192];
    // After the stop flag is set, keep draining briefly so already-buffered
    // output is not lost, but bound the work in case an escaped descendant
    // keeps writing forever.
    let mut post_stop_reads = 0_u32;
    loop {
        let stopping = stop.load(Ordering::SeqCst);
        if stopping && post_stop_reads >= POST_STOP_READ_BUDGET {
            truncated = true;
            break;
        }
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                if stopping {
                    post_stop_reads += 1;
                }
                if collected.len() < cap {
                    let take = (cap - collected.len()).min(read);
                    collected.extend_from_slice(&buffer[..take]);
                    if take < read {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                if stopping {
                    break;
                }
                thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(error),
        }
    }
    Ok((collected, truncated))
}

fn exit_info(status: ExitStatus) -> ExitStatusInfo {
    ExitStatusInfo {
        code: status.code(),
        signal: status.signal(),
        success: status.success(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendumper_app::ExecutablePolicy;
    use std::path::PathBuf;

    fn spec(program: impl AsRef<std::path::Path>) -> CommandSpec {
        let program = program.as_ref();
        let policy = ExecutablePolicy::new([program.to_path_buf()]);
        CommandSpec::new(
            policy
                .resolve(program)
                .expect("test executable must be resolvable"),
        )
    }

    fn limits(timeout: Duration) -> ProcessLimits {
        ProcessLimits::new(timeout, 1024 * 1024).expect("valid limits")
    }

    fn echo() -> PathBuf {
        std::fs::canonicalize("/bin/echo").expect("echo")
    }

    fn sleep() -> PathBuf {
        std::fs::canonicalize("/bin/sleep").expect("sleep")
    }

    #[test]
    fn runs_successfully_and_captures_stdout() {
        let runner = LinuxProcessRunner;
        let spec = spec(echo()).arg("hello").arg("a b; rm -rf /");
        let output = runner
            .run(&spec, limits(Duration::from_secs(5)), &CancelToken::new())
            .expect("run echo");
        assert!(output.is_success());
        assert!(output.group_terminated());
        assert_eq!(
            String::from_utf8_lossy(output.stdout()).trim(),
            "hello a b; rm -rf /"
        );
        assert_eq!(output.stderr(), b"");
    }

    #[test]
    fn distinguishes_non_zero_exit() {
        let runner = LinuxProcessRunner;
        let false_path = std::fs::canonicalize("/bin/false").expect("false");
        let spec = spec(false_path);
        let output = runner
            .run(&spec, limits(Duration::from_secs(5)), &CancelToken::new())
            .expect("run false");
        assert!(!output.is_success());
        assert_eq!(output.status().code, Some(1));
        assert!(output.group_terminated());
    }

    #[test]
    fn timeout_kills_the_group_and_reports_it() {
        let runner = LinuxProcessRunner;
        let spec = spec(sleep()).arg("30");
        let started = Instant::now();
        let output = runner
            .run(
                &spec,
                limits(Duration::from_millis(200)),
                &CancelToken::new(),
            )
            .expect("run sleep");
        assert!(output.timed_out());
        assert!(!output.is_success());
        assert!(output.status().signal.is_some());
        assert!(output.group_terminated(), "process group must be gone");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn cancellation_kills_the_group_and_reports_it() {
        let runner = LinuxProcessRunner;
        let cancel = CancelToken::new();
        cancel.cancel();
        let spec = spec(sleep()).arg("30");
        let started = Instant::now();
        let output = runner
            .run(&spec, limits(Duration::from_secs(30)), &cancel)
            .expect("run sleep");
        assert!(output.cancelled());
        assert!(!output.is_success());
        assert!(output.group_terminated());
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn large_stdout_is_drained_and_capped() {
        let runner = LinuxProcessRunner;
        let yes = std::fs::canonicalize("/usr/bin/yes").expect("yes");
        let spec = spec(yes);
        let output = runner
            .run(
                &spec,
                ProcessLimits::new(Duration::from_millis(300), 4096).expect("limits"),
                &CancelToken::new(),
            )
            .expect("run yes");
        assert!(output.output_truncated());
        assert!(output.stdout().len() <= 4096);
        assert!(output.group_terminated());
    }

    #[test]
    fn large_stderr_is_drained_and_capped() {
        let runner = LinuxProcessRunner;
        let ls = std::fs::canonicalize("/bin/ls").expect("ls");
        let mut spec = spec(ls);
        for _ in 0..200 {
            spec = spec.arg("/definitely/missing/opendumper");
        }
        let output = runner
            .run(
                &spec,
                ProcessLimits::new(Duration::from_secs(5), 4096).expect("limits"),
                &CancelToken::new(),
            )
            .expect("run ls");
        assert!(!output.is_success());
        assert!(output.output_truncated());
        assert!(output.stderr().len() <= 4096);
        assert!(output.group_terminated());
    }

    #[test]
    fn descendant_process_is_terminated_with_the_group() {
        let runner = LinuxProcessRunner;
        let timeout_bin = std::fs::canonicalize("/usr/bin/timeout").expect("timeout");
        let sleep_bin = std::fs::canonicalize("/usr/bin/sleep").expect("sleep");
        let spec = spec(timeout_bin).arg("30").arg(sleep_bin).arg("30");
        let output = runner
            .run(
                &spec,
                limits(Duration::from_millis(200)),
                &CancelToken::new(),
            )
            .expect("run timeout");
        assert!(output.timed_out());
        assert!(
            output.group_terminated(),
            "timeout and its sleep child must be gone"
        );
    }
}
