//! Job lifecycle.
//!
//! A job state describes what happened to the *process* of dumping. It says
//! nothing about whether the resulting data is trustworthy: that is a separate
//! [`crate::quality::QualityState`]. A `Completed` job may still hold
//! `Unknown` or `Degraded` quality. The state names are provisional until the
//! Owner confirms them (OD-012).

use serde::{Deserialize, Serialize};

/// Lifecycle state of a dump, verify or conversion job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JobState {
    /// Accepted but not started.
    Queued,
    /// Work is in progress.
    Running,
    /// The worker stopped after doing what it could. Quality is reported
    /// separately and is not implied.
    Completed,
    /// The worker could not finish because of an error.
    Failed,
    /// A cancellation request was honoured.
    Cancelled,
    /// The worker stopped unexpectedly and left resumable state.
    Interrupted,
}

impl JobState {
    /// Stable string form used in CLI/MCP output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "QUEUED",
            Self::Running => "RUNNING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
            Self::Interrupted => "INTERRUPTED",
        }
    }

    /// Whether no further transition is expected without a new job.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    /// Whether this state can move to `next`.
    ///
    /// `Interrupted` is resumable. `Completed` is terminal even when quality is
    /// poor; a new job is required to re-read the media.
    #[must_use]
    pub const fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Queued, Self::Running | Self::Cancelled)
                | (
                    Self::Running,
                    Self::Completed | Self::Failed | Self::Cancelled | Self::Interrupted
                )
                | (
                    Self::Interrupted,
                    Self::Running | Self::Failed | Self::Cancelled
                )
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_is_terminal() {
        assert!(JobState::Completed.is_terminal());
        assert!(!JobState::Completed.can_transition_to(JobState::Running));
    }

    #[test]
    fn interrupted_is_resumable() {
        assert!(!JobState::Interrupted.is_terminal());
        assert!(JobState::Interrupted.can_transition_to(JobState::Running));
    }

    #[test]
    fn queued_cannot_complete_without_running() {
        assert!(!JobState::Queued.can_transition_to(JobState::Completed));
    }

    #[test]
    fn completed_job_does_not_imply_verified_quality() {
        // Type-level separation: quality is a different value entirely.
        let job = JobState::Completed;
        assert_eq!(job.as_str(), "COMPLETED");
    }
}
