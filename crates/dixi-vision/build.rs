use std::env;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

use flate2::Compression;
use flate2::write::GzEncoder;

const MODELS: &[&str] = &[
    "palm_detection.onnx",
    "hand_landmarks.onnx",
    "face_detector.onnx",
    "face_landmarks_detector.onnx",
    "face_blendshapes.onnx",
];

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("out dir"));
    for name in MODELS {
        let source = manifest_dir.join("assets").join("models").join(name);
        println!("cargo:rerun-if-changed={}", source.display());
        let raw = fs::read(&source).unwrap_or_else(|error| {
            panic!(
                "failed to read embedded model {}: {error}",
                source.display()
            );
        });
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder
            .write_all(&raw)
            .unwrap_or_else(|error| panic!("failed to compress {name}: {error}"));
        let compressed = encoder
            .finish()
            .unwrap_or_else(|error| panic!("failed to finish compressing {name}: {error}"));
        let destination = out_dir.join(format!("{name}.gz"));
        fs::write(&destination, compressed).unwrap_or_else(|error| {
            panic!("failed to write {}: {error}", destination.display());
        });
    }
}
