//! Deterministic in-memory backend for tests.
//!
//! This module is test support, not a product backend. It never touches a
//! drive, media, network or external tool. Its successes prove only that the
//! surrounding logic handles the recorded scenario; they are not evidence of
//! real drive or media compatibility.

use std::collections::VecDeque;

use opendumper_core::{ErrorCode, MediaKind, OpenDumperError, Toc, Track, TrackKind};

use self::fixtures::SyntheticDisc;

use crate::backend::{ArtifactState, Backend, BackendRun, ReadRequest, RunOutcome};
use crate::capability::{
    BackendCapabilities, Capability, DriveCapabilities, EnvironmentCapabilities, Evidence,
    EvidenceSource, MediaCharacteristics, ToolAvailability,
};

/// One reproducible mock scenario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockScenario {
    /// Backend capability retrieval.
    BackendCapabilities,
    /// Drive capability retrieval.
    DriveCapabilities,
    /// Media information retrieval.
    MediaInfo,
    /// Successful read.
    Success,
    /// Backend failure.
    Failure,
    /// Partial read with an incomplete artifact.
    PartialSuccess,
    /// A capability the backend declares unsupported.
    UnsupportedCapability,
    /// A capability that was never determined.
    UnknownCapability,
    /// A capability that depends on a condition.
    ConditionalCapability,
    /// A read error.
    ReadError,
    /// Cancellation.
    Cancel,
    /// Timeout.
    Timeout,
    /// Missing executable, device access or permission.
    EnvironmentMissing,
    /// The backend says it completed but the artifact is incomplete.
    IncompleteArtifact,
}

const MOCK_SECTORS: u32 = 100;

fn mock_request() -> ReadRequest {
    ReadRequest::new(0, MOCK_SECTORS).expect("static mock request")
}

fn evidence(source: EvidenceSource, reference: &str) -> Evidence {
    Evidence::try_new(source, reference).expect("static mock evidence is valid")
}

fn unknown_drive() -> DriveCapabilities {
    DriveCapabilities {
        device_path: "/dev/mock".to_string(),
        raw_sector: Capability::unknown(),
        sector_2352: Capability::unknown(),
        audio_track: Capability::unknown(),
        subchannel: Capability::unknown(),
        c2: Capability::unknown(),
        audio_offset: Capability::unknown(),
        speed_control: Capability::unknown(),
        read_cd: Capability::unknown(),
        media_kinds: Vec::new(),
    }
}

fn success_run(sectors: u32) -> BackendRun {
    let request = ReadRequest::new(0, sectors).expect("static mock request");
    BackendRun::new(
        request,
        RunOutcome::Completed,
        sectors,
        ArtifactState::Complete,
        None,
    )
}

/// A scripted mock backend.
pub struct MockBackend {
    capabilities: BackendCapabilities,
    drive: DriveCapabilities,
    environment: EnvironmentCapabilities,
    media: Option<MediaCharacteristics>,
    lead_out: Option<i64>,
    script: VecDeque<BackendRun>,
    scenario: MockScenario,
}

impl MockBackend {
    /// Build a backend from a scenario. Deterministic: no time, environment or
    /// hardware is consulted.
    #[must_use]
    #[allow(clippy::too_many_lines)] // One explicit arm per scenario keeps the scenarios auditable.
    pub fn new(scenario: MockScenario) -> Self {
        let mut capabilities = BackendCapabilities::unknown("mock");
        let mut drive = unknown_drive();
        let mut environment = EnvironmentCapabilities {
            backend: "mock".to_string(),
            tool: ToolAvailability::Unknown,
            device_access: Capability::unknown(),
            permissions: Capability::unknown(),
        };
        let synthetic_toc = fixtures::synthetic_toc(SyntheticDisc::PcEngineMixedMode);
        let mut media = Some(MediaCharacteristics::from_toc(&synthetic_toc));
        let mut lead_out = Some(synthetic_toc.lead_out_lba());
        let script = match scenario {
            MockScenario::BackendCapabilities => {
                capabilities.raw_sector = Capability::supported(evidence(
                    EvidenceSource::SyntheticData,
                    "mock:backend-capabilities",
                ));
                VecDeque::from([success_run(MOCK_SECTORS)])
            }
            MockScenario::DriveCapabilities => {
                drive.read_cd = Capability::supported(evidence(
                    EvidenceSource::SyntheticData,
                    "mock:drive-capabilities",
                ));
                drive.media_kinds = vec![MediaKind::MixedMode];
                VecDeque::from([success_run(MOCK_SECTORS)])
            }
            MockScenario::MediaInfo => VecDeque::from([success_run(MOCK_SECTORS)]),
            MockScenario::Success => {
                capabilities.raw_sector =
                    Capability::supported(evidence(EvidenceSource::SyntheticData, "mock:success"));
                capabilities.audio_track =
                    Capability::supported(evidence(EvidenceSource::SyntheticData, "mock:success"));
                drive.raw_sector =
                    Capability::supported(evidence(EvidenceSource::SyntheticData, "mock:success"));
                environment.tool = ToolAvailability::Available {
                    version: "mock-0".to_string(),
                };
                environment.device_access =
                    Capability::supported(evidence(EvidenceSource::SyntheticData, "mock:success"));
                environment.permissions =
                    Capability::supported(evidence(EvidenceSource::SyntheticData, "mock:success"));
                VecDeque::from([success_run(100)])
            }
            MockScenario::Failure => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::Failed,
                0,
                ArtifactState::None,
                Some(OpenDumperError::new(ErrorCode::Internal, "mock failure")),
            )]),
            MockScenario::PartialSuccess => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::Partial,
                40,
                ArtifactState::Incomplete,
                None,
            )]),
            MockScenario::UnsupportedCapability => {
                capabilities.raw_sector = Capability::unsupported(Some(evidence(
                    EvidenceSource::SyntheticData,
                    "mock:unsupported",
                )));
                VecDeque::from([BackendRun::new(
                    mock_request(),
                    RunOutcome::Failed,
                    0,
                    ArtifactState::Incomplete,
                    Some(OpenDumperError::new(
                        ErrorCode::Unsupported,
                        "raw sector unsupported",
                    )),
                )])
            }
            MockScenario::UnknownCapability => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::Failed,
                0,
                ArtifactState::Incomplete,
                Some(OpenDumperError::new(
                    ErrorCode::Unsupported,
                    "capability unknown",
                )),
            )]),
            MockScenario::ConditionalCapability => {
                capabilities.c2 = Capability::conditional("only on listed drives");
                VecDeque::from([BackendRun::new(
                    mock_request(),
                    RunOutcome::Partial,
                    50,
                    ArtifactState::Incomplete,
                    None,
                )])
            }
            MockScenario::ReadError => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::Failed,
                10,
                ArtifactState::Incomplete,
                Some(OpenDumperError::new(ErrorCode::Io, "mock read error")),
            )]),
            MockScenario::Cancel => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::Cancelled,
                30,
                ArtifactState::Incomplete,
                None,
            )]),
            MockScenario::Timeout => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::TimedOut,
                20,
                ArtifactState::Incomplete,
                None,
            )]),
            MockScenario::EnvironmentMissing => {
                media = None;
                lead_out = None;
                environment.tool = ToolAvailability::Unavailable;
                environment.device_access = Capability::unsupported(None);
                environment.permissions = Capability::unsupported(None);
                VecDeque::from([BackendRun::new(
                    mock_request(),
                    RunOutcome::Failed,
                    0,
                    ArtifactState::None,
                    Some(OpenDumperError::new(
                        ErrorCode::DeviceUnavailable,
                        "mock device unavailable",
                    )),
                )])
            }
            MockScenario::IncompleteArtifact => VecDeque::from([BackendRun::new(
                mock_request(),
                RunOutcome::Completed,
                100,
                ArtifactState::Incomplete,
                None,
            )]),
        };
        Self {
            capabilities,
            drive,
            environment,
            media,
            lead_out,
            script,
            scenario,
        }
    }

    /// The scenario this mock was built from.
    #[must_use]
    pub const fn scenario(&self) -> MockScenario {
        self.scenario
    }

    /// Drive capabilities (separate from backend capabilities).
    #[must_use]
    pub const fn drive_capabilities(&self) -> &DriveCapabilities {
        &self.drive
    }

    /// Append another scripted run.
    pub fn push_run(&mut self, run: BackendRun) {
        self.script.push_back(run);
    }
}

impl Backend for MockBackend {
    fn capabilities(&self) -> &BackendCapabilities {
        &self.capabilities
    }

    fn environment(&self) -> &EnvironmentCapabilities {
        &self.environment
    }

    fn media(&self) -> Result<MediaCharacteristics, OpenDumperError> {
        self.media.clone().ok_or_else(|| {
            OpenDumperError::new(ErrorCode::DeviceUnavailable, "mock media unavailable")
        })
    }

    fn read(&mut self, request: &ReadRequest) -> BackendRun {
        if let Some(lead_out) = self.lead_out {
            let end = request
                .start_lba()
                .checked_add(i64::from(request.sectors()));
            if end.is_none_or(|end| end > lead_out) {
                return BackendRun::new(
                    *request,
                    RunOutcome::Failed,
                    0,
                    ArtifactState::None,
                    Some(OpenDumperError::new(
                        ErrorCode::InvalidArgument,
                        "request is outside the synthetic media range",
                    )),
                );
            }
        }
        match self.script.pop_front() {
            Some(run) if run.request() == *request => run,
            Some(_) => BackendRun::new(
                *request,
                RunOutcome::Failed,
                0,
                ArtifactState::None,
                Some(OpenDumperError::new(
                    ErrorCode::InvalidArgument,
                    "mock script does not match the requested range",
                )),
            ),
            None => BackendRun::new(
                *request,
                RunOutcome::Failed,
                0,
                ArtifactState::None,
                Some(OpenDumperError::new(
                    ErrorCode::Internal,
                    "mock script exhausted",
                )),
            ),
        }
    }
}

/// Synthetic disc structures for the initial targets.
///
/// These are generated in memory from small deterministic values. They are not
/// real dumps and carry no game data, BIOS or protection information.
pub mod fixtures {
    use super::{MediaKind, Toc, Track, TrackKind};

    /// Synthetic disc shape.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum SyntheticDisc {
        /// Data track plus audio tracks, as a `PC Engine` style Mixed Mode CD.
        PcEngineMixedMode,
        /// Mode 2 data track plus audio, as a `PlayStation` style CD.
        PlayStationMode2MixedMode,
        /// One data track.
        DataOnly,
        /// One audio track.
        AudioOnly,
    }

    /// Build a synthetic TOC. All contents are invented and contain no game data.
    ///
    /// # Panics
    ///
    /// Panics only if the static fixture constants violate the TOC invariants.
    #[must_use]
    pub fn synthetic_toc(disc: SyntheticDisc) -> Toc {
        let tracks = match disc {
            SyntheticDisc::PcEngineMixedMode => vec![
                Track::new(1, TrackKind::Mode1, 0, 100).expect("static track"),
                Track::new(2, TrackKind::Audio, 100, 150).expect("static track"),
                Track::new(3, TrackKind::Audio, 250, 150).expect("static track"),
            ],
            SyntheticDisc::PlayStationMode2MixedMode => vec![
                Track::new(1, TrackKind::Mode2, 0, 200).expect("static track"),
                Track::new(2, TrackKind::Audio, 200, 150).expect("static track"),
            ],
            SyntheticDisc::DataOnly => {
                vec![Track::new(1, TrackKind::Mode1, 0, 100).expect("static track")]
            }
            SyntheticDisc::AudioOnly => {
                vec![Track::new(1, TrackKind::Audio, 0, 75).expect("static track")]
            }
        };
        let lead_out = tracks.last().map_or(0, |track| {
            track.start_lba() + i64::from(track.length_sectors())
        });
        Toc::new(tracks, lead_out).expect("static TOC")
    }

    /// Media kind of a synthetic disc.
    #[must_use]
    pub fn media_kind(disc: SyntheticDisc) -> MediaKind {
        synthetic_toc(disc).media_kind()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::Backend;
    use crate::backend::RunOutcome;
    use crate::capability::Support;
    use crate::capability::{ObservedCapability, ObservedOutcome, assess};

    fn request() -> ReadRequest {
        ReadRequest::new(0, 100).expect("valid request")
    }

    fn run(scenario: MockScenario) -> BackendRun {
        let mut backend = MockBackend::new(scenario);
        let request = request();
        backend.read(&request)
    }

    #[test]
    fn capability_scenarios_keep_states_distinct() {
        let unsupported = MockBackend::new(MockScenario::UnsupportedCapability);
        assert_eq!(
            unsupported.capabilities().raw_sector.support(),
            Support::Unsupported
        );
        let unknown = MockBackend::new(MockScenario::UnknownCapability);
        assert_eq!(
            unknown.capabilities().raw_sector.support(),
            Support::Unknown
        );
        let conditional = MockBackend::new(MockScenario::ConditionalCapability);
        assert_eq!(
            conditional.capabilities().c2.support(),
            Support::Conditional
        );
    }

    #[test]
    fn unknown_and_conditional_are_not_assessable() {
        let unknown = MockBackend::new(MockScenario::UnknownCapability);
        let assessment = assess(&[("raw", &unknown.capabilities().raw_sector)]).unwrap();
        assert!(!assessment.satisfied());
        assert_eq!(assessment.unknown(), ["raw"]);

        let conditional = MockBackend::new(MockScenario::ConditionalCapability);
        let assessment = assess(&[("c2", &conditional.capabilities().c2)]).unwrap();
        assert!(!assessment.satisfied());
        assert_eq!(assessment.conditional(), ["c2"]);
    }

    #[test]
    fn success_is_deterministic_and_complete() {
        let first = run(MockScenario::Success);
        let second = run(MockScenario::Success);
        assert!(first.succeeded());
        assert_eq!(first.outcome(), second.outcome());
        assert_eq!(first.sectors_read(), second.sectors_read());
        assert_eq!(first.artifact(), second.artifact());
    }

    #[test]
    fn failure_scenarios_never_succeed() {
        for scenario in [
            MockScenario::Failure,
            MockScenario::PartialSuccess,
            MockScenario::ReadError,
            MockScenario::Cancel,
            MockScenario::Timeout,
            MockScenario::EnvironmentMissing,
            MockScenario::IncompleteArtifact,
        ] {
            let run = run(scenario);
            assert!(!run.succeeded(), "{scenario:?} must not succeed");
        }
    }

    #[test]
    fn partial_success_keeps_incomplete_artifact() {
        let run = run(MockScenario::PartialSuccess);
        assert_eq!(run.outcome(), RunOutcome::Partial);
        assert_eq!(run.artifact(), ArtifactState::Incomplete);
        assert_eq!(run.sectors_read(), 40);
    }

    #[test]
    fn cancel_and_timeout_are_distinct() {
        assert_eq!(run(MockScenario::Cancel).outcome(), RunOutcome::Cancelled);
        assert_eq!(run(MockScenario::Timeout).outcome(), RunOutcome::TimedOut);
    }

    #[test]
    fn mismatched_script_sector_count_is_rejected_without_reads() {
        let mut backend = MockBackend::new(MockScenario::Success);
        let request = ReadRequest::new(0, 50).expect("valid request");
        let run = backend.read(&request);
        assert!(!run.succeeded());
        assert_eq!(run.outcome(), RunOutcome::Failed);
        assert_eq!(run.artifact(), ArtifactState::None);
        assert_eq!(run.sectors_read(), 0);
        assert_eq!(
            run.error().map(OpenDumperError::code),
            Some(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn mismatched_script_start_lba_is_rejected_without_reads() {
        let mut backend = MockBackend::new(MockScenario::Success);
        let request = ReadRequest::new(100, MOCK_SECTORS).expect("valid request");
        let run = backend.read(&request);
        assert!(!run.succeeded());
        assert_eq!(run.outcome(), RunOutcome::Failed);
        assert_eq!(run.artifact(), ArtifactState::None);
        assert_eq!(run.sectors_read(), 0);
        assert_eq!(
            run.error().map(OpenDumperError::code),
            Some(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn synthetic_media_range_is_enforced() {
        // PC Engine fixture: lead-out is 400.
        let mut backend = MockBackend::new(MockScenario::Success);
        assert!(backend.read(&mock_request()).succeeded());
        let boundary = ReadRequest::new(300, 100).expect("valid request");
        backend.push_run(BackendRun::new(
            boundary,
            RunOutcome::Completed,
            100,
            ArtifactState::Complete,
            None,
        ));
        assert!(backend.read(&boundary).succeeded());

        let outside = ReadRequest::new(301, 100).expect("valid request");
        backend.push_run(BackendRun::new(
            outside,
            RunOutcome::Completed,
            100,
            ArtifactState::Complete,
            None,
        ));
        let run = backend.read(&outside);
        assert!(!run.succeeded());
        assert_eq!(run.sectors_read(), 0);
        assert_eq!(run.artifact(), ArtifactState::None);
        assert_eq!(
            run.error().map(OpenDumperError::code),
            Some(ErrorCode::InvalidArgument)
        );
    }

    #[test]
    fn capability_and_drive_scenarios_are_retrievable() {
        let backend = MockBackend::new(MockScenario::BackendCapabilities);
        assert!(backend.capabilities().raw_sector.is_usable());
        assert_eq!(
            backend.capabilities().subchannel.support(),
            Support::Unknown
        );
        let drive = MockBackend::new(MockScenario::DriveCapabilities);
        assert!(drive.drive_capabilities().read_cd.is_usable());
        assert_eq!(
            drive.drive_capabilities().media_kinds,
            vec![MediaKind::MixedMode]
        );
    }

    #[test]
    fn observed_capabilities_round_trip() {
        let observed = ObservedCapability {
            capability: "raw_sector".to_string(),
            outcome: ObservedOutcome::Succeeded,
            evidence: evidence(EvidenceSource::SyntheticData, "mock:observed"),
        };
        let run = success_run(MOCK_SECTORS).with_observed(vec![observed]);
        assert_eq!(run.observed().len(), 1);
        assert_eq!(run.observed()[0].outcome, ObservedOutcome::Succeeded);
    }

    #[test]
    fn missing_environment_reproduces_device_unavailable() {
        let backend = MockBackend::new(MockScenario::EnvironmentMissing);
        assert_eq!(backend.environment().tool, ToolAvailability::Unavailable);
        assert!(!backend.environment().device_access.is_usable());
        assert!(backend.media().is_err());

        let run = run(MockScenario::EnvironmentMissing);
        assert_eq!(run.outcome(), RunOutcome::Failed);
        assert_eq!(
            run.error().map(OpenDumperError::code),
            Some(ErrorCode::DeviceUnavailable)
        );
        assert_eq!(run.sectors_read(), 0);
        assert_eq!(run.artifact(), ArtifactState::None);
        assert!(!run.succeeded());
    }

    #[test]
    fn failure_scenarios_have_exact_outcomes() {
        let cases = [
            (
                MockScenario::Failure,
                RunOutcome::Failed,
                ArtifactState::None,
                0,
            ),
            (
                MockScenario::PartialSuccess,
                RunOutcome::Partial,
                ArtifactState::Incomplete,
                40,
            ),
            (
                MockScenario::ReadError,
                RunOutcome::Failed,
                ArtifactState::Incomplete,
                10,
            ),
            (
                MockScenario::Cancel,
                RunOutcome::Cancelled,
                ArtifactState::Incomplete,
                30,
            ),
            (
                MockScenario::Timeout,
                RunOutcome::TimedOut,
                ArtifactState::Incomplete,
                20,
            ),
            (
                MockScenario::IncompleteArtifact,
                RunOutcome::Completed,
                ArtifactState::Incomplete,
                100,
            ),
        ];
        for (scenario, outcome, artifact, sectors) in cases {
            let run = run(scenario);
            assert_eq!(run.outcome(), outcome, "{scenario:?} outcome");
            assert_eq!(run.artifact(), artifact, "{scenario:?} artifact");
            assert_eq!(run.sectors_read(), sectors, "{scenario:?} sectors");
            assert!(!run.succeeded(), "{scenario:?} must not succeed");
        }
        assert_eq!(
            run(MockScenario::Failure)
                .error()
                .map(OpenDumperError::code),
            Some(ErrorCode::Internal)
        );
        assert_eq!(
            run(MockScenario::ReadError)
                .error()
                .map(OpenDumperError::code),
            Some(ErrorCode::Io)
        );
    }

    #[test]
    fn mock_capability_evidence_is_synthetic() {
        let backend = MockBackend::new(MockScenario::UnsupportedCapability);
        assert_eq!(
            backend.capabilities().raw_sector.evidence()[0].source(),
            EvidenceSource::SyntheticData
        );
    }

    #[test]
    fn completed_with_incomplete_artifact_is_not_success() {
        let run = run(MockScenario::IncompleteArtifact);
        assert_eq!(run.outcome(), RunOutcome::Completed);
        assert!(!run.succeeded());
    }

    #[test]
    fn synthetic_fixtures_have_expected_track_shapes() {
        let pce = fixtures::synthetic_toc(SyntheticDisc::PcEngineMixedMode);
        assert_eq!(pce.media_kind(), MediaKind::MixedMode);
        assert_eq!(pce.tracks().len(), 3);
        assert_eq!(pce.tracks()[0].kind(), TrackKind::Mode1);

        let ps1 = fixtures::synthetic_toc(SyntheticDisc::PlayStationMode2MixedMode);
        assert_eq!(ps1.media_kind(), MediaKind::MixedMode);
        assert_eq!(ps1.tracks()[0].kind(), TrackKind::Mode2);

        assert_eq!(
            fixtures::media_kind(SyntheticDisc::DataOnly),
            MediaKind::CdRom
        );
        assert_eq!(
            fixtures::media_kind(SyntheticDisc::AudioOnly),
            MediaKind::CdDa
        );
    }

    #[test]
    fn media_characteristics_do_not_claim_unread_fields() {
        let backend = MockBackend::new(MockScenario::MediaInfo);
        let media = backend.media().expect("mock media");
        assert_eq!(media.media_kind, MediaKind::MixedMode);
        assert_eq!(media.index.support(), Support::Unknown);
        assert_eq!(media.pregap.support(), Support::Unknown);
        assert_eq!(media.subchannel.support(), Support::Unknown);
    }

    #[test]
    fn scenarios_do_not_share_state() {
        let mut first = MockBackend::new(MockScenario::Success);
        let mut second = MockBackend::new(MockScenario::Success);
        second.push_run(success_run(100));
        let request = request();
        assert!(first.read(&request).succeeded());
        assert!(second.read(&request).succeeded());
        // The first backend's script is exhausted; the second is unaffected.
        assert!(!first.read(&request).succeeded());
        assert!(second.read(&request).succeeded());
    }
}
