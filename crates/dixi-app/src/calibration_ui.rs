//! Calibration wizard state derived from the core dwell-capture machine.

use dixi_core::calibration::{
    CalibrationEvent, CalibrationFsm, DWELL_MS, PROJECTOR_TARGETS, SavedCalibration,
    select_hand_tip,
};
use dixi_core::homography::{Point2, reprojection_error};

/// Success animation duration after the fourth corner captures.
pub const SUCCESS_FLASH_MS: u64 = 1200;

/// UI state for the four-corner calibration wizard.
#[derive(Debug, Clone)]
pub struct CalibrationUi {
    fsm: CalibrationFsm,
    completed_at_ms: Option<u64>,
    last_event: CalibrationEvent,
    completed_corners: usize,
}

impl CalibrationUi {
    #[must_use]
    pub fn new(saved: Option<SavedCalibration>) -> Self {
        Self {
            fsm: CalibrationFsm::new(saved),
            completed_at_ms: None,
            last_event: CalibrationEvent::Idle,
            completed_corners: 0,
        }
    }

    /// Starts the wizard and snapshots the saved calibration for Esc/cancel.
    pub fn begin(&mut self) {
        self.completed_at_ms = None;
        self.completed_corners = 0;
        self.last_event = CalibrationEvent::Idle;
        self.fsm.begin();
    }

    /// Cancels the wizard, restoring the pre-calibration snapshot.
    pub fn cancel(&mut self) {
        self.fsm.cancel();
        self.completed_at_ms = None;
        self.completed_corners = 0;
        self.last_event = CalibrationEvent::Idle;
    }

    /// Polls with both hands; the right hand takes priority.
    pub fn poll_hands(&mut self, now_ms: u64, right: Option<Point2>, left: Option<Point2>) {
        if !self.fsm.is_calibrating() {
            return;
        }
        let event = self.fsm.poll_hands(now_ms, right, left);
        self.last_event = event;
        match event {
            CalibrationEvent::Captured { corner, .. } => {
                self.completed_corners = corner + 1;
                if !self.fsm.is_calibrating() {
                    self.completed_at_ms = Some(now_ms);
                }
            }
            CalibrationEvent::Restarted => {
                self.completed_corners = 0;
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn is_calibrating(&self) -> bool {
        self.fsm.is_calibrating()
    }

    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self.fsm.is_calibrating() && self.completed_at_ms.is_some()
    }

    #[must_use]
    pub fn completed_corners(&self) -> usize {
        self.completed_corners
    }

    #[must_use]
    pub fn target(&self) -> Option<Point2> {
        self.fsm.current_target()
    }

    #[must_use]
    pub fn target_index(&self) -> usize {
        self.fsm
            .points()
            .len()
            .min(PROJECTOR_TARGETS.len().saturating_sub(1))
    }

    #[must_use]
    pub fn progress(&self) -> f64 {
        self.fsm.progress()
    }

    #[must_use]
    pub fn phase(&self) -> dixi_core::calibration::FsmPhase {
        self.fsm.phase()
    }

    #[must_use]
    pub fn last_event(&self) -> CalibrationEvent {
        self.last_event
    }

    #[must_use]
    pub fn saved(&self) -> Option<&SavedCalibration> {
        self.fsm.saved()
    }

    #[must_use]
    pub fn reprojection_error(&self) -> Option<f64> {
        let saved = self.fsm.saved()?;
        let src: Vec<Point2> = saved.points.iter().map(|pair| pair.camera).collect();
        let dst: Vec<Point2> = saved.points.iter().map(|pair| pair.projector).collect();
        reprojection_error(&saved.homography, &src, &dst)
    }

    /// Success overlay visibility with a 1200 ms fade.
    #[must_use]
    pub fn success_alpha(&self, now_ms: u64) -> f32 {
        let Some(completed) = self.completed_at_ms else {
            return 0.0;
        };
        let elapsed = now_ms.saturating_sub(completed);
        if elapsed >= SUCCESS_FLASH_MS {
            0.0
        } else {
            (1.0 - elapsed as f64 / SUCCESS_FLASH_MS as f64) as f32
        }
    }

    /// Dwell progress ring radius helper used by the projection view.
    #[must_use]
    pub fn dwell_progress(&self) -> f64 {
        self.progress()
    }

    /// Exposes the core timing constant to the control instructions.
    #[must_use]
    pub fn dwell_ms() -> u64 {
        DWELL_MS
    }

    /// Tip selection helper shared with the projection view.
    #[must_use]
    pub fn select_tip(right: Option<Point2>, left: Option<Point2>) -> Option<Point2> {
        select_hand_tip(right, left)
    }
}

impl Default for CalibrationUi {
    fn default() -> Self {
        Self::new(None)
    }
}
