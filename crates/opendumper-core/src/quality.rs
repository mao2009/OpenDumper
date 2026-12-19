//! Read-quality model.
//!
//! The state names are **provisional** until the Owner confirms the definitions
//! in `docs/open-questions.md` (OQ-QUALITY-001). They already encode the core
//! rule: a read is never called verified merely because it succeeded twice.

use serde::{Deserialize, Serialize};

/// Outcome of a dump or verification attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QualityState {
    /// Data matched an external trusted reference for the whole media.
    Verified,
    /// Independent reads agreed with each other, but no trusted reference was
    /// checked.
    Consistent,
    /// Every sector was returned without a reported error, with no further
    /// quality evidence.
    ReadComplete,
    /// Some information could not be obtained, or reads disagreed and were
    /// recovered by a documented fallback.
    Degraded,
    /// The attempt did not produce a usable result.
    Failed,
    /// The attempt was cancelled by the caller.
    Cancelled,
}

impl QualityState {
    /// Stable string form used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "VERIFIED",
            Self::Consistent => "CONSISTENT",
            Self::ReadComplete => "READ_COMPLETE",
            Self::Degraded => "DEGRADED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
        }
    }

    /// Whether this state claims that the dump is trustworthy without caveats.
    #[must_use]
    pub const fn is_trusted(self) -> bool {
        matches!(self, Self::Verified)
    }
}

/// One piece of evidence supporting (or limiting) a quality state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityEvidence {
    /// Short identifier such as `redump-dat` or `double-read`.
    pub kind: String,
    /// Whether the evidence was actually obtained.
    pub obtained: bool,
    /// Human-readable detail. Must not contain guessed data.
    pub detail: String,
}

/// Quality state plus the evidence and limitations behind it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityReport {
    state: QualityState,
    evidence: Vec<QualityEvidence>,
    limitations: Vec<String>,
}

impl QualityReport {
    /// Build a report.
    #[must_use]
    pub fn new(
        state: QualityState,
        evidence: Vec<QualityEvidence>,
        limitations: Vec<String>,
    ) -> Self {
        Self {
            state,
            evidence,
            limitations,
        }
    }

    /// The reported state.
    #[must_use]
    pub const fn state(&self) -> QualityState {
        self.state
    }

    /// Evidence that was obtained or explicitly missed.
    #[must_use]
    pub fn evidence(&self) -> &[QualityEvidence] {
        &self.evidence
    }

    /// Known limitations; an empty list means none were recorded, not that
    /// none exist.
    #[must_use]
    pub fn limitations(&self) -> &[String] {
        &self.limitations
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consistent_is_not_trusted() {
        assert!(!QualityState::Consistent.is_trusted());
        assert!(QualityState::Verified.is_trusted());
    }

    #[test]
    fn state_strings_are_stable() {
        assert_eq!(QualityState::ReadComplete.as_str(), "READ_COMPLETE");
        assert_eq!(QualityState::Degraded.as_str(), "DEGRADED");
    }
}
