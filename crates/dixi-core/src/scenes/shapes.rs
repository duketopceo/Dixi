//! Shapes scene: pinch grabs, drag moves, second-hand pinch scales.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::scene::{CursorState, Hand, Scene, SceneFrame};

/// Shape radius as a fraction of the smaller canvas dimension.
pub const SHAPE_RADIUS: f64 = 0.07;
/// Grab threshold in normalized canvas space.
pub const GRAB_THRESHOLD: f64 = 0.1;
/// Smallest permitted scale factor.
pub const SCALE_MIN: f64 = 0.3;
/// Largest permitted scale factor.
pub const SCALE_MAX: f64 = 3.0;
/// Legacy pulse decay per 60 Hz frame.
pub const PULSE_DECAY_PER_FRAME: f64 = 0.04;
/// Pulse decay rate per second at 60 frames per second.
pub const PULSE_DECAY_PER_SECOND: f64 = PULSE_DECAY_PER_FRAME * 60.0;
const MIN_SCALE_BASE_DISTANCE: f64 = 0.01;

/// The three gesture shapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Circle,
    Square,
    Triangle,
}

/// Serialize-friendly RGB color.
use crate::scenes::draw::Rgb8;

/// One interactive shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeModel {
    pub id: String,
    pub kind: ShapeKind,
    pub position: [f64; 2],
    pub scale: f64,
    pub color: Rgb8,
    pub pulse: f64,
}

/// Cursor copied into the render model.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SceneCursor {
    pub hand: Hand,
    pub position: [f64; 2],
    pub pinching: bool,
}

/// Render model for the Shapes scene.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapesModel {
    pub shapes: Vec<ShapeModel>,
    pub grabbed: Vec<String>,
    pub cursors: Vec<SceneCursor>,
}

#[derive(Debug, Clone, PartialEq)]
struct ScaleStart {
    shape_id: String,
    hand_dist: f64,
    scale: f64,
}

fn initial_shapes() -> Vec<ShapeModel> {
    vec![
        ShapeModel {
            id: "a".into(),
            kind: ShapeKind::Circle,
            position: [0.3, 0.4],
            scale: 1.0,
            color: Rgb8::new(0x00, 0xF5, 0xFF),
            pulse: 0.0,
        },
        ShapeModel {
            id: "b".into(),
            kind: ShapeKind::Square,
            position: [0.5, 0.55],
            scale: 1.0,
            color: Rgb8::new(0xFF, 0x00, 0x6E),
            pulse: 0.0,
        },
        ShapeModel {
            id: "c".into(),
            kind: ShapeKind::Triangle,
            position: [0.7, 0.35],
            scale: 1.0,
            color: Rgb8::new(0x00, 0xFF, 0x87),
            pulse: 0.0,
        },
    ]
}

/// Shapes reducer. Interaction state persists for the session until reset.
#[derive(Debug, Clone)]
pub struct ShapesScene {
    shapes: Vec<ShapeModel>,
    /// Shape id to owning hand. At most one hand owns each shape.
    grabbed: BTreeMap<String, Hand>,
    scale_start: Option<ScaleStart>,
    last_pos: BTreeMap<Hand, [f64; 2]>,
}

impl Default for ShapesScene {
    fn default() -> Self {
        Self::new()
    }
}

impl ShapesScene {
    #[must_use]
    pub fn new() -> Self {
        Self {
            shapes: initial_shapes(),
            grabbed: BTreeMap::new(),
            scale_start: None,
            last_pos: BTreeMap::new(),
        }
    }

    fn cursor_for(cursors: &[CursorState], hand: Hand) -> Option<&CursorState> {
        cursors.iter().find(|cursor| cursor.hand == hand)
    }

    fn release_hand(&mut self, hand: Hand) {
        self.grabbed.retain(|_, owner| *owner != hand);
    }

    fn owner_of(&self, hand: Hand) -> Option<String> {
        self.grabbed
            .iter()
            .find(|(_, owner)| **owner == hand)
            .map(|(shape_id, _)| shape_id.clone())
    }

    fn nearest_free_shape(&self, position: [f64; 2]) -> Option<(String, f64)> {
        let mut best: Option<(&str, f64)> = None;
        let mut best_dist = GRAB_THRESHOLD;
        for shape in &self.shapes {
            if self.grabbed.contains_key(&shape.id) {
                continue;
            }
            let dist = (position[0] - shape.position[0]).hypot(position[1] - shape.position[1]);
            if dist < best_dist {
                best_dist = dist;
                best = Some((&shape.id, dist));
            }
        }
        best.map(|(id, dist)| (id.to_owned(), dist))
    }

    fn update_pulse(&mut self, dt_secs: f64) {
        if dt_secs <= 0.0 {
            return;
        }
        let amount = PULSE_DECAY_PER_SECOND * dt_secs;
        for shape in &mut self.shapes {
            shape.pulse = (shape.pulse - amount).max(0.0);
        }
    }

    fn apply_two_hand_scale(&mut self, pinching: &[CursorState]) {
        if pinching.len() != 2 || self.grabbed.len() != 1 {
            self.scale_start = None;
            return;
        }
        let Some(shape_id) = self.grabbed.keys().next().cloned() else {
            self.scale_start = None;
            return;
        };
        let hand_dist = (pinching[0].position[0] - pinching[1].position[0])
            .hypot(pinching[0].position[1] - pinching[1].position[1]);
        let Some(shape) = self.shapes.iter().find(|shape| shape.id == shape_id) else {
            self.scale_start = None;
            return;
        };
        let shape_scale = shape.scale;
        match &self.scale_start {
            Some(start) if start.shape_id == shape_id => {
                if start.hand_dist > MIN_SCALE_BASE_DISTANCE {
                    let ratio = hand_dist / start.hand_dist;
                    let new_scale = (start.scale * ratio).clamp(SCALE_MIN, SCALE_MAX);
                    if let Some(shape) = self.shapes.iter_mut().find(|shape| shape.id == shape_id) {
                        shape.scale = new_scale;
                    }
                }
            }
            _ => {
                self.scale_start = Some(ScaleStart {
                    shape_id,
                    hand_dist,
                    scale: shape_scale,
                });
            }
        }
    }

    fn apply_drag(&mut self, cursor: &CursorState, two_hand_pinch: bool) {
        let hand = cursor.hand;
        if cursor.pinching {
            let is_second_hand =
                two_hand_pinch && !self.grabbed.is_empty() && self.owner_of(hand).is_none();
            if !is_second_hand
                && self.owner_of(hand).is_none()
                && let Some((shape_id, _)) = self.nearest_free_shape(cursor.position)
            {
                self.grabbed.insert(shape_id.clone(), hand);
                if let Some(shape) = self.shapes.iter_mut().find(|shape| shape.id == shape_id) {
                    shape.pulse = 1.0;
                }
            }
            let shape_id = self.owner_of(hand);
            if let (Some(shape_id), Some(last)) = (shape_id, self.last_pos.get(&hand).copied()) {
                let dx = cursor.position[0] - last[0];
                let dy = cursor.position[1] - last[1];
                if dx != 0.0 || dy != 0.0 {
                    if let Some(shape) = self.shapes.iter_mut().find(|shape| shape.id == shape_id) {
                        shape.position[0] = (shape.position[0] + dx).clamp(0.0, 1.0);
                        shape.position[1] = (shape.position[1] + dy).clamp(0.0, 1.0);
                    }
                }
            }
        } else {
            self.release_hand(hand);
        }
        self.last_pos.insert(hand, cursor.position);
    }
}

impl Scene for ShapesScene {
    type Model = ShapesModel;

    fn reduce(&mut self, frame: &SceneFrame<'_>) -> Self::Model {
        self.update_pulse(frame.dt_secs);

        let pinching: Vec<CursorState> = frame
            .cursors
            .iter()
            .copied()
            .filter(|cursor| cursor.pinching)
            .collect();
        self.apply_two_hand_scale(&pinching);
        for hand in [Hand::Left, Hand::Right] {
            if let Some(cursor) = Self::cursor_for(frame.cursors, hand).copied() {
                let two_hand_pinch = pinching.len() == 2;
                self.apply_drag(&cursor, two_hand_pinch);
            } else {
                self.release_hand(hand);
                self.last_pos.remove(&hand);
            }
        }
        if self.scale_start.is_none() && pinching.len() == 2 && self.grabbed.len() == 1 {
            self.apply_two_hand_scale(&pinching);
        }

        let grabbed = self.grabbed.keys().cloned().collect();
        let cursors = frame
            .cursors
            .iter()
            .map(|cursor| SceneCursor {
                hand: cursor.hand,
                position: cursor.position,
                pinching: cursor.pinching,
            })
            .collect();
        ShapesModel {
            shapes: self.shapes.clone(),
            grabbed,
            cursors,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}
