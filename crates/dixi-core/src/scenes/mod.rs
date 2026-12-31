//! Session scenes: pure reducers from tracking cursors to render models.

pub mod draw;
pub mod shapes;

pub use draw::{
    DrawModel, DrawScene, HAND_COLOR_LEFT, HAND_COLOR_RIGHT, Rgb8, Stroke, StrokePoint,
};
pub use shapes::{
    GRAB_THRESHOLD, PULSE_DECAY_PER_SECOND, SCALE_MAX, SCALE_MIN, SHAPE_RADIUS, ShapeKind,
    ShapeModel, ShapesModel, ShapesScene,
};
