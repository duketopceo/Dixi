//! Writing session bundles with manifest hashes.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use dixi_core::settings::Settings;
use flate2::Compression;
use flate2::write::ZlibEncoder;

use crate::frame::Frame;
use crate::models::sha256_hex;
use crate::replay::{
    BundleEntry, BundleKind, BundleManifest, FrameReplay, RecordedFrame, ReplayError,
};

fn prepare_dir(path: &Path, overwrite: bool) -> Result<(), ReplayError> {
    if path.exists() {
        if !overwrite {
            return Err(ReplayError::AlreadyExists {
                path: path.to_path_buf(),
            });
        }
        if path.is_dir() {
            fs::remove_dir_all(path).map_err(|source| ReplayError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        } else {
            fs::remove_file(path).map_err(|source| ReplayError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        }
    }
    fs::create_dir_all(path).map_err(|source| ReplayError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), ReplayError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| ReplayError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(path, bytes).map_err(|source| ReplayError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn write_manifest(dir: &Path, manifest: &BundleManifest) -> Result<(), ReplayError> {
    let json = serde_json::to_vec_pretty(manifest)
        .map_err(|err| ReplayError::ManifestJson(err.to_string()))?;
    write_bytes(&dir.join(crate::replay::BUNDLE_MANIFEST_FILE), &json)
}

/// Records landmark frames. Refuses to replace an existing path unless `overwrite`.
pub fn record_landmark_bundle(
    path: &Path,
    frames: &[RecordedFrame],
    settings: Settings,
    overwrite: bool,
) -> Result<BundleManifest, ReplayError> {
    prepare_dir(path, overwrite)?;
    let mut manifest = BundleManifest::new(BundleKind::Landmarks, settings);
    for (index, frame) in frames.iter().enumerate() {
        let file = format!("landmarks/{index:06}.json");
        let mut normalized = frame.clone();
        normalized.sequence = index as u64;
        let bytes = serde_json::to_vec(&normalized)
            .map_err(|err| ReplayError::ManifestJson(err.to_string()))?;
        write_bytes(&path.join(&file), &bytes)?;
        manifest.entries.push(BundleEntry {
            sequence: normalized.sequence,
            timestamp_ms: normalized.timestamp_ms,
            sha256: sha256_hex(&bytes),
            file,
        });
    }
    write_manifest(path, &manifest)?;
    Ok(manifest)
}

/// Compresses one RGB frame with zlib.
fn encode_frame(frame: &Frame) -> Result<Vec<u8>, ReplayError> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(&frame.rgb)
        .map_err(|err| ReplayError::InvalidPayload {
            file: format!("frame-{}", frame.sequence),
            reason: err.to_string(),
        })?;
    encoder.finish().map_err(|err| ReplayError::InvalidPayload {
        file: format!("frame-{}", frame.sequence),
        reason: err.to_string(),
    })
}

/// Records compressed RGB frames. Refuses to replace an existing path unless `overwrite`.
pub fn record_frame_bundle(
    path: &Path,
    frames: &[(u64, Frame)],
    settings: Settings,
    overwrite: bool,
) -> Result<BundleManifest, ReplayError> {
    let first = frames.first().map(|(_, frame)| (frame.width, frame.height));
    prepare_dir(path, overwrite)?;
    let mut manifest = BundleManifest::new(BundleKind::Frames, settings);
    if let Some((width, height)) = first {
        manifest.width = Some(width);
        manifest.height = Some(height);
    }
    for (index, (timestamp_ms, frame)) in frames.iter().enumerate() {
        if let Some((width, height)) = first
            && (frame.width != width || frame.height != height)
        {
            return Err(ReplayError::InvalidPayload {
                file: format!("frame-{index}"),
                reason: "all frames in a bundle must share dimensions".into(),
            });
        }
        let file = format!("frames/{index:06}.z");
        let bytes = encode_frame(frame)?;
        write_bytes(&path.join(&file), &bytes)?;
        manifest.entries.push(BundleEntry {
            sequence: index as u64,
            timestamp_ms: *timestamp_ms,
            sha256: sha256_hex(&bytes),
            file,
        });
    }
    write_manifest(path, &manifest)?;
    Ok(manifest)
}

/// Convenience wrapper used by the CLI bench command.
pub fn bundle_paths(path: &Path) -> (PathBuf, PathBuf) {
    (
        path.to_path_buf(),
        path.join(crate::replay::BUNDLE_MANIFEST_FILE),
    )
}

/// Validates that a frame bundle can be opened.
pub fn validate_frame_bundle(path: &Path) -> Result<BundleManifest, ReplayError> {
    Ok(FrameReplay::open(path)?.manifest().clone())
}
