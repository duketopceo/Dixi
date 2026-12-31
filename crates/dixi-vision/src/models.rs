//! Embedded ONNX model assets, manifest parsing, and SHA-256 verification.
//!
//! Models ship inside the binary. [`verify_embedded_models`] checks that the
//! manifest describes exactly the five expected models and that every embedded
//! byte blob matches its recorded digest.

use std::collections::BTreeSet;
use std::fmt;
use std::io::Read;
use std::str::FromStr;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Embedded manifest describing every model shipped in the binary.
pub const MANIFEST_JSON: &str = include_str!("../assets/models/MANIFEST.json");
/// Embedded license notice and full Apache-2.0 text for the model bundle.
pub const LICENSES_MD: &str = include_str!("../assets/models/LICENSES.md");
/// Manifest schema version understood by this build.
pub const MANIFEST_VERSION: u32 = 1;
/// License required for every bundled model.
pub const REQUIRED_LICENSE: &str = "Apache-2.0";

/// Identifier for one of the five embedded vision models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelId {
    /// MediaPipe palm detector from OpenCV Zoo (192 px input).
    PalmDetection,
    /// MediaPipe hand landmark model from OpenCV Zoo (224 px input).
    HandLandmarks,
    /// MediaPipe BlazeFace-style face detector (128 px input).
    FaceDetection,
    /// MediaPipe face landmark detector (256 px input).
    FaceLandmarks,
    /// MediaPipe face blendshape scorer (146 input points).
    FaceBlendshapes,
}

impl ModelId {
    /// Every model the bundle must contain, in manifest order.
    pub const ALL: [ModelId; 5] = [
        ModelId::PalmDetection,
        ModelId::HandLandmarks,
        ModelId::FaceDetection,
        ModelId::FaceLandmarks,
        ModelId::FaceBlendshapes,
    ];

    /// Stable identifier used in the manifest and logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            ModelId::PalmDetection => "palm_detection",
            ModelId::HandLandmarks => "hand_landmarks",
            ModelId::FaceDetection => "face_detection",
            ModelId::FaceLandmarks => "face_landmarks",
            ModelId::FaceBlendshapes => "face_blendshapes",
        }
    }

    /// Asset file name recorded in the manifest.
    pub const fn file(self) -> &'static str {
        match self {
            ModelId::PalmDetection => "palm_detection.onnx",
            ModelId::HandLandmarks => "hand_landmarks.onnx",
            ModelId::FaceDetection => "face_detector.onnx",
            ModelId::FaceLandmarks => "face_landmarks_detector.onnx",
            ModelId::FaceBlendshapes => "face_blendshapes.onnx",
        }
    }

    /// Raw ONNX bytes compiled into the binary.
    ///
    /// Models are gzip-compressed at build time to keep the bundle small. Each
    /// call returns an owned copy and drops the decompression buffer on exit.
    pub fn bytes(self) -> Vec<u8> {
        match self {
            ModelId::PalmDetection => decode_model(
                "palm_detection.onnx",
                include_bytes!(concat!(env!("OUT_DIR"), "/palm_detection.onnx.gz")),
            ),
            ModelId::HandLandmarks => decode_model(
                "hand_landmarks.onnx",
                include_bytes!(concat!(env!("OUT_DIR"), "/hand_landmarks.onnx.gz")),
            ),
            ModelId::FaceDetection => decode_model(
                "face_detector.onnx",
                include_bytes!(concat!(env!("OUT_DIR"), "/face_detector.onnx.gz")),
            ),
            ModelId::FaceLandmarks => decode_model(
                "face_landmarks_detector.onnx",
                include_bytes!(concat!(env!("OUT_DIR"), "/face_landmarks_detector.onnx.gz")),
            ),
            ModelId::FaceBlendshapes => decode_model(
                "face_blendshapes.onnx",
                include_bytes!(concat!(env!("OUT_DIR"), "/face_blendshapes.onnx.gz")),
            ),
        }
    }

    /// Resolves a manifest file name to its embedded model.
    pub fn from_file(file: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|model| model.file() == file)
    }

    /// Resolves a manifest identifier to its embedded model.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|model| model.as_str() == id)
    }
}

impl fmt::Display for ModelId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for ModelId {
    type Err = ModelError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_id(value).ok_or_else(|| ModelError::UnknownModel {
            id: value.to_string(),
        })
    }
}

/// One model listed in the manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelEntry {
    /// Model identifier.
    pub id: ModelId,
    /// Asset file name; must match [`ModelId::file`].
    pub file: String,
    /// Lowercase hex SHA-256 digest of the asset bytes.
    pub sha256: String,
    /// License identifier; must be Apache-2.0.
    pub license: String,
    /// Upstream project URL for the asset.
    pub upstream: String,
    /// Fixed NCHW/NHWC input shape used for warmup and validation.
    pub input_shape: Vec<usize>,
}

/// Parsed model manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelManifest {
    /// Manifest schema version.
    pub version: u32,
    /// Models in the bundle.
    pub models: Vec<ModelEntry>,
}

impl ModelManifest {
    /// Returns the manifest entry for `id`.
    pub fn entry(&self, id: ModelId) -> Option<&ModelEntry> {
        self.models.iter().find(|entry| entry.id == id)
    }
}

/// Manifest, asset, and model lookup failures.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ModelError {
    /// Manifest text is not valid JSON or does not match the schema.
    #[error("invalid model manifest JSON: {0}")]
    ManifestJson(String),
    /// Manifest version is not supported by this build.
    #[error("unsupported model manifest version {found}; expected {expected}")]
    UnsupportedManifestVersion {
        /// Version found in the manifest.
        found: u32,
        /// Version understood by this build.
        expected: u32,
    },
    /// The same model id appears more than once.
    #[error("model manifest lists {id} more than once")]
    DuplicateModel {
        /// Repeated model.
        id: ModelId,
    },
    /// One or more required models are absent.
    #[error("model manifest is missing required models: {}", format_ids(missing))]
    MissingModels {
        /// Models absent from the manifest.
        missing: Vec<ModelId>,
    },
    /// A required text field is empty.
    #[error("model {id} field {field} must not be empty")]
    MissingField {
        /// Model whose field is empty.
        id: ModelId,
        /// Field name.
        field: &'static str,
    },
    /// The file name does not match the model id.
    #[error("model {id} uses file {file}; expected {expected}")]
    FileMismatch {
        /// Model whose file name disagrees.
        id: ModelId,
        /// File name found in the manifest.
        file: String,
        /// File name required for the model.
        expected: &'static str,
    },
    /// The license field is not the required license.
    #[error("model {id} has license {license}; expected {REQUIRED_LICENSE}")]
    UnsupportedLicense {
        /// Model with the invalid license.
        id: ModelId,
        /// License found in the manifest.
        license: String,
    },
    /// SHA-256 field is not 64 hex characters.
    #[error("model {id} has invalid SHA-256 value {value:?}")]
    InvalidSha256 {
        /// Model with the invalid digest.
        id: ModelId,
        /// Digest text found in the manifest.
        value: String,
    },
    /// Upstream field is not an HTTPS URL.
    #[error("model {id} has invalid upstream URL {value:?}")]
    InvalidUpstream {
        /// Model with the invalid URL.
        id: ModelId,
        /// URL found in the manifest.
        value: String,
    },
    /// Input shape is empty or contains a zero dimension.
    #[error("model {id} has an invalid input shape")]
    InvalidInputShape {
        /// Model with the invalid shape.
        id: ModelId,
    },
    /// No embedded asset exists for a manifest file.
    #[error("missing embedded model asset: {file}")]
    MissingAsset {
        /// File name that could not be resolved.
        file: String,
    },
    /// Computed digest disagrees with the manifest.
    #[error("SHA-256 mismatch for {file}: expected {expected}, computed {actual}")]
    HashMismatch {
        /// File whose digest disagrees.
        file: String,
        /// Digest recorded in the manifest.
        expected: String,
        /// Digest computed from the bytes.
        actual: String,
    },
    /// Model id string is not recognized.
    #[error("unknown model id {id:?}")]
    UnknownModel {
        /// Unrecognized identifier.
        id: String,
    },
}

fn format_ids(ids: &[ModelId]) -> String {
    ids.iter()
        .map(|id| id.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Parses and validates a manifest without checking asset bytes.
pub fn parse_manifest(json: &str) -> Result<ModelManifest, ModelError> {
    let manifest: ModelManifest =
        serde_json::from_str(json).map_err(|error| ModelError::ManifestJson(error.to_string()))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

fn validate_manifest(manifest: &ModelManifest) -> Result<(), ModelError> {
    if manifest.version != MANIFEST_VERSION {
        return Err(ModelError::UnsupportedManifestVersion {
            found: manifest.version,
            expected: MANIFEST_VERSION,
        });
    }
    let mut seen = BTreeSet::new();
    for entry in &manifest.models {
        let id = entry.id;
        if !seen.insert(id) {
            return Err(ModelError::DuplicateModel { id });
        }
        if entry.file.trim().is_empty() {
            return Err(ModelError::MissingField { id, field: "file" });
        }
        if entry.file != id.file() {
            return Err(ModelError::FileMismatch {
                id,
                file: entry.file.clone(),
                expected: id.file(),
            });
        }
        if entry.license.trim().is_empty() {
            return Err(ModelError::MissingField {
                id,
                field: "license",
            });
        }
        if entry.license != REQUIRED_LICENSE {
            return Err(ModelError::UnsupportedLicense {
                id,
                license: entry.license.clone(),
            });
        }
        if !is_sha256_hex(&entry.sha256) {
            return Err(ModelError::InvalidSha256 {
                id,
                value: entry.sha256.clone(),
            });
        }
        if entry.upstream.trim().is_empty() {
            return Err(ModelError::MissingField {
                id,
                field: "upstream",
            });
        }
        if !entry.upstream.starts_with("https://") {
            return Err(ModelError::InvalidUpstream {
                id,
                value: entry.upstream.clone(),
            });
        }
        let element_count = entry
            .input_shape
            .iter()
            .try_fold(1_usize, |total, &dim| total.checked_mul(dim));
        if entry.input_shape.is_empty() || entry.input_shape.contains(&0) || element_count.is_none()
        {
            return Err(ModelError::InvalidInputShape { id });
        }
    }
    let missing: Vec<ModelId> = ModelId::ALL
        .into_iter()
        .filter(|id| !seen.contains(id))
        .collect();
    if !missing.is_empty() {
        return Err(ModelError::MissingModels { missing });
    }
    Ok(())
}

/// Parses, validates, and hash-verifies a manifest against looked-up bytes.
///
/// The lookup returns raw bytes for a manifest file name, or `None` when the
/// asset is missing. Missing assets fail with the offending file name.
pub fn verify_manifest<B: AsRef<[u8]>>(
    json: &str,
    mut lookup: impl FnMut(&str) -> Option<B>,
) -> Result<ModelManifest, ModelError> {
    let manifest = parse_manifest(json)?;
    for entry in &manifest.models {
        let Some(bytes) = lookup(&entry.file) else {
            return Err(ModelError::MissingAsset {
                file: entry.file.clone(),
            });
        };
        let actual = sha256_hex(bytes.as_ref());
        if !actual.eq_ignore_ascii_case(&entry.sha256) {
            return Err(ModelError::HashMismatch {
                file: entry.file.clone(),
                expected: entry.sha256.clone(),
                actual,
            });
        }
    }
    Ok(manifest)
}

fn decode_model(name: &str, compressed: &[u8]) -> Vec<u8> {
    let mut decoder = GzDecoder::new(compressed);
    let mut raw = Vec::new();
    if let Err(error) = decoder.read_to_end(&mut raw) {
        panic!("failed to decompress embedded model {name}: {error}");
    }
    raw
}

/// Verifies the compiled-in manifest against the compiled-in model bytes.
pub fn verify_embedded_models() -> Result<ModelManifest, ModelError> {
    verify_manifest(MANIFEST_JSON, |file| {
        ModelId::from_file(file).map(ModelId::bytes)
    })
}

/// Computes a lowercase hex SHA-256 digest.
pub fn sha256_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}
