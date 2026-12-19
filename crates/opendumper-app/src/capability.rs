//! Capability model for backends, drives, media and environments.
//!
//! Capabilities are *declared* facts with evidence. They are not:
//! - proof that a particular read will succeed,
//! - a job state,
//! - a preservation quality state,
//! - Redump verification or authenticity.
//!
//! A backend that declares support never promotes [`opendumper_core::QualityState`].
//! Quality is decided separately from observed results.

use opendumper_core::{ErrorCode, MediaKind, OpenDumperError, Toc};
use serde::{Deserialize, Serialize};

/// Whether a capability is available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Support {
    /// The capability exists and is usable under the stated conditions.
    Supported,
    /// The capability does not exist.
    Unsupported,
    /// Not determined. Never treated as supported.
    Unknown,
    /// Available only under conditions that must be checked by the caller.
    Conditional,
}

/// Where a capability claim comes from.
///
/// These are ordered from weakest to strongest evidence, but no method
/// promotes a capability automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceSource {
    /// Official documentation or specification.
    OfficialDocumentation,
    /// Source code inspection.
    SourceCode,
    /// The code was built successfully.
    Build,
    /// Verified with synthetic data.
    SyntheticData,
    /// Verified with real media in a named environment.
    RealMedia,
}

/// A reference supporting a capability claim.
///
/// Fields are private and the type is serialize-only, so an empty reference
/// cannot be produced through serde or a struct literal. This enforces the
/// *presence* of a traceable reference; it does not prove its content is true.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Evidence {
    source: EvidenceSource,
    reference: String,
}

impl Evidence {
    /// Create evidence with a non-empty, non-whitespace reference.
    ///
    /// # Errors
    ///
    /// Returns [`ErrorCode::InvalidArgument`] when the reference is empty or
    /// whitespace only.
    pub fn try_new(
        source: EvidenceSource,
        reference: impl Into<String>,
    ) -> Result<Self, OpenDumperError> {
        let reference = reference.into();
        if reference.trim().is_empty() {
            return Err(OpenDumperError::new(
                ErrorCode::InvalidArgument,
                "evidence reference must not be empty",
            ));
        }
        Ok(Self { source, reference })
    }

    /// Evidence class.
    #[must_use]
    pub const fn source(&self) -> EvidenceSource {
        self.source
    }

    /// Stable reference: URL, file and line, command, or environment ID.
    #[must_use]
    pub fn reference(&self) -> &str {
        &self.reference
    }
}

/// One capability with its support state and evidence.
///
/// `Supported` requires at least one evidence item. Fields are private so that
/// this invariant cannot be bypassed by a struct literal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Capability {
    support: Support,
    evidence: Vec<Evidence>,
    note: Option<String>,
}

impl Capability {
    /// Not determined.
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            support: Support::Unknown,
            evidence: Vec::new(),
            note: None,
        }
    }

    /// Supported, with mandatory evidence.
    #[must_use]
    pub fn supported(evidence: Evidence) -> Self {
        Self {
            support: Support::Supported,
            evidence: vec![evidence],
            note: None,
        }
    }

    /// Unsupported, optionally with evidence.
    #[must_use]
    pub fn unsupported(evidence: Option<Evidence>) -> Self {
        Self {
            support: Support::Unsupported,
            evidence: evidence.into_iter().collect(),
            note: None,
        }
    }

    /// Conditionally supported. The condition must be recorded by the caller.
    #[must_use]
    pub fn conditional(condition: impl Into<String>) -> Self {
        Self {
            support: Support::Conditional,
            evidence: Vec::new(),
            note: Some(condition.into()),
        }
    }

    /// Add evidence (for example a later real-media result).
    #[must_use]
    pub fn with_evidence(mut self, evidence: Evidence) -> Self {
        self.evidence.push(evidence);
        self
    }

    /// Support state.
    #[must_use]
    pub const fn support(&self) -> Support {
        self.support
    }

    /// Evidence collected so far.
    #[must_use]
    pub fn evidence(&self) -> &[Evidence] {
        &self.evidence
    }

    /// Optional condition or explanation.
    #[must_use]
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// Whether this capability is declared usable without conditions.
    ///
    /// `Conditional` is deliberately false: the caller must resolve the
    /// condition first.
    #[must_use]
    pub const fn is_usable(&self) -> bool {
        matches!(self.support, Support::Supported)
    }
}

/// Capabilities of an external dumping backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BackendCapabilities {
    /// Backend name (for example `cdrdao`).
    pub name: String,
    /// Raw sector acquisition.
    pub raw_sector: Capability,
    /// 2352-byte sector acquisition.
    pub sector_2352: Capability,
    /// Data track acquisition.
    pub data_track: Capability,
    /// CD-DA audio track acquisition.
    pub audio_track: Capability,
    /// Mixed Mode CD.
    pub mixed_mode: Capability,
    /// INDEX 00 / INDEX 01 retrieval.
    pub index: Capability,
    /// Pregap retrieval.
    pub pregap: Capability,
    /// Subchannel retrieval.
    pub subchannel: Capability,
    /// C2 error information.
    pub c2: Capability,
    /// Audio offset detection or correction.
    pub audio_offset: Capability,
    /// Read retry.
    pub retry: Capability,
    /// Cancellation.
    pub cancel: Capability,
    /// Resume after interruption.
    pub resume: Capability,
    /// Output formats, as backend-specific names.
    pub output_formats: Vec<String>,
    /// Media kinds the backend claims to handle.
    pub media_kinds: Vec<MediaKind>,
    /// Known drive restrictions (declared, not verified).
    pub drive_constraints: Vec<String>,
}

impl BackendCapabilities {
    /// Minimal entry with every capability unknown.
    #[must_use]
    pub fn unknown(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            raw_sector: Capability::unknown(),
            sector_2352: Capability::unknown(),
            data_track: Capability::unknown(),
            audio_track: Capability::unknown(),
            mixed_mode: Capability::unknown(),
            index: Capability::unknown(),
            pregap: Capability::unknown(),
            subchannel: Capability::unknown(),
            c2: Capability::unknown(),
            audio_offset: Capability::unknown(),
            retry: Capability::unknown(),
            cancel: Capability::unknown(),
            resume: Capability::unknown(),
            output_formats: Vec::new(),
            media_kinds: Vec::new(),
            drive_constraints: Vec::new(),
        }
    }

    /// Capability by stable field name, for assessment and reporting.
    #[must_use]
    pub fn get(&self, name: BackendCapability) -> &Capability {
        match name {
            BackendCapability::RawSector => &self.raw_sector,
            BackendCapability::Sector2352 => &self.sector_2352,
            BackendCapability::DataTrack => &self.data_track,
            BackendCapability::AudioTrack => &self.audio_track,
            BackendCapability::MixedMode => &self.mixed_mode,
            BackendCapability::Index => &self.index,
            BackendCapability::Pregap => &self.pregap,
            BackendCapability::Subchannel => &self.subchannel,
            BackendCapability::C2 => &self.c2,
            BackendCapability::AudioOffset => &self.audio_offset,
            BackendCapability::Retry => &self.retry,
            BackendCapability::Cancel => &self.cancel,
            BackendCapability::Resume => &self.resume,
        }
    }
}

/// Named backend capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendCapability {
    /// Raw sector.
    RawSector,
    /// 2352-byte sector.
    Sector2352,
    /// Data track.
    DataTrack,
    /// Audio track.
    AudioTrack,
    /// Mixed Mode.
    MixedMode,
    /// Index.
    Index,
    /// Pregap.
    Pregap,
    /// Subchannel.
    Subchannel,
    /// C2.
    C2,
    /// Audio offset.
    AudioOffset,
    /// Retry.
    Retry,
    /// Cancel.
    Cancel,
    /// Resume.
    Resume,
}

/// Capabilities of one physical drive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DriveCapabilities {
    /// Device path.
    pub device_path: String,
    /// Raw sector acquisition.
    pub raw_sector: Capability,
    /// 2352-byte sector acquisition.
    pub sector_2352: Capability,
    /// Audio track acquisition.
    pub audio_track: Capability,
    /// Subchannel retrieval.
    pub subchannel: Capability,
    /// C2 error information.
    pub c2: Capability,
    /// Audio offset detection or correction.
    pub audio_offset: Capability,
    /// Read speed control.
    pub speed_control: Capability,
    /// `READ CD` (MMC) support.
    pub read_cd: Capability,
    /// Media kinds observed or declared for this drive.
    pub media_kinds: Vec<MediaKind>,
}

/// Characteristics of the inserted CD.
///
/// Derived from the TOC only; index, pregap and subchannel are unknown unless
/// a backend actually reports them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MediaCharacteristics {
    /// Classified media kind.
    pub media_kind: MediaKind,
    /// Number of tracks.
    pub track_count: usize,
    /// Whether a data track exists.
    pub has_data: bool,
    /// Whether an audio track exists.
    pub has_audio: bool,
    /// Whether index information was actually obtained.
    pub index: Capability,
    /// Whether pregap information was actually obtained.
    pub pregap: Capability,
    /// Whether subchannel information was actually obtained.
    pub subchannel: Capability,
}

impl MediaCharacteristics {
    /// Derive what the TOC proves; mark the rest unknown.
    #[must_use]
    pub fn from_toc(toc: &Toc) -> Self {
        let has_audio = toc
            .tracks()
            .iter()
            .any(|track| track.kind() == opendumper_core::TrackKind::Audio);
        let has_data = toc
            .tracks()
            .iter()
            .any(|track| track.kind() != opendumper_core::TrackKind::Audio);
        Self {
            media_kind: toc.media_kind(),
            track_count: toc.tracks().len(),
            has_data,
            has_audio,
            index: Capability::unknown(),
            pregap: Capability::unknown(),
            subchannel: Capability::unknown(),
        }
    }
}

/// Availability of an external executable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum ToolAvailability {
    /// Found with the reported version.
    Available {
        /// Version string as reported by the tool.
        version: String,
    },
    /// Not found.
    Unavailable,
    /// Not checked.
    Unknown,
}

/// Execution environment for a backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvironmentCapabilities {
    /// Backend name.
    pub backend: String,
    /// Tool availability.
    pub tool: ToolAvailability,
    /// Whether the device can be opened for reading.
    pub device_access: Capability,
    /// Whether the required permissions are present.
    pub permissions: Capability,
}

/// One measured capability result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObservedOutcome {
    /// The capability worked in this run.
    Succeeded,
    /// The capability did not work.
    Failed,
    /// Some data was obtained, some was not.
    Partial,
}

/// A measured result for one capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ObservedCapability {
    /// Capability name (stable identifier from the backend or drive model).
    pub capability: String,
    /// What happened.
    pub outcome: ObservedOutcome,
    /// Evidence for this observation.
    pub evidence: Evidence,
}

/// Result of checking required capabilities.
///
/// Fields are private and there is no public constructor: only [`assess`] can
/// produce an assessment, and it cannot be modified afterwards. Serialize-only,
/// like the other validated result types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CapabilityAssessment {
    satisfied: bool,
    missing: Vec<String>,
    unknown: Vec<String>,
    conditional: Vec<String>,
}

impl CapabilityAssessment {
    /// True only when every required capability is `Supported`.
    #[must_use]
    pub const fn satisfied(&self) -> bool {
        self.satisfied
    }

    /// Required capabilities that are unsupported.
    #[must_use]
    pub fn missing(&self) -> &[String] {
        &self.missing
    }

    /// Required capabilities that are unknown.
    #[must_use]
    pub fn unknown(&self) -> &[String] {
        &self.unknown
    }

    /// Required capabilities that are conditional.
    #[must_use]
    pub fn conditional(&self) -> &[String] {
        &self.conditional
    }
}

/// Assess requirements against capability declarations.
///
/// Unknown and conditional capabilities are never treated as satisfied. An
/// empty requirement list is rejected instead of trivially passing, so a
/// missing capability specification cannot look like success (CR-18).
///
/// # Errors
///
/// Returns [`ErrorCode::InvalidArgument`] when no required capability is
/// specified.
pub fn assess(required: &[(&str, &Capability)]) -> Result<CapabilityAssessment, OpenDumperError> {
    if required.is_empty() {
        return Err(OpenDumperError::new(
            ErrorCode::InvalidArgument,
            "at least one required capability must be specified",
        ));
    }
    let mut assessment = CapabilityAssessment {
        satisfied: true,
        missing: Vec::new(),
        unknown: Vec::new(),
        conditional: Vec::new(),
    };
    for (name, capability) in required {
        match capability.support() {
            Support::Supported => {}
            Support::Unsupported => assessment.missing.push((*name).to_string()),
            Support::Unknown => assessment.unknown.push((*name).to_string()),
            Support::Conditional => assessment.conditional.push((*name).to_string()),
        }
    }
    assessment.satisfied = assessment.missing.is_empty()
        && assessment.unknown.is_empty()
        && assessment.conditional.is_empty();
    Ok(assessment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opendumper_core::{Track, TrackKind};

    fn documented() -> Evidence {
        Evidence::try_new(EvidenceSource::OfficialDocumentation, "docs/example").unwrap()
    }

    #[test]
    fn support_states_are_distinct() {
        let supported = Capability::supported(documented());
        let unsupported = Capability::unsupported(None);
        let unknown = Capability::unknown();
        let conditional = Capability::conditional("only for Mode 1");
        assert!(supported.is_usable());
        assert!(!unsupported.is_usable());
        assert!(!unknown.is_usable());
        assert!(!conditional.is_usable());
        assert_eq!(conditional.note(), Some("only for Mode 1"));
    }

    #[test]
    fn supported_requires_evidence() {
        let capability = Capability::supported(documented());
        assert_eq!(capability.evidence().len(), 1);
        assert_eq!(
            capability.evidence()[0].source(),
            EvidenceSource::OfficialDocumentation
        );
    }

    #[test]
    fn rejects_empty_evidence_reference() {
        assert!(Evidence::try_new(EvidenceSource::SourceCode, "").is_err());
        assert!(Evidence::try_new(EvidenceSource::SourceCode, "   ").is_err());
        assert!(Evidence::try_new(EvidenceSource::SourceCode, "src/x.rs").is_ok());
    }

    #[test]
    fn empty_requirements_are_rejected() {
        let error = assess(&[]).unwrap_err();
        assert_eq!(error.code(), ErrorCode::InvalidArgument);
    }

    #[test]
    fn unknown_capability_is_not_satisfied() {
        let capability = Capability::unknown();
        let assessment = assess(&[("pregap", &capability)]).unwrap();
        assert!(!assessment.satisfied());
        assert_eq!(assessment.unknown(), ["pregap"]);
    }

    #[test]
    fn conditional_capability_is_not_satisfied() {
        let capability = Capability::conditional("requires a specific drive");
        let assessment = assess(&[("c2", &capability)]).unwrap();
        assert!(!assessment.satisfied());
        assert_eq!(assessment.conditional(), ["c2"]);
    }

    #[test]
    fn missing_capability_is_rejected() {
        let capability = Capability::unsupported(None);
        let assessment = assess(&[("subchannel", &capability)]).unwrap();
        assert!(!assessment.satisfied());
        assert_eq!(assessment.missing(), ["subchannel"]);
    }

    #[test]
    fn all_supported_is_satisfied() {
        let one = Capability::supported(documented());
        let two = Capability::supported(
            Evidence::try_new(EvidenceSource::SourceCode, "src/x.rs").unwrap(),
        );
        let assessment = assess(&[("raw", &one), ("audio", &two)]).unwrap();
        assert!(assessment.satisfied());
    }

    #[test]
    fn backend_and_drive_capabilities_are_separate_types() {
        let backend = BackendCapabilities::unknown("cdrdao");
        let drive = DriveCapabilities {
            device_path: "/dev/sr0".to_string(),
            raw_sector: Capability::unknown(),
            sector_2352: Capability::unknown(),
            audio_track: Capability::unknown(),
            subchannel: Capability::unknown(),
            c2: Capability::unknown(),
            audio_offset: Capability::unknown(),
            speed_control: Capability::unknown(),
            read_cd: Capability::unknown(),
            media_kinds: Vec::new(),
        };
        assert_eq!(
            backend.get(BackendCapability::RawSector).support(),
            Support::Unknown
        );
        assert_eq!(drive.raw_sector.support(), Support::Unknown);
        // There is deliberately no conversion between the two.
    }

    #[test]
    fn media_characteristics_only_claim_toc_facts() {
        let toc = Toc::new(
            vec![
                Track::new(1, TrackKind::Mode1, 0, 100).unwrap(),
                Track::new(2, TrackKind::Audio, 100, 50).unwrap(),
            ],
            150,
        )
        .unwrap();
        let media = MediaCharacteristics::from_toc(&toc);
        assert_eq!(media.media_kind, MediaKind::MixedMode);
        assert!(media.has_data);
        assert!(media.has_audio);
        assert_eq!(media.index.support(), Support::Unknown);
        assert_eq!(media.pregap.support(), Support::Unknown);
        assert_eq!(media.subchannel.support(), Support::Unknown);
    }

    #[test]
    fn evidence_does_not_auto_promote_support() {
        // Adding real-media evidence changes evidence only; the support state
        // is set by the caller and never inferred by this model.
        let capability = Capability::unknown()
            .with_evidence(Evidence::try_new(EvidenceSource::RealMedia, "env-2026-12-19").unwrap());
        assert_eq!(capability.support(), Support::Unknown);
        assert!(!capability.is_usable());
    }
}
