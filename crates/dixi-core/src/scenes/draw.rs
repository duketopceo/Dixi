//! Draw scene: pinch draws, open hand lifts, fist clears.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::scene::{CursorState, Hand, Scene, SceneFrame};

/// Stroke width in projection pixels at a 1080p reference canvas.
pub const STROKE_WIDTH: f64 = 6.0;
/// Minimum normalized movement between sampled points.
pub const JITTER_CUTOFF: f64 = 0.002;
/// Right-hand stroke color from the legacy canvas.
pub const HAND_COLOR_RIGHT: Rgb8 = Rgb8::new(0x00, 0xF5, 0xFF);
/// Left-hand stroke color from the legacy canvas.
pub const HAND_COLOR_LEFT: Rgb8 = Rgb8::new(0xFF, 0x00, 0x6E);

/// Serialize-friendly RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// One normalized stroke point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokePoint {
    pub x: f64,
    pub y: f64,
}

/// One stroke, with at least one point. A single point renders as a dot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    pub hand: Hand,
    pub color: Rgb8,
    pub width: f64,
    pub points: Vec<StrokePoint>,
}

/// Cursor copied into the render model for the view layer.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneCursor {
    pub hand: Hand,
    pub position: [f64; 2],
    pub pinching: bool,
}

/// Render model for the Draw scene.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DrawModel {
    pub strokes: Vec<Stroke>,
    pub cursors: Vec<SceneCursor>,
}

/// Draw reducer. Stroke state persists for the session until reset.
#[derive(Debug, Clone, Default)]
pub struct DrawScene {
    strokes: Vec<Stroke>,
    active: HashMap<Hand, usize>,
}

impl DrawScene {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn cursor_for(cursors: &[CursorState], hand: Hand) -> Option<&CursorState> {
        cursors.iter().find(|cursor| cursor.hand == hand)
    }

    fn apply(&mut self, cursor: &CursorState) {
        use crate::gesture::Gesture;

        match cursor.gesture {
            Gesture::ClosedFist => {
                self.strokes.clear();
                self.active.clear();
            }
            Gesture::Pinch => {
                let point = StrokePoint {
                    x: cursor.position[0],
                    y: cursor.position[1],
                };
                if let Some(&index) = self.active.get(&cursor.hand) {
                    if let Some(stroke) = self.strokes.get_mut(index) {
                        let last = stroke.points.last().copied().unwrap_or(point);
                        let moved = (point.x - last.x).hypot(point.y - last.y);
                        if moved > JITTER_CUTOFF {
                            stroke.points.push(point);
                        }
                    }
                } else {
                    let color = match cursor.hand {
                        Hand::Left => HAND_COLOR_LEFT,
                        Hand::Right => HAND_COLOR_RIGHT,
                    };
                    let index = self.strokes.len();
                    self.strokes.push(Stroke {
                        hand: cursor.hand,
                        color,
                        width: STROKE_WIDTH,
                        points: vec![point],
                    });
                    self.active.insert(cursor.hand, index);
                }
            }
            _ => {
                self.active.remove(&cursor.hand);
            }
        }
    }
}

impl Scene for DrawScene {
    type Model = DrawModel;

    fn reduce(&mut self, frame: &SceneFrame<'_>) -> Self::Model {
        for hand in [Hand::Left, Hand::Right] {
            match Self::cursor_for(frame.cursors, hand) {
                Some(cursor) => self.apply(cursor),
                None => {
                    self.active.remove(&hand);
                }
            }
        }
        let cursors = frame
            .cursors
            .iter()
            .map(|cursor| SceneCursor {
                hand: cursor.hand,
                position: cursor.position,
                pinching: cursor.pinching,
            })
            .collect();
        DrawModel {
            strokes: self.strokes.clone(),
            cursors,
        }
    }

    fn reset(&mut self) {
        self.strokes.clear();
        self.active.clear();
    }
}
