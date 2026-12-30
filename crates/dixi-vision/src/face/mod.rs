//! Face tracking: one face, 478 landmarks, pose, and blendshape expressions.
//!
//! The pipeline runs the embedded MediaPipe face detector on a 128 px
//! letterboxed frame, selects the largest face, crops and rotates it for the
//! 256 px landmark model, and scores 52 blendshape categories using the 146
//! landmarks expected by the blendshape model. A missing face is a normal
//! state and returns `None`.

mod blendshape;
mod detect;
mod landmark;
mod pose;

pub use blendshape::{
    BLENDSHAPE_INPUT, BLENDSHAPE_OUTPUT, CATEGORY_COUNT, EXPRESSION_CATEGORIES,
    EXPRESSION_TOP_THRESHOLD,
};
pub use detect::{
    DETECTION_NMS_THRESHOLD, DETECTION_SCORE_THRESHOLD, DETECTOR_ANCHOR_COUNT, FACE_DETECTOR_INPUT,
};
pub use landmark::{
    FACE_LANDMARK_COUNT, LEFT_EYE_LANDMARK, MOUTH_CENTER_LANDMARK, NOSE_TIP_LANDMARK,
    PRESENCE_OUTPUT, RIGHT_EYE_LANDMARK,
};

use std::sync::Arc;

use dixi_core::scene::FaceState;

use crate::frame::Frame;
use crate::models::ModelId;
use crate::runtime::{LoadedModel, Runtime, RuntimeError};

/// Failures raised while decoding face observations.
#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    /// ONNX Runtime session or inference failure.
    #[error(transparent)]
    Runtime(#[from] RuntimeError),
    /// Model output was missing, had the wrong length, or could not be decoded.
    #[error("invalid {model} output {output}: {reason}")]
    InvalidOutput {
        /// Model that produced the output.
        model: ModelId,
        /// Output tensor name.
        output: String,
        /// What was wrong with the tensor.
        reason: String,
    },
    /// A face crop produced an empty or non-finite region.
    #[error("invalid face crop geometry: {reason}")]
    Geometry {
        /// Why the crop could not be formed.
        reason: String,
    },
    /// The frame dimensions or RGB buffer are invalid.
    #[error("invalid frame: {reason}")]
    InvalidFrame {
        /// Why the frame could not be processed.
        reason: String,
    },
}

/// Detects one face and emits its landmarks, pose, and blendshape scores.
pub struct FaceTracker {
    detector: Arc<LoadedModel>,
    landmarker: Arc<LoadedModel>,
    blendshapes: Arc<LoadedModel>,
}

impl FaceTracker {
    /// Loads the detector, landmark, and blendshape sessions from a runtime.
    pub fn new(runtime: &Runtime) -> Result<Self, FaceError> {
        Ok(Self {
            detector: runtime.load(ModelId::FaceDetection)?,
            landmarker: runtime.load(ModelId::FaceLandmarks)?,
            blendshapes: runtime.load(ModelId::FaceBlendshapes)?,
        })
    }

    /// Runs face detection, landmarks, pose, and blendshapes on one frame.
    ///
    /// Returns `Ok(None)` when no face is detected. Frame and model failures
    /// surface as errors so the caller can count and recover them.
    pub fn detect(&self, frame: &Frame) -> Result<Option<FaceState>, FaceError> {
        validate_frame(frame)?;
        let detector_input = detect::preprocess(frame);
        let detector_outputs = self.detector.run(&detector_input.data)?;
        let faces = detect::decode(&detector_outputs, &detector_input)?;
        let Some(face) = detect::select_largest(&faces) else {
            return Ok(None);
        };
        let landmark_input = landmark::preprocess(frame, face)?;
        let landmark_outputs = self.landmarker.run(&landmark_input.data)?;
        let decoded = landmark::decode(&landmark_outputs, &landmark_input, frame)?;
        let expression_scores = blendshape::score(&self.blendshapes, &decoded.landmarks, frame)?;
        let expressions = blendshape::top_expressions(&expression_scores);
        let state = FaceState {
            bounding_box: pose::bounding_box(&decoded.landmarks),
            key_points: pose::key_points(&decoded.landmarks),
            head_pose: pose::head_pose(&decoded.landmarks),
            landmarks: decoded.landmarks,
            presence_score: decoded.presence_score,
            expressions,
            expression_scores,
        };
        Ok(Some(state))
    }
}

fn validate_frame(frame: &Frame) -> Result<(), FaceError> {
    if frame.width == 0 || frame.height == 0 {
        return Err(FaceError::InvalidFrame {
            reason: format!(
                "frame dimensions {}x{} must be non-zero",
                frame.width, frame.height
            ),
        });
    }
    let expected = usize::try_from(frame.width)
        .ok()
        .and_then(|width| {
            usize::try_from(frame.height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .and_then(|pixels| pixels.checked_mul(3));
    match expected {
        Some(expected) if expected == frame.rgb.len() => Ok(()),
        Some(expected) => Err(FaceError::InvalidFrame {
            reason: format!(
                "expected {expected} RGB bytes for {}x{}, found {}",
                frame.width,
                frame.height,
                frame.rgb.len()
            ),
        }),
        None => Err(FaceError::InvalidFrame {
            reason: format!("frame dimensions {}x{} overflow", frame.width, frame.height),
        }),
    }
}
