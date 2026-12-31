//! Scene contract: a pure reducer from tracking input to a render model.

use serde::{Deserialize, Serialize};

use crate::gesture::Gesture;
use crate::homography::Point2;
use crate::landmarks::Landmark;

/// Which physical hand produced a cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    Left,
    Right,
}

/// One hand cursor in projector space, ready for a scene.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorState {
    pub hand: Hand,
    pub position: Point2,
    pub pinching: bool,
    pub gesture: Gesture,
}

/// One face blendshape score.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceExpression {
    pub name: String,
    pub score: f64,
}

/// Axis-aligned face bounding box in normalized image space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FaceBoundingBox {
    /// Left edge in normalized image coordinates.
    pub x_min: f64,
    /// Top edge in normalized image coordinates.
    pub y_min: f64,
    /// Box width in normalized image coordinates.
    pub width: f64,
    /// Box height in normalized image coordinates.
    pub height: f64,
}

/// Named facial key points in normalized image space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FaceKeyPoints {
    /// Landmark 33, the viewer-left eye corner used by the legacy contract.
    pub left_eye: Point2,
    /// Landmark 263, the viewer-right eye corner used by the legacy contract.
    pub right_eye: Point2,
    /// Landmark 4, the nose tip.
    pub nose_tip: Point2,
    /// Landmark 13, the inner mouth center.
    pub mouth_center: Point2,
}

/// Head tilt and turn in degrees.
///
/// Positive tilt slopes down toward image right. Positive turn places the
/// nose tip to the right of the eye-line midpoint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HeadPose {
    /// Eye-line roll in degrees.
    pub tilt_degrees: f64,
    /// Nose offset from the eye midpoint in degrees.
    pub turn_degrees: f64,
}

/// Latest face state. The mesh is normalized image space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FaceState {
    /// 478 face landmarks.
    pub landmarks: Vec<Landmark>,
    /// Bounding box over all landmarks.
    pub bounding_box: FaceBoundingBox,
    /// Eyes, nose tip, and mouth center.
    pub key_points: FaceKeyPoints,
    /// Head tilt and turn.
    pub head_pose: HeadPose,
    /// Face presence confidence from the landmark model.
    pub presence_score: f64,
    /// Top expressions above 0.5, highest score first. `_neutral` is excluded.
    pub expressions: Vec<FaceExpression>,
    /// All 52 blendshape scores in model category order, including `_neutral`.
    pub expression_scores: Vec<FaceExpression>,
}

/// Tracking input for one scene step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneFrame<'a> {
    pub cursors: &'a [CursorState],
    pub face: Option<&'a FaceState>,
    /// Seconds since the previous frame.
    pub dt_secs: f64,
}

/// A scene is a pure reducer plus a view.
///
/// `reduce` receives tracking input and returns the render model for the view.
/// Implementations keep their own drawing state and touch no vision or math code.
pub trait Scene {
    /// Render model produced for the view layer.
    type Model;

    /// Advances the scene by one tracking frame and returns its render model.
    fn reduce(&mut self, frame: &SceneFrame<'_>) -> Self::Model;

    /// Clears all scene state.
    fn reset(&mut self);
}
