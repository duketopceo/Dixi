//! Gesture classification, pinch hysteresis, and per-hand cursor tracking.

use serde::{Deserialize, Serialize};

use crate::homography::Point2;
use crate::landmarks::{
    INDEX_MCP, INDEX_TIP, LANDMARK_COUNT, Landmark, MIDDLE_MCP, MIDDLE_TIP, PINKY_MCP, PINKY_TIP,
    RING_MCP, RING_TIP, THUMB_MCP, THUMB_TIP, WRIST,
};
use crate::smooth::PositionSmoother;

/// Pinch strength that enters the pinched state.
pub const PINCH_ON: f64 = 0.82;
/// Pinch strength below which an existing pinch releases.
pub const PINCH_OFF: f64 = 0.70;
/// A fingertip is extended when it is this many times further than its MCP joint.
pub const FINGER_EXTENSION_RATIO: f64 = 1.15;

/// Hand size below which pinch strength is reported as zero.
const MIN_HAND_SIZE: f64 = 1e-6;

/// Classified hand gesture.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gesture {
    Pinch,
    OpenPalm,
    ClosedFist,
    Point,
    #[default]
    None,
}

/// Distance between two landmarks in normalized image space.
#[must_use]
pub fn dist(a: &Landmark, b: &Landmark) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Pinch strength in `0..=1`: 1 when the thumb and index tips touch.
///
/// Normalized by wrist-to-index-MCP distance so it holds at any camera distance.
#[must_use]
pub fn pinch_strength(landmarks: &[Landmark]) -> f64 {
    if landmarks.len() < LANDMARK_COUNT {
        return 0.0;
    }
    let tip_dist = dist(&landmarks[THUMB_TIP], &landmarks[INDEX_TIP]);
    let hand_size = dist(&landmarks[WRIST], &landmarks[INDEX_MCP]);
    if hand_size < MIN_HAND_SIZE {
        return 0.0;
    }
    let ratio = tip_dist / hand_size;
    (1.0 - (ratio - 0.25) / 0.75).clamp(0.0, 1.0)
}

/// Pinch state with hysteresis: enter above [`PINCH_ON`], leave at or below [`PINCH_OFF`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PinchState {
    pinching: bool,
}

impl PinchState {
    #[must_use]
    pub const fn new() -> Self {
        Self { pinching: false }
    }

    #[must_use]
    pub const fn is_pinching(&self) -> bool {
        self.pinching
    }

    /// Feeds a new strength and returns the updated pinch state.
    pub fn update(&mut self, strength: f64) -> bool {
        self.pinching = if self.pinching {
            strength > PINCH_OFF
        } else {
            strength > PINCH_ON
        };
        self.pinching
    }

    pub fn reset(&mut self) {
        self.pinching = false;
    }
}

/// Which fingers are extended, from tip-versus-joint distance to the wrist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FingerStates {
    pub thumb: bool,
    pub index: bool,
    pub middle: bool,
    pub ring: bool,
    pub pinky: bool,
}

/// Finger-extension flags for a 21-point hand.
#[must_use]
pub fn finger_states(landmarks: &[Landmark]) -> FingerStates {
    if landmarks.len() < LANDMARK_COUNT {
        return FingerStates {
            thumb: false,
            index: false,
            middle: false,
            ring: false,
            pinky: false,
        };
    }
    let extended = |tip: usize, mcp: usize| {
        let tip_dist = dist(&landmarks[tip], &landmarks[WRIST]);
        let mcp_dist = dist(&landmarks[mcp], &landmarks[WRIST]);
        tip_dist > mcp_dist * FINGER_EXTENSION_RATIO
    };
    FingerStates {
        thumb: extended(THUMB_TIP, THUMB_MCP),
        index: extended(INDEX_TIP, INDEX_MCP),
        middle: extended(MIDDLE_TIP, MIDDLE_MCP),
        ring: extended(RING_TIP, RING_MCP),
        pinky: extended(PINKY_TIP, PINKY_MCP),
    }
}

/// Classifies a hand frame and advances the pinch hysteresis state.
///
/// Pinch comes from the hysteresis state. Otherwise finger extension decides:
/// four extended fingers is open palm, index only is point, none is closed fist,
/// and everything else is `None`.
pub fn classify_gesture(landmarks: &[Landmark], pinch: &mut PinchState) -> Gesture {
    if pinch.update(pinch_strength(landmarks)) {
        return Gesture::Pinch;
    }
    let fingers = finger_states(landmarks);
    let four = fingers.index && fingers.middle && fingers.ring && fingers.pinky;
    let none = !fingers.index && !fingers.middle && !fingers.ring && !fingers.pinky;
    if four {
        Gesture::OpenPalm
    } else if fingers.index && !fingers.middle && !fingers.ring && !fingers.pinky {
        Gesture::Point
    } else if none {
        Gesture::ClosedFist
    } else {
        Gesture::None
    }
}

/// Cursor anchor in camera space: the index tip, or the thumb-index midpoint when pinching.
#[must_use]
pub fn cursor_point(landmarks: &[Landmark], gesture: Gesture) -> Point2 {
    if landmarks.len() < LANDMARK_COUNT {
        return [0.0, 0.0];
    }
    if gesture == Gesture::Pinch {
        [
            (landmarks[THUMB_TIP].x + landmarks[INDEX_TIP].x) / 2.0,
            (landmarks[THUMB_TIP].y + landmarks[INDEX_TIP].y) / 2.0,
        ]
    } else {
        [landmarks[INDEX_TIP].x, landmarks[INDEX_TIP].y]
    }
}

/// One processed hand frame in camera space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CursorSample {
    pub cursor: Point2,
    pub gesture: Gesture,
    pub pinch_strength: f64,
}

/// Per-hand pipeline: gesture classification, cursor anchor, and smoothing.
///
/// One instance belongs to one physical hand. Call [`Self::reset`] when the hand
/// leaves the frame, so the next appearance starts clean.
#[derive(Debug, Clone, Default)]
pub struct HandCursorState {
    pinch: PinchState,
    smoother: PositionSmoother,
    gesture: Gesture,
}

impl HandCursorState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Classifies the hand, picks the cursor anchor, and smooths it.
    pub fn update(&mut self, landmarks: &[Landmark]) -> Option<CursorSample> {
        if landmarks.len() < LANDMARK_COUNT {
            return None;
        }
        let strength = pinch_strength(landmarks);
        let gesture = classify_gesture(landmarks, &mut self.pinch);
        self.gesture = gesture;
        let anchor = cursor_point(landmarks, gesture);
        let cursor = self.smoother.smooth(anchor[0], anchor[1]);
        Some(CursorSample {
            cursor,
            gesture,
            pinch_strength: strength,
        })
    }

    /// Clears the smoother and pinch state for a hand that left the frame.
    pub fn reset(&mut self) {
        self.pinch.reset();
        self.smoother.reset();
        self.gesture = Gesture::None;
    }

    #[must_use]
    pub const fn gesture(&self) -> Gesture {
        self.gesture
    }
}
