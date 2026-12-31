//! Face blendshape scoring and top-expression selection.

use dixi_core::landmarks::Landmark;
use dixi_core::scene::FaceExpression;

use super::FaceError;
use super::landmark::FACE_LANDMARK_COUNT;
use crate::frame::Frame;
use crate::models::ModelId;
use crate::runtime::LoadedModel;

/// Number of blendshape categories emitted by the model.
pub const CATEGORY_COUNT: usize = 52;
/// Scores above this value enter the top-expression list.
pub const EXPRESSION_TOP_THRESHOLD: f64 = 0.5;
/// Blendshape model input tensor name.
pub const BLENDSHAPE_INPUT: &str = "serving_default_input_points:0";
/// Blendshape model output tensor name.
pub const BLENDSHAPE_OUTPUT: &str = "StatefulPartitionedCall:0";
/// Model category names in output order.
pub const EXPRESSION_CATEGORIES: [&str; CATEGORY_COUNT] = [
    "_neutral",
    "browDownLeft",
    "browDownRight",
    "browInnerUp",
    "browOuterUpLeft",
    "browOuterUpRight",
    "cheekPuff",
    "cheekSquintLeft",
    "cheekSquintRight",
    "eyeBlinkLeft",
    "eyeBlinkRight",
    "eyeLookDownLeft",
    "eyeLookDownRight",
    "eyeLookInLeft",
    "eyeLookInRight",
    "eyeLookOutLeft",
    "eyeLookOutRight",
    "eyeLookUpLeft",
    "eyeLookUpRight",
    "eyeSquintLeft",
    "eyeSquintRight",
    "eyeWideLeft",
    "eyeWideRight",
    "jawForward",
    "jawLeft",
    "jawOpen",
    "jawRight",
    "mouthClose",
    "mouthDimpleLeft",
    "mouthDimpleRight",
    "mouthFrownLeft",
    "mouthFrownRight",
    "mouthFunnel",
    "mouthLeft",
    "mouthLowerDownLeft",
    "mouthLowerDownRight",
    "mouthPressLeft",
    "mouthPressRight",
    "mouthPucker",
    "mouthRight",
    "mouthRollLower",
    "mouthRollUpper",
    "mouthShrugLower",
    "mouthShrugUpper",
    "mouthSmileLeft",
    "mouthSmileRight",
    "mouthStretchLeft",
    "mouthStretchRight",
    "mouthUpperUpLeft",
    "mouthUpperUpRight",
    "noseSneerLeft",
    "noseSneerRight",
];

/// Landmark indices consumed by the blendshape model, in model order.
const BLENDSHAPE_SUBSET: [usize; 146] = [
    0, 1, 4, 5, 6, 7, 8, 10, 13, 14, 17, 21, 33, 37, 39, 40, 46, 52, 53, 54, 55, 58, 61, 63, 65,
    66, 67, 70, 78, 80, 81, 82, 84, 87, 88, 91, 93, 95, 103, 105, 107, 109, 127, 132, 133, 136,
    144, 145, 146, 148, 149, 150, 152, 153, 154, 155, 157, 158, 159, 160, 161, 162, 163, 168, 172,
    173, 176, 178, 181, 185, 191, 195, 197, 234, 246, 249, 251, 263, 267, 269, 270, 276, 282, 283,
    284, 285, 288, 291, 293, 295, 296, 297, 300, 308, 310, 311, 312, 314, 317, 318, 321, 323, 324,
    332, 334, 336, 338, 356, 361, 362, 365, 373, 374, 375, 377, 378, 379, 380, 381, 382, 384, 385,
    386, 387, 388, 389, 390, 397, 398, 400, 402, 405, 409, 415, 454, 466, 468, 469, 470, 471, 472,
    473, 474, 475, 476, 477,
];

/// Scores all 52 blendshape categories using full-image landmark pixels.
pub(crate) fn score(
    model: &LoadedModel,
    landmarks: &[Landmark],
    frame: &Frame,
) -> Result<Vec<FaceExpression>, FaceError> {
    if landmarks.len() != FACE_LANDMARK_COUNT {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceBlendshapes,
            output: BLENDSHAPE_INPUT.to_string(),
            reason: format!(
                "expected {FACE_LANDMARK_COUNT} landmarks, found {}",
                landmarks.len()
            ),
        });
    }
    let width = f64::from(frame.width);
    let height = f64::from(frame.height);
    let mut data = Vec::with_capacity(BLENDSHAPE_SUBSET.len() * 2);
    for &index in &BLENDSHAPE_SUBSET {
        let landmark = &landmarks[index];
        data.push((landmark.x * width) as f32);
        data.push((landmark.y * height) as f32);
    }
    let outputs = model.run(&data)?;
    let output = outputs
        .get(BLENDSHAPE_OUTPUT)
        .ok_or_else(|| FaceError::InvalidOutput {
            model: ModelId::FaceBlendshapes,
            output: BLENDSHAPE_OUTPUT.to_string(),
            reason: "missing output tensor".to_string(),
        })?;
    if output.data.len() != CATEGORY_COUNT {
        return Err(FaceError::InvalidOutput {
            model: ModelId::FaceBlendshapes,
            output: BLENDSHAPE_OUTPUT.to_string(),
            reason: format!(
                "expected {CATEGORY_COUNT} values, found {}",
                output.data.len()
            ),
        });
    }
    let mut scores = Vec::with_capacity(CATEGORY_COUNT);
    for (index, &value) in output.data.iter().enumerate() {
        let score = f64::from(value);
        if !score.is_finite() {
            return Err(FaceError::InvalidOutput {
                model: ModelId::FaceBlendshapes,
                output: BLENDSHAPE_OUTPUT.to_string(),
                reason: format!("non-finite score at index {index}"),
            });
        }
        scores.push(FaceExpression {
            name: EXPRESSION_CATEGORIES[index].to_string(),
            score,
        });
    }
    Ok(scores)
}

/// Returns scores above 0.5 in descending order, excluding `_neutral`.
pub(crate) fn top_expressions(scores: &[FaceExpression]) -> Vec<FaceExpression> {
    let mut top: Vec<FaceExpression> = scores
        .iter()
        .enumerate()
        .filter(|(index, expression)| *index != 0 && expression.score > EXPRESSION_TOP_THRESHOLD)
        .map(|(_, expression)| expression.clone())
        .collect();
    top.sort_by(|left, right| right.score.total_cmp(&left.score));
    top
}
