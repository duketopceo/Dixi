#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use dixi_core::landmarks::Landmark;
use dixi_core::scene::Hand;
use dixi_vision::{Frame, HandDetection};
use image::GenericImageView;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct FixtureFile {
    pub images: BTreeMap<String, ImageFixture>,
}

#[derive(Debug, Deserialize)]
pub struct ImageFixture {
    pub width: u32,
    pub height: u32,
    pub expected_palms: Vec<ExpectedPalm>,
    pub mediapipe_hands: Vec<MediaPipeHand>,
    pub onnx_hands: Vec<OnnxHand>,
}

#[derive(Debug, Deserialize)]
pub struct ExpectedPalm {
    pub bbox: [f32; 4],
    pub score: f64,
}

#[derive(Debug, Deserialize)]
pub struct MediaPipeHand {
    pub handedness: String,
    pub score: f64,
    pub landmarks: Vec<[f64; 3]>,
}

#[derive(Debug, Deserialize)]
pub struct OnnxHand {
    pub palm_bbox: [f32; 4],
    pub palm_score: f64,
    pub confidence: f64,
    pub landmarks: Vec<[f64; 3]>,
    pub geometric_handedness: String,
    pub expected_track_label: String,
    pub gesture: String,
    pub pinch_strength: f64,
    pub wrist: [f64; 2],
}

pub fn load_fixtures() -> FixtureFile {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hand/fixtures.json");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("parse {}: {error}", path.display()))
}

pub fn image_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/hand/images")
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

pub fn fixture_landmarks(hand: &OnnxHand) -> Vec<Landmark> {
    hand.landmarks
        .iter()
        .map(|point| Landmark::new(point[0], point[1], point[2]))
        .collect()
}

pub fn fixture_detection(hand: &OnnxHand) -> HandDetection {
    HandDetection {
        landmarks: fixture_landmarks(hand),
        palm_bbox: hand.palm_bbox,
        confidence: hand.confidence,
        geometric_handedness: parse_hand(&hand.geometric_handedness),
    }
}

pub fn parse_hand(label: &str) -> Hand {
    match label {
        "left" => Hand::Left,
        "right" => Hand::Right,
        other => panic!("unknown hand label {other}"),
    }
}

pub fn hand_label(hand: Hand) -> &'static str {
    match hand {
        Hand::Left => "left",
        Hand::Right => "right",
    }
}

pub fn translate_landmarks(landmarks: &[Landmark], target_wrist: [f64; 2]) -> Vec<Landmark> {
    let base = landmarks[0];
    let dx = target_wrist[0] - base.x;
    let dy = target_wrist[1] - base.y;
    landmarks
        .iter()
        .map(|point| Landmark::new(point.x + dx, point.y + dy, point.z))
        .collect()
}

pub fn nearest_fixture_hand(fixture: &ImageFixture, wrist: [f64; 2]) -> &OnnxHand {
    fixture
        .onnx_hands
        .iter()
        .min_by(|left, right| {
            let left_distance = (left.wrist[0] - wrist[0]).hypot(left.wrist[1] - wrist[1]);
            let right_distance = (right.wrist[0] - wrist[0]).hypot(right.wrist[1] - wrist[1]);
            left_distance.total_cmp(&right_distance)
        })
        .unwrap_or_else(|| panic!("fixture has no hands"))
}

use dixi_core::settings::ExecutionProvider;
use dixi_vision::{HandTracker, Runtime, TrackerConfig};

pub fn cpu_tracker(config: TrackerConfig) -> HandTracker {
    let runtime =
        Runtime::new(ExecutionProvider::Cpu).unwrap_or_else(|error| panic!("cpu runtime: {error}"));
    HandTracker::new(&runtime, config).unwrap_or_else(|error| panic!("hand tracker: {error}"))
}
