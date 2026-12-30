#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use dixi_core::settings::ExecutionProvider;
use dixi_vision::{FaceTracker, Frame, Runtime};
use image::GenericImageView;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct FixtureFile {
    pub version: u32,
    pub categories: Vec<String>,
    pub images: BTreeMap<String, ImageFixture>,
}

#[derive(Debug, Deserialize)]
pub struct ImageFixture {
    pub width: u32,
    pub height: u32,
    pub expected: Option<ExpectedFace>,
}

#[derive(Debug, Deserialize)]
pub struct ExpectedFace {
    pub landmarks: Vec<[f64; 3]>,
    pub bounding_box: [f64; 4],
    pub key_points: ExpectedKeyPoints,
    pub head_pose: ExpectedHeadPose,
    pub presence_score: f64,
    pub expression_scores: Vec<f64>,
    pub expressions: Vec<ExpectedExpression>,
}

#[derive(Debug, Deserialize)]
pub struct ExpectedKeyPoints {
    pub left_eye: [f64; 2],
    pub right_eye: [f64; 2],
    pub nose_tip: [f64; 2],
    pub mouth_center: [f64; 2],
}

#[derive(Debug, Deserialize, Clone, Copy)]
pub struct ExpectedHeadPose {
    pub tilt_degrees: f64,
    pub turn_degrees: f64,
}

#[derive(Debug, Deserialize)]
pub struct ExpectedExpression {
    pub name: String,
    pub score: f64,
}

pub fn load_fixtures() -> FixtureFile {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/face/fixtures.json");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

pub fn image_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/face/images")
        .join(name)
}

pub fn load_frame(name: &str) -> Frame {
    let path = image_path(name);
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let image = image::load_from_memory(&bytes)
        .unwrap_or_else(|error| panic!("decode {}: {error}", path.display()));
    let (width, height) = image.dimensions();
    let rgb = image.to_rgb8().into_raw();
    Frame::new(width, height, rgb, 0, Instant::now())
        .unwrap_or_else(|error| panic!("frame {name}: {error}"))
}

pub fn cpu_face_tracker() -> FaceTracker {
    let runtime =
        Runtime::new(ExecutionProvider::Cpu).unwrap_or_else(|error| panic!("cpu runtime: {error}"));
    FaceTracker::new(&runtime).unwrap_or_else(|error| panic!("face tracker: {error}"))
}
