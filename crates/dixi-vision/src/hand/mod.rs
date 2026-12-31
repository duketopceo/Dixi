//! Hand tracking: palm detection, 21-point landmarks, handedness, and tracking.
//!
//! The pipeline runs the embedded MediaPipe palm detector on a 192 px
//! letterboxed frame, crops and rotates each palm for the 224 px landmark
//! model, and maps landmarks back into normalized image space. Tracking keeps
//! stable identities by nearest wrist association and leaves gesture
//! classification and smoothing state to `dixi-core`.

mod decode;
mod landmark;
pub mod palm;
pub mod tracker;

pub use palm::PalmCandidate;
pub use tracker::{
    ASSOCIATION_THRESHOLD, HAND_CONFIDENCE_THRESHOLD, HandDetection, HandTracker, MAX_HANDS,
    PALM_NMS_THRESHOLD, PALM_SCORE_THRESHOLD, TrackedHand, TrackerConfig, geometric_handedness,
};

use crate::models::ModelId;
use crate::runtime::RuntimeError;

/// Failures raised while decoding hand observations.
#[derive(Debug, thiserror::Error)]
pub enum HandError {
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
    /// A palm crop produced an empty region and cannot be processed.
    #[error("invalid hand crop geometry: {reason}")]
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
