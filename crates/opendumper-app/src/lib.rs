//! `OpenDumper` application layer.
//!
//! Interfaces (CLI, MCP, a future GUI) call the same use cases here. This crate
//! defines ports for device access; it never performs OS-specific device I/O itself; portable filesystem path inspection is allowed.

#![forbid(unsafe_code)]

pub mod api;
pub mod doctor;
pub mod ports;
pub mod service;

pub use api::{
    API_SCHEMA_VERSION, MediaSummary, OutputKind, OutputPlan, OutputRequest, OverwritePolicy,
    plan_output,
};
pub use doctor::{Check, CheckStatus, DoctorReport};
pub use ports::{DriveEnumerator, DriveInfo};
pub use service::AppService;
