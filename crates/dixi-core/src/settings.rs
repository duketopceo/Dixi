//! User settings persisted as TOML with defaults for every field.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Default capture rate cap, matching the 30 fps ceiling in the plan.
pub const DEFAULT_FPS_CAP: u32 = 30;
/// Smallest accepted capture rate cap.
pub const MIN_FPS_CAP: u32 = 1;
/// Largest accepted capture rate cap.
pub const MAX_FPS_CAP: u32 = 120;

/// ONNX Runtime execution provider preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExecutionProvider {
    /// Pick CoreML when available, otherwise CPU.
    #[default]
    Auto,
    /// Force the CPU backend.
    Cpu,
    /// Force the CoreML backend.
    Coreml,
}

impl ExecutionProvider {
    /// Stable lowercase name used in logs and JSON output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Cpu => "cpu",
            Self::Coreml => "coreml",
        }
    }
}

/// Minimum log level emitted by the binary.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Error,
    Warn,
    #[default]
    Info,
    Debug,
    Trace,
}

impl LogLevel {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

/// Log line format written to stderr and the log file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    #[default]
    Text,
    Json,
}

/// Validation failure for settings values.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct SettingsError(pub String);

/// Persistent application settings.
///
/// Missing keys fall back to [`Settings::default`], and unknown keys are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Selected camera identifier, mirrored from legacy `dixi-camera-v1`.
    pub camera_id: Option<String>,
    /// Selected projector monitor identifier.
    pub monitor_id: Option<String>,
    /// Capture frame rate cap.
    pub fps_cap: u32,
    /// Preferred execution provider for inference.
    pub execution_provider: ExecutionProvider,
    /// Minimum log level emitted.
    pub log_level: LogLevel,
    /// Log output format.
    pub log_format: LogFormat,
    /// Optional log file path; the default location is used when absent.
    pub log_file: Option<PathBuf>,
    /// Whether face landmark inference runs.
    pub face_tracking: bool,
    /// Whether the face overlay is drawn and expressions listed.
    pub face_overlay: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            camera_id: None,
            monitor_id: None,
            fps_cap: DEFAULT_FPS_CAP,
            execution_provider: ExecutionProvider::Auto,
            log_level: LogLevel::Info,
            log_format: LogFormat::Text,
            log_file: None,
            face_tracking: true,
            face_overlay: false,
        }
    }
}

impl Settings {
    /// Checks value ranges that serde cannot express.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if !(MIN_FPS_CAP..=MAX_FPS_CAP).contains(&self.fps_cap) {
            return Err(SettingsError(format!(
                "fps_cap {} is outside {MIN_FPS_CAP}..={MAX_FPS_CAP}",
                self.fps_cap
            )));
        }
        if self.camera_id.as_deref() == Some("") {
            return Err(SettingsError("camera_id must not be empty".into()));
        }
        if self.monitor_id.as_deref() == Some("") {
            return Err(SettingsError("monitor_id must not be empty".into()));
        }
        Ok(())
    }
}
