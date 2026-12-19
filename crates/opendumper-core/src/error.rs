//! Structured error codes shared by every `OpenDumper` interface.

use serde::{Deserialize, Serialize};

/// Stable, machine-readable error classification.
///
/// Codes are part of the CLI/MCP contract and must not be renamed casually.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// A caller-supplied argument is invalid.
    InvalidArgument,
    /// The requested operation or format is not supported.
    Unsupported,
    /// No usable optical drive was found.
    DeviceUnavailable,
    /// The process lacks permission for the device or path.
    PermissionDenied,
    /// An I/O operation failed.
    Io,
    /// The operation is recognised but not implemented yet.
    NotImplemented,
    /// An internal invariant was violated.
    Internal,
}

impl ErrorCode {
    /// Stable string form used in machine-readable output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidArgument => "INVALID_ARGUMENT",
            Self::Unsupported => "UNSUPPORTED",
            Self::DeviceUnavailable => "DEVICE_UNAVAILABLE",
            Self::PermissionDenied => "PERMISSION_DENIED",
            Self::Io => "IO",
            Self::NotImplemented => "NOT_IMPLEMENTED",
            Self::Internal => "INTERNAL",
        }
    }
}

impl std::fmt::Display for ErrorCode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// Error type carrying a stable code, a human message and optional context.
#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct OpenDumperError {
    code: ErrorCode,
    message: String,
    context: Option<String>,
}

impl OpenDumperError {
    /// Create an error.
    #[must_use]
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            context: None,
        }
    }

    /// Attach additional context.
    #[must_use]
    pub fn with_context(mut self, context: impl Into<String>) -> Self {
        self.context = Some(context.into());
        self
    }

    /// Error classification.
    #[must_use]
    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    /// Human-readable message.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Optional context.
    #[must_use]
    pub fn context(&self) -> Option<&str> {
        self.context.as_deref()
    }
}

impl From<std::io::Error> for OpenDumperError {
    fn from(error: std::io::Error) -> Self {
        let code = match error.kind() {
            std::io::ErrorKind::PermissionDenied => ErrorCode::PermissionDenied,
            _ => ErrorCode::Io,
        };
        Self::new(code, error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_stable() {
        assert_eq!(ErrorCode::NotImplemented.as_str(), "NOT_IMPLEMENTED");
        assert_eq!(ErrorCode::DeviceUnavailable.as_str(), "DEVICE_UNAVAILABLE");
    }

    #[test]
    fn missing_paths_are_io_not_device_errors() {
        let io = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(OpenDumperError::from(io).code(), ErrorCode::Io);
    }

    #[test]
    fn permission_errors_map_to_permission_denied() {
        let io = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(
            OpenDumperError::from(io).code(),
            ErrorCode::PermissionDenied
        );
    }

    #[test]
    fn context_is_preserved() {
        let error = OpenDumperError::new(ErrorCode::Io, "read failed").with_context("/dev/sr0");
        assert_eq!(error.context(), Some("/dev/sr0"));
    }
}
