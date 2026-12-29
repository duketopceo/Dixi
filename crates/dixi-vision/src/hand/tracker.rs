//! Cross-frame hand association, handedness labels, and core-ready output.

use std::sync::Arc;

use dixi_core::gesture::{CursorSample, HandCursorState};
use dixi_core::landmarks::{LANDMARK_COUNT, Landmark, PINKY_MCP, THUMB_MCP, WRIST};
use dixi_core::scene::Hand;
use tracing::warn;

use super::palm;
use super::{HandError, landmark};
use crate::frame::Frame;
use crate::models::ModelId;
use crate::runtime::{LoadedModel, Runtime};

/// Maximum hands emitted for one frame.
pub const MAX_HANDS: usize = 2;
/// Maximum normalized wrist travel for matching a track to a detection.
pub const ASSOCIATION_THRESHOLD: f64 = 0.15;
/// Palm detection score threshold from the MediaPipe reference pipeline.
pub const PALM_SCORE_THRESHOLD: f64 = 0.5;
/// Palm non-max suppression intersection-over-union threshold.
pub const PALM_NMS_THRESHOLD: f64 = 0.3;
/// Hand landmark model confidence threshold.
pub const HAND_CONFIDENCE_THRESHOLD: f64 = 0.8;

/// Settings that affect hand tracking behavior.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TrackerConfig {
    /// Whether the capture was horizontally mirrored before tracking.
    ///
    /// Mirrored input swaps the physical left/right label derived from image
    /// geometry, without changing landmark coordinates.
    pub mirrored: bool,
}

/// One decoded hand observation in normalized image space.
#[derive(Debug, Clone, PartialEq)]
pub struct HandDetection {
    /// Twenty-one normalized landmarks in image space.
    pub landmarks: Vec<Landmark>,
    /// Palm bounding box `[x1, y1, x2, y2]` in frame pixels.
    pub palm_bbox: [f32; 4],
    /// Confidence from the hand landmark model.
    pub confidence: f64,
    /// Handedness derived from image geometry before mirror adjustment.
    pub geometric_handedness: Hand,
}

/// One tracked hand in normalized image space with core cursor and gesture state.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackedHand {
    /// Stable identity assigned when the hand first appeared.
    pub id: u64,
    /// Stable physical left/right label.
    pub hand: Hand,
    /// Twenty-one normalized landmarks.
    pub landmarks: Vec<Landmark>,
    /// Palm bounding box `[x1, y1, x2, y2]` in frame pixels.
    pub palm_bbox: [f32; 4],
    /// Confidence from the hand landmark model.
    pub confidence: f64,
    /// Core gesture, pinch strength, and smoothed cursor anchor.
    pub cursor: CursorSample,
}

impl TrackedHand {
    /// Classified gesture from `dixi-core`.
    #[must_use]
    pub const fn gesture(&self) -> dixi_core::gesture::Gesture {
        self.cursor.gesture
    }
}

/// Derives handedness from thumb side relative to the wrist-to-pinky axis.
///
/// In top-left-origin image coordinates, a positive cross product means the
/// thumb lies on the viewer's left, labeled [`Hand::Left`]. A negative cross
/// product is labeled [`Hand::Right`]. Returns `None` for fewer than 21 points.
#[must_use]
pub fn geometric_handedness(landmarks: &[Landmark]) -> Option<Hand> {
    if landmarks.len() < LANDMARK_COUNT {
        return None;
    }
    let wrist = landmarks[WRIST];
    let pinky = landmarks[PINKY_MCP];
    let thumb = landmarks[THUMB_MCP];
    let axis_x = pinky.x - wrist.x;
    let axis_y = pinky.y - wrist.y;
    let thumb_x = thumb.x - wrist.x;
    let thumb_y = thumb.y - wrist.y;
    let cross = axis_x * thumb_y - axis_y * thumb_x;
    Some(if cross >= 0.0 {
        Hand::Left
    } else {
        Hand::Right
    })
}

fn opposite(hand: Hand) -> Hand {
    match hand {
        Hand::Left => Hand::Right,
        Hand::Right => Hand::Left,
    }
}

fn adjust_for_mirror(hand: Hand, mirrored: bool) -> Hand {
    if mirrored { opposite(hand) } else { hand }
}

struct Track {
    id: u64,
    hand: Hand,
    wrist: [f64; 2],
    landmarks: Vec<Landmark>,
    palm_bbox: [f32; 4],
    confidence: f64,
    state: HandCursorState,
    sample: CursorSample,
}

impl Track {
    fn new(id: u64, hand: Hand, detection: HandDetection) -> Option<Self> {
        let mut state = HandCursorState::new();
        let sample = state.update(&detection.landmarks)?;
        let wrist = wrist_of(&detection.landmarks)?;
        Some(Self {
            id,
            hand,
            wrist,
            landmarks: detection.landmarks,
            palm_bbox: detection.palm_bbox,
            confidence: detection.confidence,
            state,
            sample,
        })
    }

    fn update(&mut self, detection: HandDetection) -> bool {
        let Some(sample) = self.state.update(&detection.landmarks) else {
            return false;
        };
        let Some(wrist) = wrist_of(&detection.landmarks) else {
            return false;
        };
        self.wrist = wrist;
        self.landmarks = detection.landmarks;
        self.palm_bbox = detection.palm_bbox;
        self.confidence = detection.confidence;
        self.sample = sample;
        true
    }

    fn output(&self) -> TrackedHand {
        TrackedHand {
            id: self.id,
            hand: self.hand,
            landmarks: self.landmarks.clone(),
            palm_bbox: self.palm_bbox,
            confidence: self.confidence,
            cursor: self.sample,
        }
    }
}

fn wrist_of(landmarks: &[Landmark]) -> Option<[f64; 2]> {
    if landmarks.len() < LANDMARK_COUNT {
        return None;
    }
    let wrist = landmarks[WRIST];
    Some([wrist.x, wrist.y])
}

/// Tracks hands across frames, keeping identities by nearest wrist association.
pub struct HandTracker {
    palm_model: Arc<LoadedModel>,
    landmark_model: Arc<LoadedModel>,
    config: TrackerConfig,
    tracks: Vec<Track>,
    next_id: u64,
}

impl HandTracker {
    /// Loads the palm and hand landmark sessions from a verified runtime.
    pub fn new(runtime: &Runtime, config: TrackerConfig) -> Result<Self, HandError> {
        let palm_model = runtime.load(ModelId::PalmDetection)?;
        let landmark_model = runtime.load(ModelId::HandLandmarks)?;
        Ok(Self {
            palm_model,
            landmark_model,
            config,
            tracks: Vec::new(),
            next_id: 1,
        })
    }

    /// Active tracker settings.
    #[must_use]
    pub const fn config(&self) -> TrackerConfig {
        self.config
    }

    /// Clears all tracks so the next hand starts with fresh state.
    pub fn reset(&mut self) {
        self.tracks.clear();
    }

    /// Runs palm detection and landmarks on a frame, then updates tracking.
    ///
    /// Any failed frame clears existing associations so the next valid frame
    /// starts with fresh identities and smoothing state.
    pub fn detect(&mut self, frame: &Frame) -> Result<Vec<TrackedHand>, HandError> {
        if let Err(error) = validate_frame(frame) {
            return Err(self.fail(error));
        }
        let palm_input = palm::preprocess(frame);
        let outputs = match self.palm_model.run(&palm_input.data) {
            Ok(outputs) => outputs,
            Err(error) => return Err(self.fail(error.into())),
        };
        let candidates = match palm::decode_outputs(&outputs, &palm_input) {
            Ok(candidates) => candidates,
            Err(error) => return Err(self.fail(error)),
        };
        self.detect_candidates(frame, candidates)
    }

    fn detect_candidates(
        &mut self,
        frame: &Frame,
        candidates: Vec<palm::PalmCandidate>,
    ) -> Result<Vec<TrackedHand>, HandError> {
        let mut detections = Vec::new();
        for candidate in candidates {
            if detections.len() >= MAX_HANDS {
                break;
            }
            let pose = match landmark::detect(&self.landmark_model, frame, &candidate) {
                Ok(Some(pose)) => pose,
                Ok(None) => continue,
                Err(HandError::Geometry { reason }) => {
                    warn!(
                        model = %ModelId::HandLandmarks,
                        %reason,
                        "skipping palm candidate with invalid crop geometry"
                    );
                    continue;
                }
                Err(error) => return Err(self.fail(error)),
            };
            let Some(handedness) = geometric_handedness(&pose.landmarks) else {
                continue;
            };
            detections.push(HandDetection {
                landmarks: pose.landmarks,
                palm_bbox: candidate.bbox,
                confidence: pose.confidence,
                geometric_handedness: handedness,
            });
        }
        Ok(self.track_detections(detections))
    }

    fn fail(&mut self, error: HandError) -> HandError {
        self.reset();
        error
    }

    /// Associates decoded observations with existing tracks and emits hand state.
    ///
    /// Detections are matched one-to-one by nearest wrist within
    /// [`ASSOCIATION_THRESHOLD`]. Matched tracks keep their identity and label.
    /// Unmatched tracks are dropped, so a returning hand starts fresh with a new
    /// id and reset smoothing and pinch state. New labels avoid collisions with
    /// labels already in use, assigning hands left-to-right when needed.
    pub fn track_detections(&mut self, detections: Vec<HandDetection>) -> Vec<TrackedHand> {
        let mut filtered: Vec<HandDetection> = detections
            .into_iter()
            .filter(|detection| detection.landmarks.len() >= LANDMARK_COUNT)
            .map(|mut detection| {
                detection.geometric_handedness =
                    adjust_for_mirror(detection.geometric_handedness, self.config.mirrored);
                detection
            })
            .collect();
        filtered.sort_by(|left, right| right.confidence.total_cmp(&left.confidence));
        filtered.truncate(MAX_HANDS);

        let mut old_tracks = std::mem::take(&mut self.tracks);
        let mut pairs = Vec::new();
        for (track_index, track) in old_tracks.iter().enumerate() {
            for (detection_index, detection) in filtered.iter().enumerate() {
                let Some(wrist) = wrist_of(&detection.landmarks) else {
                    continue;
                };
                let distance = (wrist[0] - track.wrist[0]).hypot(wrist[1] - track.wrist[1]);
                if distance <= ASSOCIATION_THRESHOLD {
                    pairs.push((distance, track_index, detection_index));
                }
            }
        }
        pairs.sort_by(|left, right| {
            left.0
                .total_cmp(&right.0)
                .then_with(|| left.1.cmp(&right.1))
                .then_with(|| left.2.cmp(&right.2))
        });

        let mut track_slots: Vec<Option<Track>> = old_tracks.drain(..).map(Some).collect();
        let mut detection_used = vec![false; filtered.len()];
        let mut next_tracks = Vec::new();
        for (_, track_index, detection_index) in pairs {
            if detection_used[detection_index] {
                continue;
            }
            let Some(slot) = track_slots.get_mut(track_index) else {
                continue;
            };
            let Some(mut track) = slot.take() else {
                continue;
            };
            let detection = filtered[detection_index].clone();
            detection_used[detection_index] = true;
            if track.update(detection) {
                next_tracks.push(track);
            }
        }

        let mut label_used = [false; 2];
        for track in &next_tracks {
            label_used[label_index(track.hand)] = true;
        }
        let mut new_indices: Vec<usize> = detection_used
            .iter()
            .enumerate()
            .filter_map(|(index, &used)| (!used).then_some(index))
            .collect();
        new_indices.sort_by(|&left, &right| {
            let left_wrist = wrist_of(&filtered[left].landmarks).unwrap_or([0.0, 0.0]);
            let right_wrist = wrist_of(&filtered[right].landmarks).unwrap_or([0.0, 0.0]);
            left_wrist[0]
                .total_cmp(&right_wrist[0])
                .then_with(|| left_wrist[1].total_cmp(&right_wrist[1]))
        });
        for detection_index in new_indices {
            let detection = filtered[detection_index].clone();
            let preferred = detection.geometric_handedness;
            let label = if !label_used[label_index(preferred)] {
                preferred
            } else {
                opposite(preferred)
            };
            if label_used[label_index(label)] {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            if let Some(track) = Track::new(id, label, detection) {
                label_used[label_index(label)] = true;
                next_tracks.push(track);
            }
        }
        next_tracks.sort_by(|left, right| {
            left.wrist[0]
                .total_cmp(&right.wrist[0])
                .then_with(|| left.wrist[1].total_cmp(&right.wrist[1]))
        });
        let output = next_tracks.iter().map(Track::output).collect();
        self.tracks = next_tracks;
        output
    }
}

const fn label_index(hand: Hand) -> usize {
    match hand {
        Hand::Left => 0,
        Hand::Right => 1,
    }
}

fn validate_frame(frame: &Frame) -> Result<(), HandError> {
    if frame.width == 0 || frame.height == 0 {
        return Err(HandError::InvalidFrame {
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
        Some(expected) => Err(HandError::InvalidFrame {
            reason: format!(
                "expected {expected} RGB bytes for {}x{}, found {}",
                frame.width,
                frame.height,
                frame.rgb.len()
            ),
        }),
        None => Err(HandError::InvalidFrame {
            reason: format!("frame dimensions {}x{} overflow", frame.width, frame.height),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use dixi_core::settings::ExecutionProvider;

    use super::*;

    #[test]
    fn invalid_candidate_geometry_is_skipped_without_failing_frame() {
        let _serial = crate::MODEL_TEST_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = Runtime::new(ExecutionProvider::Cpu).expect("cpu runtime");
        let mut tracker =
            HandTracker::new(&runtime, TrackerConfig::default()).expect("hand tracker");
        let frame = Frame::new(8, 8, vec![0_u8; 8 * 8 * 3], 0, Instant::now()).expect("frame");
        let candidate = palm::PalmCandidate {
            bbox: [f32::NAN; 4],
            landmarks: [[f32::NAN; 2]; 7],
            score: 0.9,
        };
        let hands = tracker
            .detect_candidates(&frame, vec![candidate])
            .expect("geometry failure belongs to one candidate");
        assert!(hands.is_empty());
    }
}
