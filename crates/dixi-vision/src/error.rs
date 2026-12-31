//! Typed errors for camera access and frame conversion.

/// Errors produced by camera enumeration, opening, capture, and conversion.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CameraError {
    #[error("failed to open camera {device}: {reason}")]
    OpenFailed { device: String, reason: String },
    #[error("camera {device} is already open")]
    AlreadyOpen { device: String },
    #[error("camera backend error on {device}: {reason}")]
    Backend { device: String, reason: String },
    #[error("could not enumerate cameras: {reason}")]
    EnumerateFailed { reason: String },
    #[error("invalid frame from camera {device}: {reason}")]
    InvalidFrame { device: String, reason: String },
    #[error("invalid frame buffer: {reason}")]
    InvalidBuffer { reason: String },
    #[error("failed to start capture thread: {reason}")]
    ThreadSpawn { reason: String },
}
