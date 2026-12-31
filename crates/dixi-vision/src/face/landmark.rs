//! Face landmark crop, inference, and mapping back to normalized image space.

use std::collections::BTreeMap;

use dixi_core::landmarks::Landmark;

use super::FaceError;
use super::detect::DetectedFace;
use crate::frame::Frame;
use crate::imageops::{RotationMatrix, rgb_to_f32, warp_affine_to};
use crate::models::ModelId;
use crate::runtime::ModelOutput;

/// Number of landmarks emitted by the face landmark model.
pub const FACE_LANDMARK_COUNT: usize = 478;
/// Viewer-left eye corner landmark used by the legacy pose contract.
pub const LEFT_EYE_LANDMARK: usize = 33;
/// Viewer-right eye corner landmark used by the legacy pose contract.
pub const RIGHT_EYE_LANDMARK: usize = 263;
/// Nose tip landmark used by the legacy turn contract.
pub const NOSE_TIP_LANDMARK: usize = 4;
/// Inner mouth center landmark.
pub const MOUTH_CENTER_LANDMARK: usize = 13;
/// Face presence confidence output tensor name.
pub const PRESENCE_OUTPUT: &str = "Identity_1";

/// Side length of the face landmark input tensor.
const FACE_LANDMARK_INPUT: usize = 256;
/// Margin around the detected face box, as a fraction of the box side.
const ROI_MARGIN: f64 = 0.25;

/// Warped landmark input and the transform needed to map outputs back.
pub(crate) struct LandmarkInput {
    pub data: Vec<f32>,
    pub inverse: RotationMatrix,
    pub side: f64,
}

/// Normalized face landmarks and presence confidence.
pub(crate) struct DecodedLandmarks {
    pub landmarks: Vec<Landmark>,
    pub presence_score: f64,
}

/// Crops, rotates, resizes, and normalizes the detected face for inference.
pub(crate) fn preprocess(frame: &Frame, face: &DetectedFace) -> Result<LandmarkInput, FaceError> {
    let [x1, y1, x2, y2] = face.bbox;
    let side = (1.0 + 2.0 * ROI_MARGIN) * (x2 - x1).max(y2 - y1);
    let center = [(x1 + x2) / 2.0, (y1 + y2) / 2.0];
    let eye_left = face.key_points[0];
    let eye_right = face.key_points[1];
    let angle = (eye_right[1] - eye_left[1]).atan2(eye_right[0] - eye_left[0]);
    if !side.is_finite() || side <= 0.0 || !center.iter().all(|value| value.is_finite()) {
        return Err(FaceError::Geometry {
            reason: format!("invalid face ROI side {side} at center {center:?}"),
        });
    }
    let scale = FACE_LANDMARK_INPUT as f64 / side;
    let mut forward = RotationMatrix::scaled(center, angle.to_degrees(), scale);
    forward.tx += FACE_LANDMARK_INPUT as f64 / 2.0 - center[0];
    forward.ty += FACE_LANDMARK_INPUT as f64 / 2.0 - center[1];
    let rgb = warp_affine_to(
        &frame.rgb,
        frame.width as usize,
        frame.height as usize,
        &forward,
        FACE_LANDMARK_INPUT,
        FACE_LANDMARK_INPUT,
    );
    Ok(LandmarkInput {
        data: rgb_to_f32(&rgb),
        inverse: forward.inverse(),
        side,
    })
}

/// Decodes 478 landmarks, scales depth, normalizes coordinates, and scores presence.
pub(crate) fn decode(
    outputs: &BTreeMap<String, ModelOutput>,
    input: &LandmarkInput,
    frame: &Frame,
) -> Result<DecodedLandmarks, FaceError> {
    let points = outputs
        .get("Identity")
        .ok_or_else(|| FaceError::InvalidOutput {
            model: ModelId::FaceLandmarks,
            output: "Identity".to_string(),
            reason: "missing output tensor".to_string(),
        })?;
    let presence = outputs
        .get(PRESENCE_OUTPUT)
        .ok_or_else(|| FaceError::InvalidOutput {
            model: ModelId::FaceLandmarks,
            output: PRESENCE_OUTPUT.to_string(),
            reason: "missing output tensor".to_string(),
        })?;
    let expected = FACE_LANDMARK_COUNT * 3;
    if points.data.len() != expected {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceLandmarks,
            output: "Identity".to_string(),
            reason: format!("expected {expected} values, found {}", points.data.len()),
        });
    }
    if presence.data.is_empty() {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceLandmarks,
            output: PRESENCE_OUTPUT.to_string(),
            reason: "empty presence output".to_string(),
        });
    }
    let width = frame.width as f64;
    let height = frame.height as f64;
    let mut landmarks = Vec::with_capacity(FACE_LANDMARK_COUNT);
    for (index, chunk) in points.data.as_chunks::<3>().0.iter().enumerate() {
        let raw = [
            f64::from(chunk[0]),
            f64::from(chunk[1]),
            f64::from(chunk[2]),
        ];
        if !raw.iter().all(|value| value.is_finite()) {
            return Err(FaceError::InvalidOutput {
                model: ModelId::FaceLandmarks,
                output: "Identity".to_string(),
                reason: format!("non-finite landmark at index {index}"),
            });
        }
        let mapped = input.inverse.apply([raw[0], raw[1]]);
        let depth = raw[2] * input.side / FACE_LANDMARK_INPUT as f64;
        let landmark = Landmark::new(mapped[0] / width, mapped[1] / height, depth / width);
        if !landmark.x.is_finite() || !landmark.y.is_finite() || !landmark.z.is_finite() {
            return Err(FaceError::InvalidOutput {
                model: ModelId::FaceLandmarks,
                output: "Identity".to_string(),
                reason: format!("non-finite mapped landmark at index {index}"),
            });
        }
        landmarks.push(landmark);
    }
    let presence_score = super::detect::sigmoid(f64::from(presence.data[0]));
    if !presence_score.is_finite() {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceLandmarks,
            output: PRESENCE_OUTPUT.to_string(),
            reason: "non-finite presence score".to_string(),
        });
    }
    Ok(DecodedLandmarks {
        landmarks,
        presence_score,
    })
}
