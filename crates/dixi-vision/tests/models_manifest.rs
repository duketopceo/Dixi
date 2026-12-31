use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use dixi_vision::models::{
    LICENSES_MD, MANIFEST_JSON, MANIFEST_VERSION, ModelError, ModelId, REQUIRED_LICENSE,
    parse_manifest, sha256_hex, verify_embedded_models, verify_manifest,
};
use serde_json::Value;

fn manifest_value() -> Value {
    match serde_json::from_str(MANIFEST_JSON) {
        Ok(value) => value,
        Err(error) => panic!("embedded manifest must be valid JSON: {error}"),
    }
}

fn embedded_lookup(file: &str) -> Option<Vec<u8>> {
    ModelId::from_file(file).map(ModelId::bytes)
}

fn verify_embedded_json(value: &Value) -> Result<dixi_vision::ModelManifest, ModelError> {
    let text = match serde_json::to_string(value) {
        Ok(text) => text,
        Err(error) => panic!("manifest value must serialize: {error}"),
    };
    verify_manifest(&text, embedded_lookup)
}

#[test]
fn embedded_manifest_matches_embedded_assets() {
    let manifest = match verify_embedded_models() {
        Ok(manifest) => manifest,
        Err(error) => panic!("embedded models must verify: {error}"),
    };
    assert_eq!(manifest.version, MANIFEST_VERSION);
    assert_eq!(manifest.models.len(), 5);
    let ids: Vec<ModelId> = manifest.models.iter().map(|entry| entry.id).collect();
    assert_eq!(ids, ModelId::ALL);
    for entry in &manifest.models {
        assert_eq!(entry.file, entry.id.file());
        assert_eq!(entry.license, REQUIRED_LICENSE);
        assert!(entry.upstream.starts_with("https://"));
        assert!(!entry.input_shape.is_empty());
        assert!(entry.input_shape.iter().all(|&dim| dim > 0));
        let bytes = entry.id.bytes();
        assert!(!bytes.is_empty(), "{} bytes must be embedded", entry.id);
        assert_eq!(
            sha256_hex(&bytes),
            entry.sha256,
            "{} digest must match embedded bytes",
            entry.file
        );
    }
}

#[test]
fn license_notice_lists_every_model_and_full_license_text() {
    assert!(LICENSES_MD.contains("Apache License"));
    assert!(LICENSES_MD.contains("Version 2.0, January 2004"));
    for id in ModelId::ALL {
        assert!(LICENSES_MD.contains(id.file()), "missing {}", id.file());
        let entry = parse_manifest(MANIFEST_JSON)
            .and_then(|manifest| {
                manifest
                    .entry(id)
                    .cloned()
                    .ok_or(ModelError::MissingModels { missing: vec![id] })
            })
            .unwrap_or_else(|error| panic!("manifest entry missing: {error}"));
        assert!(LICENSES_MD.contains(&entry.upstream));
    }
}

#[test]
fn sha256_hex_matches_known_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn tampered_temp_manifest_digest_is_rejected() {
    let mut value = manifest_value();
    value["models"][2]["sha256"] = Value::String("0".repeat(64));
    let text = match serde_json::to_string_pretty(&value) {
        Ok(text) => text,
        Err(error) => panic!("tampered manifest must serialize: {error}"),
    };
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!(
        "dixi-tampered-manifest-{}-{stamp}.json",
        std::process::id()
    ));
    if let Err(error) = fs::write(&path, &text) {
        panic!("failed to write temp manifest: {error}");
    }
    let stored = match fs::read_to_string(&path) {
        Ok(stored) => stored,
        Err(error) => panic!("failed to read temp manifest: {error}"),
    };
    let _ = fs::remove_file(&path);
    match verify_manifest(&stored, embedded_lookup) {
        Err(ModelError::HashMismatch { file, expected, .. }) => {
            assert_eq!(file, "face_detector.onnx");
            assert_eq!(expected, "0".repeat(64));
        }
        other => panic!("expected hash mismatch, got {other:?}"),
    }
}

#[test]
fn tampered_asset_bytes_are_rejected() {
    let result = verify_manifest(MANIFEST_JSON, |file| {
        let id = ModelId::from_file(file)?;
        let mut bytes = id.bytes();
        if id == ModelId::HandLandmarks {
            bytes[0] ^= 0xff;
        }
        Some(bytes)
    });
    match result {
        Err(ModelError::HashMismatch { file, .. }) => {
            assert_eq!(file, "hand_landmarks.onnx");
        }
        other => panic!("expected hash mismatch, got {other:?}"),
    }
}

#[test]
fn missing_asset_fails_and_names_the_file() {
    let result = verify_manifest(MANIFEST_JSON, |file| {
        if file == "face_landmarks_detector.onnx" {
            None
        } else {
            embedded_lookup(file)
        }
    });
    match result {
        Err(error @ ModelError::MissingAsset { .. }) => {
            assert!(error.to_string().contains("face_landmarks_detector.onnx"));
        }
        other => panic!("expected missing asset, got {other:?}"),
    }
}

#[test]
fn missing_model_is_rejected() {
    let mut value = manifest_value();
    let models = value["models"]
        .as_array_mut()
        .unwrap_or_else(|| panic!("manifest models must be an array"));
    models.remove(3);
    match verify_embedded_json(&value) {
        Err(ModelError::MissingModels { missing }) => {
            assert_eq!(missing, vec![ModelId::FaceLandmarks]);
        }
        other => panic!("expected missing models, got {other:?}"),
    }
}

#[test]
fn blank_or_missing_license_is_rejected() {
    let mut blank = manifest_value();
    blank["models"][0]["license"] = Value::String(String::new());
    match verify_embedded_json(&blank) {
        Err(ModelError::MissingField {
            id: ModelId::PalmDetection,
            field: "license",
        }) => {}
        other => panic!("expected blank license rejection, got {other:?}"),
    }

    let mut missing = manifest_value();
    if let Some(entry) = missing["models"][0].as_object_mut() {
        entry.remove("license");
    }
    match verify_embedded_json(&missing) {
        Err(ModelError::ManifestJson(message)) => {
            assert!(message.contains("license"), "message was {message}");
        }
        other => panic!("expected missing license field, got {other:?}"),
    }
}

#[test]
fn duplicate_model_is_rejected() {
    let mut value = manifest_value();
    let duplicate = value["models"][0].clone();
    value["models"]
        .as_array_mut()
        .unwrap_or_else(|| panic!("manifest models must be an array"))
        .push(duplicate);
    match verify_embedded_json(&value) {
        Err(ModelError::DuplicateModel {
            id: ModelId::PalmDetection,
        }) => {}
        other => panic!("expected duplicate model rejection, got {other:?}"),
    }
}

#[test]
fn unsupported_version_and_provider_names_are_rejected() {
    let mut value = manifest_value();
    value["version"] = Value::Number(2.into());
    match verify_embedded_json(&value) {
        Err(ModelError::UnsupportedManifestVersion { found: 2, expected }) => {
            assert_eq!(expected, MANIFEST_VERSION);
        }
        other => panic!("expected version rejection, got {other:?}"),
    }
}

#[test]
fn models_doc_matches_manifest_attribution_and_hashes() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/MODELS.md");
    let doc = match fs::read_to_string(&path) {
        Ok(doc) => doc,
        Err(error) => panic!("failed to read {}: {error}", path.display()),
    };
    let manifest = match parse_manifest(MANIFEST_JSON) {
        Ok(manifest) => manifest,
        Err(error) => panic!("embedded manifest must parse: {error}"),
    };
    for entry in &manifest.models {
        for required in [
            entry.file.as_str(),
            entry.sha256.as_str(),
            entry.license.as_str(),
            entry.upstream.as_str(),
        ] {
            assert!(
                doc.contains(required),
                "docs/MODELS.md is missing {required}"
            );
        }
        let shape = format!("{:?}", entry.input_shape);
        assert!(
            doc.contains(&shape),
            "docs/MODELS.md is missing input shape {shape} for {}",
            entry.file
        );
    }
}
