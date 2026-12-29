//! Scene contract: a pure reducer from tracking input to a render model.

use serde::{Deserialize, Serialize};

use crate::gesture::Gesture;
use crate::homography::Point2;
use crate::landmarks::Landmark;

/// Which physical hand produced a cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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

/// Latest face state. The mesh is normalized image space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct FaceState {
    /// Whether a face is present in this frame.
    pub present: bool,
    /// 478 face landmarks, or empty when no face is present.
    pub landmarks: Vec<Landmark>,
    /// Blendshape scores, highest confidence first when sorted by the producer.
    pub expressions: Vec<FaceExpression>,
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
