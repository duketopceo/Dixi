//! Session bundle manifests and deterministic replay readers.

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dixi_core::gesture::Gesture;
use dixi_core::homography::Point2;
use dixi_core::landmarks::Landmark;
use dixi_core::scene::{FaceState, Hand};
use dixi_core::settings::Settings;
use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};

use crate::face::FaceTracker;
use crate::frame::Frame;
use crate::hand::{HandTracker, TrackedHand};
use crate::models::MANIFEST_JSON;
use crate::runtime::{ResolvedProvider, Runtime};

/// Manifest file name inside every bundle directory.
pub const BUNDLE_MANIFEST_FILE: &str = "manifest.json";
/// Bundle schema version understood by this build.
pub const BUNDLE_VERSION: u32 = 1;
/// Rune revision recorded in new bundle manifests.
pub const RUNE_REVISION: &str = "daaca0bcd83a32459fc5d83eef8cb32fd5b8331c";

/// Kind of session data stored in a bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BundleKind {
    Landmarks,
    Frames,
}

/// One bundle entry. Paths are relative to the bundle directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleEntry {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub file: String,
    pub sha256: String,
}

/// One model digest recorded with a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelDigest {
    pub id: String,
    pub sha256: String,
}

/// Bundle manifest written beside the recorded payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BundleManifest {
    pub version: u32,
    pub kind: BundleKind,
    pub created_unix_ms: u64,
    pub settings: Settings,
    pub model_hashes: Vec<ModelDigest>,
    pub rune_revision: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub entries: Vec<BundleEntry>,
}

impl BundleManifest {
    #[must_use]
    pub fn new(kind: BundleKind, settings: Settings) -> Self {
        let model_hashes = crate::models::parse_manifest(MANIFEST_JSON)
            .map(|manifest| {
                manifest
                    .models
                    .into_iter()
                    .map(|entry| ModelDigest {
                        id: entry.id.as_str().into(),
                        sha256: entry.sha256,
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            version: BUNDLE_VERSION,
            kind,
            created_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| {
                    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
                }),
            settings,
            model_hashes,
            rune_revision: RUNE_REVISION.into(),
            width: None,
            height: None,
            entries: Vec::new(),
        }
    }
}

/// One recorded hand in normalized image space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedHand {
    pub id: u64,
    pub hand: Hand,
    pub landmarks: Vec<Landmark>,
    pub confidence: f64,
}

/// Cursor state recorded for deterministic scene replay.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RecordedCursor {
    pub hand: Hand,
    pub position: [f64; 2],
    pub pinching: bool,
    pub gesture: Gesture,
}

/// One landmark-stream frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedFrame {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub cursors: Vec<RecordedCursor>,
    pub hands: Vec<RecordedHand>,
    pub face: Option<FaceState>,
}

/// One tracking frame produced by replaying frames through real models.
#[derive(Debug, Clone)]
pub struct TrackedReplay {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub hands: Vec<TrackedHand>,
    pub face: Option<FaceState>,
    pub provider: ResolvedProvider,
}

/// Replay and bundle failures.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid bundle manifest JSON: {0}")]
    ManifestJson(String),
    #[error("unsupported bundle version {found}; expected {expected}")]
    UnsupportedVersion { found: u32, expected: u32 },
    #[error("bundle entry path {file:?} escapes the bundle directory")]
    UnsafePath { file: String },
    #[error("bundle frame file is missing: {file}")]
    MissingFile { file: String },
    #[error("bundle file {file} hash mismatch: expected {expected}, got {actual}")]
    HashMismatch {
        file: String,
        expected: String,
        actual: String,
    },
    #[error("invalid bundle payload {file}: {reason}")]
    InvalidPayload { file: String, reason: String },
    #[error("bundle already exists at {path}; pass --overwrite to replace it")]
    AlreadyExists { path: PathBuf },
    #[error("frame capture failed during replay: {0}")]
    Frame(String),
    #[error("inference failed during replay: {0}")]
    Inference(String),
}

fn validate_relative(file: &str) -> Result<PathBuf, ReplayError> {
    let path = Path::new(file);
    if path.is_absolute()
        || path.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(ReplayError::UnsafePath {
            file: file.to_owned(),
        });
    }
    Ok(path.to_path_buf())
}

fn bundle_dir(path: &Path) -> PathBuf {
    if path.is_file() {
        path.parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf()
    } else {
        path.to_path_buf()
    }
}

fn manifest_path(path: &Path) -> PathBuf {
    if path.is_file() {
        path.to_path_buf()
    } else {
        path.join(BUNDLE_MANIFEST_FILE)
    }
}

/// Loads and validates a bundle manifest without reading its payloads.
pub fn load_bundle(path: &Path) -> Result<(BundleManifest, PathBuf), ReplayError> {
    let manifest_path = manifest_path(path);
    let bytes = fs::read(&manifest_path).map_err(|source| ReplayError::Io {
        path: manifest_path.clone(),
        source,
    })?;
    let manifest: BundleManifest =
        serde_json::from_slice(&bytes).map_err(|err| ReplayError::ManifestJson(err.to_string()))?;
    if manifest.version != BUNDLE_VERSION {
        return Err(ReplayError::UnsupportedVersion {
            found: manifest.version,
            expected: BUNDLE_VERSION,
        });
    }
    Ok((manifest, bundle_dir(&manifest_path)))
}

fn read_verified(dir: &Path, entry: &BundleEntry) -> Result<Vec<u8>, ReplayError> {
    let relative = validate_relative(&entry.file)?;
    let path = dir.join(relative);
    if !path.is_file() {
        return Err(ReplayError::MissingFile {
            file: entry.file.clone(),
        });
    }
    let bytes = fs::read(&path).map_err(|source| ReplayError::Io {
        path: path.clone(),
        source,
    })?;
    let actual = crate::models::sha256_hex(&bytes);
    if actual != entry.sha256 {
        return Err(ReplayError::HashMismatch {
            file: entry.file.clone(),
            expected: entry.sha256.clone(),
            actual,
        });
    }
    Ok(bytes)
}

/// Reader for landmark bundles. Timestamps always come from the manifest.
#[derive(Debug, Clone)]
pub struct LandmarkReplay {
    dir: PathBuf,
    manifest: BundleManifest,
    index: usize,
}

impl LandmarkReplay {
    pub fn open(path: &Path) -> Result<Self, ReplayError> {
        let (manifest, dir) = load_bundle(path)?;
        if manifest.kind != BundleKind::Landmarks {
            return Err(ReplayError::InvalidPayload {
                file: BUNDLE_MANIFEST_FILE.into(),
                reason: "expected a landmark bundle".into(),
            });
        }
        Ok(Self {
            dir,
            manifest,
            index: 0,
        })
    }

    #[must_use]
    pub fn manifest(&self) -> &BundleManifest {
        &self.manifest
    }

    /// Reads and verifies the next recorded landmark frame.
    pub fn next_frame(&mut self) -> Result<Option<RecordedFrame>, ReplayError> {
        let Some(entry) = self.manifest.entries.get(self.index).cloned() else {
            return Ok(None);
        };
        self.index += 1;
        let bytes = read_verified(&self.dir, &entry)?;
        let mut frame: RecordedFrame =
            serde_json::from_slice(&bytes).map_err(|err| ReplayError::InvalidPayload {
                file: entry.file.clone(),
                reason: err.to_string(),
            })?;
        frame.sequence = entry.sequence;
        frame.timestamp_ms = entry.timestamp_ms;
        Ok(Some(frame))
    }
}

/// Reader for compressed frame bundles. Decodes one frame at a time.
#[derive(Debug, Clone)]
pub struct FrameReplay {
    dir: PathBuf,
    manifest: BundleManifest,
    index: usize,
}

impl FrameReplay {
    pub fn open(path: &Path) -> Result<Self, ReplayError> {
        let (manifest, dir) = load_bundle(path)?;
        if manifest.kind != BundleKind::Frames {
            return Err(ReplayError::InvalidPayload {
                file: BUNDLE_MANIFEST_FILE.into(),
                reason: "expected a frame bundle".into(),
            });
        }
        Ok(Self {
            dir,
            manifest,
            index: 0,
        })
    }

    #[must_use]
    pub fn manifest(&self) -> &BundleManifest {
        &self.manifest
    }

    /// Reads the next frame and returns its manifest timestamp.
    pub fn next_frame(&mut self) -> Result<Option<(u64, u64, Frame)>, ReplayError> {
        let Some(entry) = self.manifest.entries.get(self.index).cloned() else {
            return Ok(None);
        };
        self.index += 1;
        let bytes = read_verified(&self.dir, &entry)?;
        let width = self
            .manifest
            .width
            .ok_or_else(|| ReplayError::InvalidPayload {
                file: BUNDLE_MANIFEST_FILE.into(),
                reason: "frame bundle has no width".into(),
            })?;
        let height = self
            .manifest
            .height
            .ok_or_else(|| ReplayError::InvalidPayload {
                file: BUNDLE_MANIFEST_FILE.into(),
                reason: "frame bundle has no height".into(),
            })?;
        let mut decoder = ZlibDecoder::new(bytes.as_slice());
        let mut rgb = Vec::new();
        decoder
            .read_to_end(&mut rgb)
            .map_err(|err| ReplayError::InvalidPayload {
                file: entry.file.clone(),
                reason: err.to_string(),
            })?;
        let base = Instant::now();
        let captured_at = base + Duration::from_millis(entry.timestamp_ms);
        let frame = Frame::new(width, height, rgb, entry.sequence, captured_at).map_err(|err| {
            ReplayError::InvalidPayload {
                file: entry.file.clone(),
                reason: err.to_string(),
            }
        })?;
        Ok(Some((entry.timestamp_ms, entry.sequence, frame)))
    }
}

/// Replays a frame bundle through the real hand and face trackers.
pub struct FrameTrackingReplay {
    frames: FrameReplay,
    hands: HandTracker,
    face: Option<FaceTracker>,
    provider: ResolvedProvider,
}

impl FrameTrackingReplay {
    pub fn new(path: &Path, runtime: &Runtime, face_tracking: bool) -> Result<Self, ReplayError> {
        let frames = FrameReplay::open(path)?;
        let provider = runtime.provider();
        let hands = HandTracker::new(runtime, crate::hand::TrackerConfig::default())
            .map_err(|err| ReplayError::Inference(err.to_string()))?;
        let face = if face_tracking {
            Some(FaceTracker::new(runtime).map_err(|err| ReplayError::Inference(err.to_string()))?)
        } else {
            None
        };
        Ok(Self {
            frames,
            hands,
            face,
            provider,
        })
    }

    #[must_use]
    pub fn manifest(&self) -> &BundleManifest {
        self.frames.manifest()
    }

    /// Runs the next decoded frame through inference.
    pub fn next_tracking(&mut self) -> Result<Option<TrackedReplay>, ReplayError> {
        let Some((timestamp_ms, sequence, frame)) = self.frames.next_frame()? else {
            return Ok(None);
        };
        let hands = self
            .hands
            .detect(&frame)
            .map_err(|err| ReplayError::Inference(err.to_string()))?;
        let face = match &self.face {
            Some(tracker) => tracker
                .detect(&frame)
                .map_err(|err| ReplayError::Inference(err.to_string()))?,
            None => None,
        };
        Ok(Some(TrackedReplay {
            sequence,
            timestamp_ms,
            hands,
            face,
            provider: self.provider,
        }))
    }
}

/// Converts recorded hands into the serializable landmark form.
#[must_use]
pub fn record_hands(hands: &[TrackedHand]) -> Vec<RecordedHand> {
    hands
        .iter()
        .map(|hand| RecordedHand {
            id: hand.id,
            hand: hand.hand,
            landmarks: hand.landmarks.clone(),
            confidence: hand.confidence,
        })
        .collect()
}

/// Mapping from normalized camera space to normalized projector space.
#[must_use]
pub fn project_point(
    point: Point2,
    homography: Option<&[f64; 9]>,
    mirror_uncalibrated: bool,
) -> Point2 {
    if let Some(matrix) = homography {
        let mut result = [0.0; 2];
        for (row, out) in result.iter_mut().enumerate() {
            let base = row * 3;
            let denominator = matrix[6] * point[0] + matrix[7] * point[1] + matrix[8];
            if denominator.abs() > 1e-12 {
                *out = (matrix[base] * point[0] + matrix[base + 1] * point[1] + matrix[base + 2])
                    / denominator;
            }
        }
        result
    } else if mirror_uncalibrated {
        [1.0 - point[0], point[1]]
    } else {
        point
    }
}

/// Stable JSON map used in tests and diagnostics.
#[must_use]
pub fn model_digest_map(manifest: &BundleManifest) -> BTreeMap<String, String> {
    manifest
        .model_hashes
        .iter()
        .map(|digest| (digest.id.clone(), digest.sha256.clone()))
        .collect()
}
