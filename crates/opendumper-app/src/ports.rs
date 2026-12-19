//! Ports implemented by platform-specific adapters.

use opendumper_core::OpenDumperError;
use serde::{Deserialize, Serialize};

/// Information about one optical drive that can be enumerated without
/// opening the device for reading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveInfo {
    /// Device path such as `/dev/sr0`.
    pub device_path: String,
    /// Vendor reported by the device, if available.
    pub vendor: Option<String>,
    /// Model reported by the device, if available.
    pub model: Option<String>,
    /// Firmware revision reported by the device, if available.
    pub firmware: Option<String>,
}

/// Enumerates optical drives on the current platform.
pub trait DriveEnumerator {
    /// Return the drives currently visible to the operating system.
    ///
    /// An empty list is a valid answer (no drive attached); a permission or
    /// I/O problem must be returned as an error instead of being hidden.
    ///
    /// # Errors
    ///
    /// Returns an [`OpenDumperError`] when the platform cannot be queried.
    fn enumerate(&self) -> Result<Vec<DriveInfo>, OpenDumperError>;
}
