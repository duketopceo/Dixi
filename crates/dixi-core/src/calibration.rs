//! Four-corner calibration: saved record validation and the dwell-capture state machine.

use serde::{Deserialize, Serialize};

use crate::homography::{
    Homography, NUM_CORNERS, Point2, PointPair, apply_homography, compute_homography,
    validate_corners,
};

/// Projector corner targets, inset so they stay visible on the projection.
pub const PROJECTOR_TARGETS: [Point2; NUM_CORNERS] =
    [[0.05, 0.05], [0.95, 0.05], [0.95, 0.95], [0.05, 0.95]];
/// Fingertip must stay within this radius of its anchor to keep dwelling.
pub const STABILITY_RADIUS: f64 = 0.02;
/// After a capture the fingertip must move this far before the next corner arms.
pub const RELEASE_DISTANCE: f64 = STABILITY_RADIUS * 2.0;
/// How long a fingertip must hold still to capture a corner.
pub const DWELL_MS: u64 = 800;
/// Cadence at which the UI polls the state machine.
pub const POLL_MS: u64 = 50;

/// Validation failure for a saved calibration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CalibrationError {
    #[error("expected {expected} calibration points, got {actual}")]
    WrongPointCount { expected: usize, actual: usize },
    #[error("calibration coordinate {index} is not finite")]
    NonFiniteCoordinate { index: usize },
    #[error("calibration coordinate {index} is outside [0, 1]")]
    OutOfRangeCoordinate { index: usize },
    #[error("homography value {index} is not finite")]
    NonFiniteHomography { index: usize },
}

fn validate_coord(value: f64, index: usize) -> Result<(), CalibrationError> {
    if !value.is_finite() {
        return Err(CalibrationError::NonFiniteCoordinate { index });
    }
    if !(0.0..=1.0).contains(&value) {
        return Err(CalibrationError::OutOfRangeCoordinate { index });
    }
    Ok(())
}

/// Validates point pairs and homography in memory.
///
/// Point count must be four, all coordinates finite and inside `[0, 1]`,
/// and all homography entries finite.
pub fn validate_calibration(
    points: &[PointPair],
    homography: &Homography,
) -> Result<(), CalibrationError> {
    if points.len() != NUM_CORNERS {
        return Err(CalibrationError::WrongPointCount {
            expected: NUM_CORNERS,
            actual: points.len(),
        });
    }
    let mut index = 0;
    for pair in points {
        for value in [
            pair.camera[0],
            pair.camera[1],
            pair.projector[0],
            pair.projector[1],
        ] {
            validate_coord(value, index)?;
            index += 1;
        }
    }
    for (i, value) in homography.iter().enumerate() {
        if !value.is_finite() {
            return Err(CalibrationError::NonFiniteHomography { index: i });
        }
    }
    Ok(())
}

/// A completed calibration: four corner pairs and the homography they produce.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCalibration {
    pub points: Vec<PointPair>,
    pub homography: Homography,
}

impl SavedCalibration {
    /// Validates the record in memory.
    pub fn validate(&self) -> Result<(), CalibrationError> {
        validate_calibration(&self.points, &self.homography)
    }
}

/// Visible phase of the calibration flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FsmPhase {
    /// Not calibrating.
    Idle,
    /// Waiting for a fingertip to settle at the next target.
    Armed,
    /// Holding still; `progress` runs from 0 to 1.
    Dwelling,
    /// Corner captured; waiting for the fingertip to leave before the next arms.
    Advance,
}

/// Result of one poll or capture step.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CalibrationEvent {
    /// Not calibrating.
    Idle,
    /// No hand, or still waiting to move away from the last capture.
    Waiting,
    /// Holding still on the current target; `progress` is `0..=1`.
    Dwelling { progress: f64 },
    /// A corner was captured. `corner` is its zero-based index.
    Captured { corner: usize, completed: bool },
    /// The four corners were degenerate; the flow restarted at corner one.
    Restarted,
}

enum CaptureOutcome {
    Advanced,
    Complete,
    Restarted,
}

/// Dwell-capture state machine for the calibration wizard.
#[derive(Debug, Clone, PartialEq)]
pub struct CalibrationFsm {
    calibrating: bool,
    points: Vec<PointPair>,
    saved: Option<SavedCalibration>,
    pre_points: Vec<PointPair>,
    pre_saved: Option<SavedCalibration>,
    anchor: Option<Point2>,
    dwell_start_ms: Option<u64>,
    release: Option<Point2>,
    progress: f64,
}

impl Default for CalibrationFsm {
    fn default() -> Self {
        Self::new(None)
    }
}

impl CalibrationFsm {
    /// Builds the machine from an already-loaded calibration, if any.
    #[must_use]
    pub fn new(saved: Option<SavedCalibration>) -> Self {
        let points = saved.as_ref().map(|s| s.points.clone()).unwrap_or_default();
        Self {
            calibrating: false,
            points,
            saved,
            pre_points: Vec::new(),
            pre_saved: None,
            anchor: None,
            dwell_start_ms: None,
            release: None,
            progress: 0.0,
        }
    }

    #[must_use]
    pub const fn is_calibrating(&self) -> bool {
        self.calibrating
    }

    #[must_use]
    pub fn points(&self) -> &[PointPair] {
        &self.points
    }

    #[must_use]
    pub const fn saved(&self) -> Option<&SavedCalibration> {
        self.saved.as_ref()
    }

    #[must_use]
    pub const fn progress(&self) -> f64 {
        self.progress
    }

    /// Projector target for the next corner, if calibrating and corners remain.
    #[must_use]
    pub fn current_target(&self) -> Option<Point2> {
        if self.calibrating && self.points.len() < NUM_CORNERS {
            Some(PROJECTOR_TARGETS[self.points.len()])
        } else {
            None
        }
    }

    #[must_use]
    pub fn phase(&self) -> FsmPhase {
        if !self.calibrating {
            FsmPhase::Idle
        } else if self.release.is_some() {
            FsmPhase::Advance
        } else if self.anchor.is_some() {
            FsmPhase::Dwelling
        } else {
            FsmPhase::Armed
        }
    }

    fn clear_transient(&mut self) {
        self.anchor = None;
        self.dwell_start_ms = None;
        self.release = None;
        self.progress = 0.0;
    }

    /// Starts calibration, snapshotting the current points for cancel.
    pub fn begin(&mut self) {
        self.pre_points = self.points.clone();
        self.pre_saved = self.saved.clone();
        self.calibrating = true;
        self.points.clear();
        self.clear_transient();
    }

    /// Cancels calibration and restores the snapshot taken at [`Self::begin`].
    pub fn cancel(&mut self) {
        if !self.calibrating {
            return;
        }
        self.calibrating = false;
        self.points.clone_from(&self.pre_points);
        if self.pre_saved.is_some() {
            self.saved = self.pre_saved.take();
        }
        self.pre_points.clear();
        self.clear_transient();
    }

    /// Removes the saved calibration and any in-progress corners.
    pub fn clear(&mut self) {
        self.calibrating = false;
        self.points.clear();
        self.saved = None;
        self.pre_points.clear();
        self.pre_saved = None;
        self.clear_transient();
    }

    /// Polls the machine with the fingertip position at `now_ms`.
    ///
    /// A fingertip within [`STABILITY_RADIUS`] of its anchor for [`DWELL_MS`]
    /// captures the corner. After a capture the fingertip must move at least
    /// [`RELEASE_DISTANCE`] away before the next corner arms.
    pub fn poll(&mut self, now_ms: u64, tip: Option<Point2>) -> CalibrationEvent {
        if !self.calibrating {
            return CalibrationEvent::Idle;
        }
        let Some(tip) = tip else {
            self.clear_transient();
            return CalibrationEvent::Waiting;
        };
        if let Some(release) = self.release {
            let moved = (tip[0] - release[0]).hypot(tip[1] - release[1]);
            if moved < RELEASE_DISTANCE {
                self.progress = 0.0;
                return CalibrationEvent::Waiting;
            }
            self.release = None;
        }
        let Some(anchor) = self.anchor else {
            self.anchor = Some(tip);
            self.dwell_start_ms = Some(now_ms);
            self.progress = 0.0;
            return CalibrationEvent::Dwelling { progress: 0.0 };
        };
        let moved = (tip[0] - anchor[0]).hypot(tip[1] - anchor[1]);
        if moved > STABILITY_RADIUS {
            self.anchor = Some(tip);
            self.dwell_start_ms = Some(now_ms);
            self.progress = 0.0;
            return CalibrationEvent::Dwelling { progress: 0.0 };
        }
        let started = self.dwell_start_ms.unwrap_or(now_ms);
        let elapsed = now_ms.saturating_sub(started);
        self.progress = (elapsed as f64 / DWELL_MS as f64).min(1.0);
        if elapsed < DWELL_MS {
            return CalibrationEvent::Dwelling {
                progress: self.progress,
            };
        }
        let corner = self.points.len();
        let outcome = self.capture(anchor);
        self.anchor = None;
        self.dwell_start_ms = None;
        self.progress = 0.0;
        match outcome {
            CaptureOutcome::Advanced => {
                self.release = Some(anchor);
                CalibrationEvent::Captured {
                    corner,
                    completed: false,
                }
            }
            CaptureOutcome::Complete => {
                self.release = None;
                CalibrationEvent::Captured {
                    corner,
                    completed: true,
                }
            }
            CaptureOutcome::Restarted => {
                self.release = None;
                CalibrationEvent::Restarted
            }
        }
    }

    /// Polls using both hands. The right hand wins when both are present.
    pub fn poll_hands(
        &mut self,
        now_ms: u64,
        right: Option<Point2>,
        left: Option<Point2>,
    ) -> CalibrationEvent {
        self.poll(now_ms, select_hand_tip(right, left))
    }

    fn capture(&mut self, camera: Point2) -> CaptureOutcome {
        let projector = PROJECTOR_TARGETS[self.points.len().min(NUM_CORNERS - 1)];
        self.points.push(PointPair { camera, projector });
        if self.points.len() < NUM_CORNERS {
            return CaptureOutcome::Advanced;
        }
        let camera_pts: Vec<Point2> = self.points.iter().map(|p| p.camera).collect();
        let projector_pts: Vec<Point2> = self.points.iter().map(|p| p.projector).collect();
        let homography = if validate_corners(&camera_pts) && validate_corners(&projector_pts) {
            compute_homography(&camera_pts, &projector_pts)
        } else {
            None
        };
        match homography {
            Some(homography) => {
                self.saved = Some(SavedCalibration {
                    points: self.points.clone(),
                    homography,
                });
                self.calibrating = false;
                self.pre_points.clear();
                self.pre_saved = None;
                CaptureOutcome::Complete
            }
            None => {
                self.points.clear();
                CaptureOutcome::Restarted
            }
        }
    }

    /// Camera space to projector space, or `None` without a valid calibration.
    #[must_use]
    pub fn to_projector(&self, x: f64, y: f64) -> Option<Point2> {
        self.saved
            .as_ref()
            .and_then(|s| apply_homography(&s.homography, x, y))
    }

    /// Maps a smoothed camera cursor to projector space.
    ///
    /// Without a calibration the cursor mirrors camera x, as the legacy app did.
    #[must_use]
    pub fn map_cursor(&self, x: f64, y: f64) -> Point2 {
        self.to_projector(x, y).unwrap_or([1.0 - x, y])
    }
}

/// Right hand first, left hand as fallback.
#[must_use]
pub const fn select_hand_tip(right: Option<Point2>, left: Option<Point2>) -> Option<Point2> {
    match right {
        Some(tip) => Some(tip),
        None => left,
    }
}
