//! File store for settings and calibration records.
//!
//! The store receives an explicit root directory. Writes are atomic through a
//! temporary sibling file and rename. Invalid calibration and settings files
//! are renamed to a `.corrupt-<timestamp>` sibling instead of being deleted.
//! Invalid settings are replaced with validated defaults after quarantine.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::calibration::{CalibrationError, SavedCalibration, validate_calibration};
use crate::homography::{Homography, PointPair, reprojection_error};
use crate::settings::{Settings, SettingsError};

/// Settings file name inside the config root.
pub const SETTINGS_FILE: &str = "settings.toml";
/// Calibration file name inside the config root.
pub const CALIBRATION_FILE: &str = "calibration.json";
/// Current calibration schema version written to disk.
pub const CALIBRATION_SCHEMA_VERSION: u32 = 1;
/// Allowed difference between a stored reprojection error and its recomputed value.
pub const REPROJECTION_TOLERANCE: f64 = 1e-6;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Errors returned by store writes.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to encode settings: {0}")]
    EncodeSettings(#[from] toml::ser::Error),
    #[error("failed to encode calibration: {0}")]
    EncodeCalibration(#[from] serde_json::Error),
    #[error("invalid settings: {0}")]
    InvalidSettings(#[from] SettingsError),
    #[error("invalid calibration: {0}")]
    InvalidCalibration(#[from] CalibrationFileError),
}

/// Validation failures for a stored calibration record.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CalibrationFileError {
    #[error("unsupported calibration schema version {found}; supported version is {supported}")]
    UnsupportedVersion { found: u32, supported: u32 },
    #[error(transparent)]
    Invalid(#[from] CalibrationError),
    #[error("reprojection error {value} is not finite and non-negative")]
    InvalidReprojection { value: f64 },
    #[error("reprojection error is unavailable for the stored points")]
    ReprojectionUnavailable,
    #[error("reprojection error mismatch: stored {stored}, computed {computed}")]
    ReprojectionMismatch { stored: f64, computed: f64 },
}

/// Calibration record persisted as versioned JSON (KTD7).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalibrationFile {
    /// Schema version; must equal [`CALIBRATION_SCHEMA_VERSION`].
    pub version: u32,
    /// Four camera and projector corner pairs.
    pub points: Vec<PointPair>,
    /// Homography mapping camera space to projector space.
    pub homography: Homography,
    /// RMS reprojection error in normalized units.
    pub reprojection_error: f64,
    /// Camera the corners were captured with.
    pub camera_id: Option<String>,
    /// Monitor the targets were shown on.
    pub monitor_id: Option<String>,
    /// Hashes of the models active when the calibration was captured.
    #[serde(default)]
    pub model_hashes: BTreeMap<String, String>,
    /// Unix epoch seconds when the calibration was saved.
    pub timestamp: u64,
}

impl CalibrationFile {
    /// Builds a versioned record from a validated in-memory calibration.
    pub fn from_saved(
        saved: &SavedCalibration,
        camera_id: Option<String>,
        monitor_id: Option<String>,
        model_hashes: BTreeMap<String, String>,
        timestamp: u64,
    ) -> Result<Self, CalibrationFileError> {
        saved.validate()?;
        let camera_pts: Vec<_> = saved.points.iter().map(|p| p.camera).collect();
        let projector_pts: Vec<_> = saved.points.iter().map(|p| p.projector).collect();
        let reprojection_error = reprojection_error(&saved.homography, &camera_pts, &projector_pts)
            .ok_or(CalibrationFileError::ReprojectionUnavailable)?;
        if !reprojection_error.is_finite() || reprojection_error < 0.0 {
            return Err(CalibrationFileError::InvalidReprojection {
                value: reprojection_error,
            });
        }
        Ok(Self {
            version: CALIBRATION_SCHEMA_VERSION,
            points: saved.points.clone(),
            homography: saved.homography,
            reprojection_error,
            camera_id,
            monitor_id,
            model_hashes,
            timestamp,
        })
    }

    /// Checks version, corner pairs, homography, and reprojection error.
    pub fn validate(&self) -> Result<(), CalibrationFileError> {
        if self.version != CALIBRATION_SCHEMA_VERSION {
            return Err(CalibrationFileError::UnsupportedVersion {
                found: self.version,
                supported: CALIBRATION_SCHEMA_VERSION,
            });
        }
        validate_calibration(&self.points, &self.homography)?;
        let camera_pts: Vec<_> = self.points.iter().map(|p| p.camera).collect();
        let projector_pts: Vec<_> = self.points.iter().map(|p| p.projector).collect();
        let computed = reprojection_error(&self.homography, &camera_pts, &projector_pts)
            .ok_or(CalibrationFileError::ReprojectionUnavailable)?;
        if !self.reprojection_error.is_finite() || self.reprojection_error < 0.0 {
            return Err(CalibrationFileError::InvalidReprojection {
                value: self.reprojection_error,
            });
        }
        if (self.reprojection_error - computed).abs() > REPROJECTION_TOLERANCE {
            return Err(CalibrationFileError::ReprojectionMismatch {
                stored: self.reprojection_error,
                computed,
            });
        }
        Ok(())
    }

    /// In-memory calibration ready for the state machine.
    #[must_use]
    pub fn saved_calibration(&self) -> SavedCalibration {
        SavedCalibration {
            points: self.points.clone(),
            homography: self.homography,
        }
    }
}

/// Result of loading settings from disk.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsLoad {
    /// Settings parsed and validated from `settings.toml`.
    Loaded(Settings),
    /// Defaults were used; a warning describes any rejected file and repair.
    Defaulted {
        settings: Settings,
        warning: Option<String>,
    },
}

impl SettingsLoad {
    /// Loaded settings, or defaults.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        match self {
            SettingsLoad::Loaded(settings) | SettingsLoad::Defaulted { settings, .. } => settings,
        }
    }

    /// Warning produced while loading, if any.
    #[must_use]
    pub fn warning(&self) -> Option<&str> {
        match self {
            SettingsLoad::Loaded(_) => None,
            SettingsLoad::Defaulted { warning, .. } => warning.as_deref(),
        }
    }

    /// Consumes the result and returns the settings.
    #[must_use]
    pub fn into_settings(self) -> Settings {
        match self {
            SettingsLoad::Loaded(settings) | SettingsLoad::Defaulted { settings, .. } => settings,
        }
    }
}

/// Result of loading calibration from disk.
#[derive(Debug, Clone, PartialEq)]
pub enum CalibrationLoad {
    /// Calibration parsed and validated.
    Loaded(CalibrationFile),
    /// No calibration file existed.
    Absent,
    /// The file was invalid and was renamed to the reported path.
    Quarantined { path: PathBuf, reason: String },
    /// The file uses another schema version and was left untouched.
    UnsupportedVersion {
        path: PathBuf,
        found: u64,
        supported: u32,
    },
    /// The file could not be read and no quarantine copy was made.
    ReadFailed { path: PathBuf, reason: String },
}

impl CalibrationLoad {
    /// Loaded calibration, or `None` when absent, quarantined, or refused.
    #[must_use]
    pub fn calibration(&self) -> Option<&CalibrationFile> {
        match self {
            CalibrationLoad::Loaded(calibration) => Some(calibration),
            _ => None,
        }
    }

    /// Whether the app should start uncalibrated.
    #[must_use]
    pub fn is_absent(&self) -> bool {
        !matches!(self, CalibrationLoad::Loaded(_))
    }

    /// Human-readable warning for every non-loaded outcome except a clean absence.
    #[must_use]
    pub fn warning(&self) -> Option<String> {
        match self {
            CalibrationLoad::Loaded(_) | CalibrationLoad::Absent => None,
            CalibrationLoad::Quarantined { path, reason } => Some(format!(
                "warning: invalid calibration ({reason}); quarantined to {}",
                path.display()
            )),
            CalibrationLoad::UnsupportedVersion {
                found, supported, ..
            } => Some(format!(
                "warning: calibration uses schema version {found}; this build supports version {supported}; starting uncalibrated"
            )),
            CalibrationLoad::ReadFailed { path, reason } => Some(format!(
                "warning: cannot read calibration at {}: {reason}; starting uncalibrated",
                path.display()
            )),
        }
    }
}

/// File store rooted at an explicit config directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Store {
    root: PathBuf,
}

impl Store {
    /// Creates a store for `root`; no directory is created until a write.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Config root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path of `settings.toml`.
    #[must_use]
    pub fn settings_path(&self) -> PathBuf {
        self.root.join(SETTINGS_FILE)
    }

    /// Path of `calibration.json`.
    #[must_use]
    pub fn calibration_path(&self) -> PathBuf {
        self.root.join(CALIBRATION_FILE)
    }

    /// Loads settings, falling back to defaults with a warning on bad input.
    #[must_use]
    pub fn load_settings(&self) -> SettingsLoad {
        let path = self.settings_path();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return SettingsLoad::Defaulted {
                    settings: Settings::default(),
                    warning: None,
                };
            }
            Err(err) => {
                return SettingsLoad::Defaulted {
                    settings: Settings::default(),
                    warning: Some(format!(
                        "warning: cannot read {}: {err}; using default settings",
                        path.display()
                    )),
                };
            }
        };
        match toml::from_str::<Settings>(&text) {
            Ok(settings) => match settings.validate() {
                Ok(()) => SettingsLoad::Loaded(settings),
                Err(err) => self.repair_invalid_settings(&path, err.to_string()),
            },
            Err(err) => self.repair_invalid_settings(&path, err.to_string()),
        }
    }

    fn repair_invalid_settings(&self, path: &Path, reason: String) -> SettingsLoad {
        let defaults = Settings::default();
        let target = quarantine_path(path, unix_ms());
        let warning = match fs::rename(path, &target) {
            Ok(()) => match self.save_settings(&defaults) {
                Ok(()) => format!(
                    "warning: ignoring invalid {} ({reason}); quarantined to {} and restored defaults",
                    path.display(),
                    target.display()
                ),
                Err(error) => format!(
                    "warning: ignoring invalid {} ({reason}); quarantined to {} but could not rewrite defaults: {error}",
                    path.display(),
                    target.display()
                ),
            },
            Err(error) => format!(
                "warning: ignoring invalid {} ({reason}); using defaults; quarantine failed: {error}",
                path.display()
            ),
        };
        SettingsLoad::Defaulted {
            settings: defaults,
            warning: Some(warning),
        }
    }

    /// Validates and atomically writes `settings.toml`.
    pub fn save_settings(&self, settings: &Settings) -> Result<(), StoreError> {
        settings.validate()?;
        let text = toml::to_string_pretty(settings)?;
        write_atomic(&self.settings_path(), text.as_bytes())?;
        Ok(())
    }

    /// Loads calibration, quarantining invalid files and refusing other versions.
    #[must_use]
    pub fn load_calibration(&self) -> CalibrationLoad {
        let path = self.calibration_path();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return CalibrationLoad::Absent;
            }
            Err(err) => {
                return CalibrationLoad::ReadFailed {
                    path,
                    reason: err.to_string(),
                };
            }
        };
        let value: serde_json::Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(err) => return self.quarantine(&path, format!("invalid JSON: {err}")),
        };
        let Some(found) = value.get("version").and_then(serde_json::Value::as_u64) else {
            return self.quarantine(&path, "missing integer schema version".into());
        };
        if found != u64::from(CALIBRATION_SCHEMA_VERSION) {
            return CalibrationLoad::UnsupportedVersion {
                path,
                found,
                supported: CALIBRATION_SCHEMA_VERSION,
            };
        }
        let calibration: CalibrationFile = match serde_json::from_value(value) {
            Ok(calibration) => calibration,
            Err(err) => return self.quarantine(&path, format!("schema error: {err}")),
        };
        if let Err(err) = calibration.validate() {
            return self.quarantine(&path, format!("validation failed: {err}"));
        }
        CalibrationLoad::Loaded(calibration)
    }

    /// Validates and atomically writes `calibration.json`.
    pub fn save_calibration(&self, calibration: &CalibrationFile) -> Result<(), StoreError> {
        calibration.validate()?;
        let mut bytes = serde_json::to_vec_pretty(calibration)?;
        bytes.push(b'\n');
        write_atomic(&self.calibration_path(), &bytes)?;
        Ok(())
    }

    fn quarantine(&self, path: &Path, reason: String) -> CalibrationLoad {
        let target = quarantine_path(path, unix_ms());
        match fs::rename(path, &target) {
            Ok(()) => CalibrationLoad::Quarantined {
                path: target,
                reason,
            },
            Err(err) => CalibrationLoad::ReadFailed {
                path: path.to_path_buf(),
                reason: format!("invalid calibration ({reason}); quarantine rename failed: {err}"),
            },
        }
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn quarantine_path(path: &Path, timestamp_ms: u64) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or(CALIBRATION_FILE);
    let base = format!("{file_name}.corrupt-{timestamp_ms}");
    let mut candidate = parent.join(&base);
    let mut suffix: u32 = 0;
    while candidate.exists() {
        suffix += 1;
        candidate = parent.join(format!("{base}-{suffix}"));
    }
    candidate
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), StoreError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let file_name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("dixi-data");
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_path = parent.join(format!(".{file_name}.{}.{counter}.tmp", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();
    if let Err(source) = result {
        let _ = fs::remove_file(&tmp_path);
        return Err(StoreError::Io {
            path: path.to_path_buf(),
            source,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarantine_path_avoids_collisions() {
        let dir = std::env::temp_dir().join(format!("dixi-quarantine-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        let source = dir.join(CALIBRATION_FILE);
        let first = quarantine_path(&source, 1234);
        assert_eq!(
            first.file_name().and_then(OsStr::to_str),
            Some("calibration.json.corrupt-1234")
        );
        fs::write(&first, b"taken").expect("seed");
        let second = quarantine_path(&source, 1234);
        assert_eq!(
            second.file_name().and_then(OsStr::to_str),
            Some("calibration.json.corrupt-1234-1")
        );
        fs::write(&second, b"taken").expect("seed");
        let third = quarantine_path(&source, 1234);
        assert_eq!(
            third.file_name().and_then(OsStr::to_str),
            Some("calibration.json.corrupt-1234-2")
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
