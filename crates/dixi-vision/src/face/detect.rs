//! MediaPipe face detector preprocessing, anchor decoding, and weighted NMS.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use super::FaceError;
use crate::frame::Frame;
use crate::imageops::{RotationMatrix, warp_affine_to};
use crate::models::ModelId;
use crate::runtime::ModelOutput;

/// Side length of the face detector input tensor.
pub const FACE_DETECTOR_INPUT: usize = 128;
/// Number of anchor boxes emitted by the face detector.
pub const DETECTOR_ANCHOR_COUNT: usize = 896;
/// Minimum sigmoid score kept before non-max suppression.
pub const DETECTION_SCORE_THRESHOLD: f64 = 0.5;
/// IoU above which overlapping detections merge and suppress lower scores.
pub const DETECTION_NMS_THRESHOLD: f64 = 0.3;

/// Values per detector anchor: score, center, size, and six key points.
const VALUES_PER_ANCHOR: usize = 17;
/// Regressors per detector anchor in the model output.
const REGRESSOR_VALUES: usize = 16;
/// Key points emitted per detector anchor.
const KEY_POINT_COUNT: usize = 6;

static ANCHORS: LazyLock<Vec<[f64; 2]>> = LazyLock::new(|| {
    let mut anchors = Vec::with_capacity(DETECTOR_ANCHOR_COUNT);
    let strides = [8_usize, 16, 16, 16];
    let mut index = 0;
    while index < strides.len() {
        let stride = strides[index];
        let mut end = index;
        while end < strides.len() && strides[end] == stride {
            end += 1;
        }
        let repeats = 2 * (end - index);
        let cells = FACE_DETECTOR_INPUT / stride;
        for y in 0..cells {
            for x in 0..cells {
                let anchor = [
                    (x as f64 + 0.5) / cells as f64,
                    (y as f64 + 0.5) / cells as f64,
                ];
                for _ in 0..repeats {
                    anchors.push(anchor);
                }
            }
        }
        index = end;
    }
    anchors
});

/// Letterboxed detector input and its inverse mapping parameters.
pub(crate) struct DetectorInput {
    pub data: Vec<f32>,
    pub scale: f64,
    pub pad_x: f64,
    pub pad_y: f64,
}

/// One decoded face detection in original frame pixels.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DetectedFace {
    /// Axis-aligned box `[x1, y1, x2, y2]` in frame pixels.
    pub bbox: [f64; 4],
    /// Two eye points, nose tip, mouth center, and two ear tragions.
    pub key_points: [[f64; 2]; KEY_POINT_COUNT],
    /// Sigmoid detection score.
    pub score: f64,
}

/// Letterboxes the frame into a 128 px RGB tensor in `[-1, 1]`.
pub(crate) fn preprocess(frame: &Frame) -> DetectorInput {
    let width = frame.width as usize;
    let height = frame.height as usize;
    let longest = width.max(height) as f64;
    let scale = FACE_DETECTOR_INPUT as f64 / longest;
    let pad_x = (FACE_DETECTOR_INPUT as f64 - width as f64 * scale) / 2.0;
    let pad_y = (FACE_DETECTOR_INPUT as f64 - height as f64 * scale) / 2.0;
    let forward = RotationMatrix {
        a: scale,
        b: 0.0,
        tx: pad_x,
        ty: pad_y,
    };
    let rgb = warp_affine_to(
        &frame.rgb,
        width,
        height,
        &forward,
        FACE_DETECTOR_INPUT,
        FACE_DETECTOR_INPUT,
    );
    let data = rgb
        .iter()
        .map(|&value| (f32::from(value) - 127.5) / 127.5)
        .collect();
    DetectorInput {
        data,
        scale,
        pad_x,
        pad_y,
    }
}

/// Decodes detector outputs, applies weighted NMS, and maps boxes back.
pub(crate) fn decode(
    outputs: &BTreeMap<String, ModelOutput>,
    input: &DetectorInput,
) -> Result<Vec<DetectedFace>, FaceError> {
    let regressors = outputs
        .get("regressors")
        .ok_or_else(|| FaceError::InvalidOutput {
            model: ModelId::FaceDetection,
            output: "regressors".to_string(),
            reason: "missing output tensor".to_string(),
        })?;
    let classificators = outputs
        .get("classificators")
        .ok_or_else(|| FaceError::InvalidOutput {
            model: ModelId::FaceDetection,
            output: "classificators".to_string(),
            reason: "missing output tensor".to_string(),
        })?;
    let expected_regressors = DETECTOR_ANCHOR_COUNT * REGRESSOR_VALUES;
    if regressors.data.len() != expected_regressors {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceDetection,
            output: "regressors".to_string(),
            reason: format!(
                "expected {expected_regressors} values, found {}",
                regressors.data.len()
            ),
        });
    }
    if classificators.data.len() != DETECTOR_ANCHOR_COUNT {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceDetection,
            output: "classificators".to_string(),
            reason: format!(
                "expected {DETECTOR_ANCHOR_COUNT} values, found {}",
                classificators.data.len()
            ),
        });
    }
    let anchors = &ANCHORS;
    let mut rows = Vec::new();
    for index in 0..DETECTOR_ANCHOR_COUNT {
        let score = sigmoid(f64::from(classificators.data[index]));
        if !score.is_finite() {
            return Err(FaceError::InvalidOutput {
                model: ModelId::FaceDetection,
                output: "classificators".to_string(),
                reason: format!("non-finite score at anchor {index}"),
            });
        }
        if score < DETECTION_SCORE_THRESHOLD {
            continue;
        }
        let raw = &regressors.data[index * REGRESSOR_VALUES..(index + 1) * REGRESSOR_VALUES];
        let anchor = anchors[index];
        let mut row = [0.0_f64; VALUES_PER_ANCHOR];
        row[0] = score;
        row[1] = f64::from(raw[0]) / 128.0 + anchor[0];
        row[2] = f64::from(raw[1]) / 128.0 + anchor[1];
        row[3] = f64::from(raw[2]) / 128.0;
        row[4] = f64::from(raw[3]) / 128.0;
        for key_point in 0..KEY_POINT_COUNT {
            let offset = 4 + 2 * key_point;
            row[5 + 2 * key_point] = f64::from(raw[offset]) / 128.0 + anchor[0];
            row[6 + 2 * key_point] = f64::from(raw[offset + 1]) / 128.0 + anchor[1];
        }
        if !row.iter().all(|value| value.is_finite()) {
            return Err(FaceError::InvalidOutput {
                model: ModelId::FaceDetection,
                output: "regressors".to_string(),
                reason: format!("non-finite regression at anchor {index}"),
            });
        }
        rows.push(row);
    }
    let blended = weighted_nms(rows);
    let mut faces = Vec::with_capacity(blended.len());
    for row in blended {
        let center_x = (row[1] * 128.0 - input.pad_x) / input.scale;
        let center_y = (row[2] * 128.0 - input.pad_y) / input.scale;
        let half_width = row[3] * 128.0 / input.scale / 2.0;
        let half_height = row[4] * 128.0 / input.scale / 2.0;
        let mut key_points = [[0.0_f64; 2]; KEY_POINT_COUNT];
        for (key_point, point) in key_points.iter_mut().enumerate() {
            point[0] = (row[5 + 2 * key_point] * 128.0 - input.pad_x) / input.scale;
            point[1] = (row[6 + 2 * key_point] * 128.0 - input.pad_y) / input.scale;
        }
        faces.push(DetectedFace {
            bbox: [
                center_x - half_width,
                center_y - half_height,
                center_x + half_width,
                center_y + half_height,
            ],
            key_points,
            score: row[0],
        });
    }
    Ok(faces)
}

/// Selects the largest face by box area, keeping the first on a tie.
pub(crate) fn select_largest(faces: &[DetectedFace]) -> Option<&DetectedFace> {
    let mut best: Option<&DetectedFace> = None;
    let mut best_area = f64::NEG_INFINITY;
    for face in faces {
        let area = (face.bbox[2] - face.bbox[0]) * (face.bbox[3] - face.bbox[1]);
        if area > best_area {
            best = Some(face);
            best_area = area;
        }
    }
    best
}

/// Stable weighted non-max suppression matching the MediaPipe pipeline.
pub(crate) fn weighted_nms(
    mut rows: Vec<[f64; VALUES_PER_ANCHOR]>,
) -> Vec<[f64; VALUES_PER_ANCHOR]> {
    rows.sort_by(|left, right| right[0].total_cmp(&left[0]));
    let mut out = Vec::new();
    while !rows.is_empty() {
        let top = rows[0];
        let mut overlap = Vec::new();
        let mut remaining = Vec::new();
        for row in &rows {
            if iou(&top, row) > DETECTION_NMS_THRESHOLD {
                overlap.push(*row);
            } else {
                remaining.push(*row);
            }
        }
        let weight_sum: f64 = overlap.iter().map(|row| row[0]).sum();
        let mut blended = top;
        for column in 1..VALUES_PER_ANCHOR {
            let weighted: f64 = overlap.iter().map(|row| row[column] * row[0]).sum();
            blended[column] = weighted / weight_sum;
        }
        out.push(blended);
        rows = remaining;
    }
    out
}

fn iou(left: &[f64; VALUES_PER_ANCHOR], right: &[f64; VALUES_PER_ANCHOR]) -> f64 {
    let left_x1 = left[1] - left[3] / 2.0;
    let left_y1 = left[2] - left[4] / 2.0;
    let left_x2 = left[1] + left[3] / 2.0;
    let left_y2 = left[2] + left[4] / 2.0;
    let right_x1 = right[1] - right[3] / 2.0;
    let right_y1 = right[2] - right[4] / 2.0;
    let right_x2 = right[1] + right[3] / 2.0;
    let right_y2 = right[2] + right[4] / 2.0;
    let intersection_x = (left_x2.min(right_x2) - left_x1.max(right_x1)).max(0.0);
    let intersection_y = (left_y2.min(right_y2) - left_y1.max(right_y1)).max(0.0);
    let intersection = intersection_x * intersection_y;
    let left_area = (left_x2 - left_x1) * (left_y2 - left_y1);
    let right_area = (right_x2 - right_x1) * (right_y2 - right_y1);
    let union = left_area + right_area - intersection;
    intersection / union.max(1e-9)
}

/// Numerically stable logistic sigmoid.
pub(crate) fn sigmoid(value: f64) -> f64 {
    if value >= 0.0 {
        1.0 / (1.0 + (-value).exp())
    } else {
        let exponential = value.exp();
        exponential / (1.0 + exponential)
    }
}
