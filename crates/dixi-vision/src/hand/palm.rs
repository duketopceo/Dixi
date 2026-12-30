//! Palm detector preprocessing, anchor decoding, and non-max suppression.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use super::decode::PALM_INPUT;
use super::{HandError, PALM_NMS_THRESHOLD, PALM_SCORE_THRESHOLD};
use crate::frame::Frame;
use crate::imageops::{resize_bilinear, rgb_to_f32};
use crate::models::ModelId;
use crate::runtime::ModelOutput;

/// Number of palm detector anchors across the coarse and fine grids.
pub const ANCHOR_COUNT: usize = 2016;
/// Values per anchor in the box-and-landmark output tensor.
const VALUES_PER_ANCHOR: usize = 18;

/// One decoded palm candidate in original frame pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct PalmCandidate {
    /// Axis-aligned box `[x1, y1, x2, y2]` in frame pixels.
    pub bbox: [f32; 4],
    /// Seven palm keypoints in frame pixels.
    pub landmarks: [[f32; 2]; 7],
    /// Sigmoid detection score.
    pub score: f64,
}

static ANCHORS: LazyLock<Vec<[f32; 2]>> = LazyLock::new(|| {
    let mut anchors = Vec::with_capacity(ANCHOR_COUNT);
    for row in 0..24 {
        for col in 0..24 {
            let center = [(col as f32 + 0.5) / 24.0, (row as f32 + 0.5) / 24.0];
            anchors.push(center);
            anchors.push(center);
        }
    }
    for row in 0..12 {
        for col in 0..12 {
            let center = [(col as f32 + 0.5) / 12.0, (row as f32 + 0.5) / 12.0];
            for _ in 0..6 {
                anchors.push(center);
            }
        }
    }
    anchors
});

/// Returns the fixed 2016 palm detector anchors in model order.
#[must_use]
pub fn anchors() -> &'static [[f32; 2]] {
    &ANCHORS
}

/// Letterboxed palm input tensor plus the transform metadata for decoding.
#[derive(Debug, Clone)]
pub(crate) struct PalmInput {
    pub data: Vec<f32>,
    pub pad_bias: [f64; 2],
    pub frame_width: u32,
    pub frame_height: u32,
}

/// Resizes and black-pads a frame to the 192 px palm detector input.
pub(crate) fn preprocess(frame: &Frame) -> PalmInput {
    let width = frame.width as usize;
    let height = frame.height as usize;
    let ratio = (PALM_INPUT as f64 / height as f64).min(PALM_INPUT as f64 / width as f64);
    let mut pad_bias = [0.0_f64; 2];
    let padded = if width == PALM_INPUT && height == PALM_INPUT {
        frame.rgb.clone()
    } else {
        let resized_w = ((width as f64 * ratio) as usize).clamp(1, PALM_INPUT);
        let resized_h = ((height as f64 * ratio) as usize).clamp(1, PALM_INPUT);
        let resized = resize_bilinear(&frame.rgb, width, height, resized_w, resized_h);
        let pad_w = PALM_INPUT - resized_w;
        let pad_h = PALM_INPUT - resized_h;
        let left = pad_w / 2;
        let top = pad_h / 2;
        let mut canvas = vec![0_u8; PALM_INPUT * PALM_INPUT * 3];
        for row in 0..resized_h {
            let src_start = row * resized_w * 3;
            let dst_start = ((top + row) * PALM_INPUT + left) * 3;
            canvas[dst_start..dst_start + resized_w * 3]
                .copy_from_slice(&resized[src_start..src_start + resized_w * 3]);
        }
        // OpenCV casts the scaled padding offset to int32 before decode.
        pad_bias = [
            i32::try_from((left as f64 / ratio) as i64).unwrap_or(0) as f64,
            i32::try_from((top as f64 / ratio) as i64).unwrap_or(0) as f64,
        ];
        canvas
    };
    PalmInput {
        data: rgb_to_f32(&padded),
        pad_bias,
        frame_width: frame.width,
        frame_height: frame.height,
    }
}

fn sigmoid(value: f64) -> f64 {
    if value >= 0.0 {
        1.0 / (1.0 + (-value).exp())
    } else {
        let exp = value.exp();
        exp / (1.0 + exp)
    }
}

fn box_iou(a: &[f32; 4], b: &[f32; 4]) -> f64 {
    let x1 = f64::from(a[0].max(b[0]));
    let y1 = f64::from(a[1].max(b[1]));
    let x2 = f64::from(a[2].min(b[2]));
    let y2 = f64::from(a[3].min(b[3]));
    let intersection = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let area_a =
        (f64::from(a[2]) - f64::from(a[0])).max(0.0) * (f64::from(a[3]) - f64::from(a[1])).max(0.0);
    let area_b =
        (f64::from(b[2]) - f64::from(b[0])).max(0.0) * (f64::from(b[3]) - f64::from(b[1])).max(0.0);
    let union = area_a + area_b - intersection;
    if union > 0.0 {
        intersection / union
    } else {
        0.0
    }
}

fn invalid(model: ModelId, output: &str, reason: String) -> HandError {
    HandError::InvalidOutput {
        model,
        output: output.to_string(),
        reason,
    }
}

/// Decodes model outputs into palm candidates using anchor deltas and NMS.
pub(crate) fn decode_outputs(
    outputs: &BTreeMap<String, ModelOutput>,
    input: &PalmInput,
) -> Result<Vec<PalmCandidate>, HandError> {
    let boxes = outputs.get("Identity").ok_or_else(|| {
        invalid(
            ModelId::PalmDetection,
            "Identity",
            "output is missing".into(),
        )
    })?;
    let scores = outputs.get("Identity_1").ok_or_else(|| {
        invalid(
            ModelId::PalmDetection,
            "Identity_1",
            "output is missing".into(),
        )
    })?;
    decode_palm(
        &boxes.data,
        &scores.data,
        input.frame_width,
        input.frame_height,
        input.pad_bias,
        PALM_SCORE_THRESHOLD,
        PALM_NMS_THRESHOLD,
    )
}

/// Decodes raw palm tensors into frame-space candidates and suppresses overlaps.
///
/// `raw_boxes` holds 2016 rows of 18 values and `raw_scores` holds 2016 logits.
/// Coordinates are returned in frame pixels after reversing letterbox padding.
pub fn decode_palm(
    raw_boxes: &[f32],
    raw_scores: &[f32],
    frame_width: u32,
    frame_height: u32,
    pad_bias: [f64; 2],
    score_threshold: f64,
    nms_threshold: f64,
) -> Result<Vec<PalmCandidate>, HandError> {
    if raw_boxes.len() != ANCHOR_COUNT * VALUES_PER_ANCHOR {
        return Err(invalid(
            ModelId::PalmDetection,
            "Identity",
            format!(
                "expected {} values, found {}",
                ANCHOR_COUNT * VALUES_PER_ANCHOR,
                raw_boxes.len()
            ),
        ));
    }
    if raw_scores.len() != ANCHOR_COUNT {
        return Err(invalid(
            ModelId::PalmDetection,
            "Identity_1",
            format!("expected {ANCHOR_COUNT} values, found {}", raw_scores.len()),
        ));
    }
    let scale = f64::from(frame_width.max(frame_height));
    let input_size = PALM_INPUT as f64;
    let mut candidates = Vec::new();
    for (index, anchor) in anchors().iter().enumerate() {
        let score = sigmoid(f64::from(raw_scores[index]));
        if score.is_nan() || score <= score_threshold {
            continue;
        }
        let offset = index * VALUES_PER_ANCHOR;
        let row = &raw_boxes[offset..offset + VALUES_PER_ANCHOR];
        let center_x = f64::from(row[0]) / input_size;
        let center_y = f64::from(row[1]) / input_size;
        let width = f64::from(row[2]) / input_size;
        let height = f64::from(row[3]) / input_size;
        let anchor_x = f64::from(anchor[0]);
        let anchor_y = f64::from(anchor[1]);
        let x1 = (center_x - width / 2.0 + anchor_x) * scale - pad_bias[0];
        let y1 = (center_y - height / 2.0 + anchor_y) * scale - pad_bias[1];
        let x2 = (center_x + width / 2.0 + anchor_x) * scale - pad_bias[0];
        let y2 = (center_y + height / 2.0 + anchor_y) * scale - pad_bias[1];
        let mut landmarks = [[0.0_f32; 2]; 7];
        for (point_index, point) in landmarks.iter_mut().enumerate() {
            let base = 4 + point_index * 2;
            point[0] =
                (((f64::from(row[base]) / input_size) + anchor_x) * scale - pad_bias[0]) as f32;
            point[1] =
                (((f64::from(row[base + 1]) / input_size) + anchor_y) * scale - pad_bias[1]) as f32;
        }
        candidates.push(PalmCandidate {
            bbox: [x1 as f32, y1 as f32, x2 as f32, y2 as f32],
            landmarks,
            score,
        });
    }
    Ok(non_max_suppression(candidates, nms_threshold))
}

fn non_max_suppression(mut candidates: Vec<PalmCandidate>, threshold: f64) -> Vec<PalmCandidate> {
    candidates.sort_by(|left, right| right.score.total_cmp(&left.score));
    let mut kept: Vec<PalmCandidate> = Vec::new();
    for candidate in candidates {
        if kept
            .iter()
            .all(|existing| box_iou(&existing.bbox, &candidate.bbox) <= threshold)
        {
            kept.push(candidate);
        }
    }
    kept
}
