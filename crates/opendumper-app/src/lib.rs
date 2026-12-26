//! `OpenDumper` application layer.
//!
//! Interfaces (CLI, MCP, a future GUI) call the same use cases here. This crate
//! defines ports for device access; it never performs OS-specific device I/O itself; portable filesystem path inspection is allowed.

#![forbid(unsafe_code)]

pub mod api;
pub mod backend;
pub mod capability;
pub mod doctor;
pub mod dump;
pub mod identify;
pub mod mock;
pub mod ports;
pub mod process;
pub mod service;
pub mod zmd;

pub use api::{
    API_SCHEMA_VERSION, MediaSummary, OutputKind, OutputPlan, OutputPolicy, OutputRequest,
    OverwritePolicy, plan_output,
};
pub use backend::{ArtifactState, Backend, BackendRun, ReadRequest, RunOutcome};
pub use capability::{
    BackendCapabilities, BackendCapability, Capability, CapabilityAssessment, DriveCapabilities,
    EnvironmentCapabilities, Evidence, EvidenceSource, MediaCharacteristics, ObservedCapability,
    ObservedOutcome, Support, ToolAvailability, assess,
};
pub use doctor::{Check, CheckStatus, DoctorReport};
pub use dump::{DiscDumper, DumpFormat, DumpOptions, DumpProgress, DumpRequest, DumpResult};
pub use identify::{
    DataTrack, DataTrackMode, FileImage, Identification, IdentificationEvidence,
    IdentificationStatus, ImageSource, MediaType, Platform, TrackEnd, identify, unavailable,
};
pub use mock::{MockBackend, MockScenario};
pub use ports::{DriveEnumerator, DriveInfo};
pub use process::{
    CancelToken, CheckedProcessError, CommandSpec, ExecutablePolicy, ExitStatusInfo,
    OutputValidator, ProcessLimits, ProcessOutput, ProcessRunner, ResolvedExecutable, run_checked,
};
pub use service::AppService;
