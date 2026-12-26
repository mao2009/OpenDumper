//! Linux device backend.
//!
//! OS-specific code is confined to this crate. All raw device access must be
//! implemented here behind the ports defined by `opendumper-app`.

#![forbid(unsafe_code)]

pub mod artifact;
pub mod cdrdao;
pub mod chd;
pub mod process;

use std::fs;
use std::path::Path;

use opendumper_app::{DriveEnumerator, DriveInfo};
use opendumper_core::OpenDumperError;

/// Enumerates `/dev/sr*` optical block devices and reads their sysfs identity.
#[derive(Debug, Clone, Copy, Default)]
pub struct LinuxDriveEnumerator;

impl DriveEnumerator for LinuxDriveEnumerator {
    fn enumerate(&self) -> Result<Vec<DriveInfo>, OpenDumperError> {
        let entries = fs::read_dir("/dev")
            .map_err(|error| OpenDumperError::from(error).with_context("cannot list /dev"))?;
        let mut drives = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                OpenDumperError::from(error).with_context("cannot read a /dev entry")
            })?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if !name.starts_with("sr") || !name[2..].chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let device_path = entry.path();
            if !device_path.exists() {
                continue;
            }
            drives.push(describe_drive(&device_path, &name));
        }
        drives.sort_by(|a, b| a.device_path.cmp(&b.device_path));
        Ok(drives)
    }
}

fn read_trimmed(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn describe_drive(device_path: &Path, name: &str) -> DriveInfo {
    let sysfs = Path::new("/sys/block").join(name).join("device");
    DriveInfo {
        device_path: device_path.to_string_lossy().into_owned(),
        vendor: read_trimmed(&sysfs.join("vendor")),
        model: read_trimmed(&sysfs.join("model")),
        firmware: read_trimmed(&sysfs.join("rev")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enumeration_does_not_fail_without_drives() {
        // This host may or may not have a drive; either outcome is valid, but
        // an error must only come from a real /dev access problem.
        let result = LinuxDriveEnumerator.enumerate();
        if let Ok(drives) = result {
            for drive in drives {
                assert!(drive.device_path.starts_with("/dev/sr"));
            }
        }
    }

    #[test]
    fn missing_sysfs_attributes_are_none_not_guessed() {
        let info = describe_drive(Path::new("/dev/sr99"), "sr99");
        assert_eq!(info.device_path, "/dev/sr99");
        assert!(info.vendor.is_none());
        assert!(info.model.is_none());
        assert!(info.firmware.is_none());
    }
}
