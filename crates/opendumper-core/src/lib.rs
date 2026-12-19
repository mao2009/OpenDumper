//! `OpenDumper` domain model.
//!
//! This crate is deliberately free of operating-system, device, CLI and MCP
//! dependencies. It contains value objects and invariants only.

#![forbid(unsafe_code)]

pub mod disc;
pub mod error;
pub mod job;
pub mod quality;

pub use disc::{MediaKind, Toc, Track, TrackKind};
pub use error::{ErrorCode, OpenDumperError};
pub use job::JobState;
pub use quality::{QualityEvidence, QualityReport, QualityState};
