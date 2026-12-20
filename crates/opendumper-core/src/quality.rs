//! Read-quality model.
//!
//! Quality describes the trustworthiness of the data, independently of the
//! job lifecycle ([`crate::job::JobState`]). A finished job is not a verified
//! dump, and matching reads are not proof of authenticity.
//!
//! The state names and conditions are **provisional** until the Owner confirms
//! them (OD-012).

use serde::{Deserialize, Serialize};

/// Quality of the produced data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum QualityState {
    /// No quality evidence was collected, or the result is not usable.
    Unknown,
    /// The backend completed and the basic artifact checks passed.
    ///
    /// This does **not** guarantee that every sector is correct, that no C2
    /// errors exist, that subchannel content is valid, or that the data matches
    /// an external reference.
    ReadComplete,
    /// Independent reads agreed with each other, but no trusted external
    /// reference was checked.
    Consistent,
    /// The whole media matched an external trusted reference.
    Verified,
    /// Some information could not be obtained, or a documented fallback was
    /// used. This must be accompanied by limitations.
    Degraded,
}

impl QualityState {
    /// Stable string form used in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::ReadComplete => "READ_COMPLETE",
            Self::Consistent => "CONSISTENT",
            Self::Verified => "VERIFIED",
            Self::Degraded => "DEGRADED",
        }
    }

    /// Whether this state claims that the dump is trustworthy without caveats.
    #[must_use]
    pub const fn is_trusted(self) -> bool {
        matches!(self, Self::Verified)
    }

    /// Whether the state needs explicit limitations to be honest.
    #[must_use]
    pub const fn requires_limitations(self) -> bool {
        matches!(self, Self::Unknown | Self::Degraded)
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
    fn unknown_and_degraded_require_limitations() {
        assert!(QualityState::Unknown.requires_limitations());
        assert!(QualityState::Degraded.requires_limitations());
        assert!(!QualityState::Consistent.requires_limitations());
    }

    #[test]
    fn state_strings_are_stable() {
        assert_eq!(QualityState::ReadComplete.as_str(), "READ_COMPLETE");
        assert_eq!(QualityState::Degraded.as_str(), "DEGRADED");
    }
}
