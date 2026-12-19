//! `OpenDumper` application layer.
//!
//! Interfaces (CLI, MCP, a future GUI) call the same use cases here. This crate
//! defines ports for device access; it never performs OS-specific I/O itself.

#![forbid(unsafe_code)]

pub mod doctor;
pub mod ports;
pub mod service;

pub use doctor::{Check, CheckStatus, DoctorReport};
pub use ports::{DriveEnumerator, DriveInfo};
pub use service::AppService;
