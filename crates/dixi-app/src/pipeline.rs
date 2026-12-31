//! Frame pipeline state, adaptive degradation, and latest-wins dropping.

use dixi_core::metrics::FrameMetric;

/// Slow-frame threshold above which the next frame runs hand-only.
pub const SLOW_FRAME_MS: f64 = 25.0;

/// Outcome of admitting a frame for inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    HandOnly,
    HandsAndFace,
}

/// Pure pipeline controller shared by the live worker and tests.
#[derive(Debug, Clone, Default)]
pub struct PipelineController {
    pending_drops: u64,
    total_drops: u64,
    face_enabled: bool,
    force_hand_only: bool,
    last_inference_ms: Option<f64>,
}

impl PipelineController {
    /// Creates a controller with face tracking enabled or disabled by settings.
    #[must_use]
    pub fn new(face_enabled: bool) -> Self {
        Self {
            face_enabled,
            ..Self::default()
        }
    }

    /// Latest-wins submit: an unprocessed queued frame is dropped and counted.
    pub fn submit_frame(&mut self, queued_already: bool) -> bool {
        if queued_already {
            self.pending_drops += 1;
            self.total_drops += 1;
            return false;
        }
        true
    }

    /// Decides which models run for the next frame.
    #[must_use]
    pub fn admission(&self) -> Admission {
        if self.face_enabled && !self.force_hand_only {
            Admission::HandsAndFace
        } else {
            Admission::HandOnly
        }
    }

    /// Consumes pending drops when a frame leaves the queue.
    pub fn take_pending_drops(&mut self) -> u64 {
        std::mem::take(&mut self.pending_drops)
    }

    /// Updates adaptive degradation after inference finishes.
    pub fn record_inference(&mut self, inference_ms: f64) -> Admission {
        self.last_inference_ms = Some(inference_ms);
        if inference_ms > SLOW_FRAME_MS && self.admission() == Admission::HandsAndFace {
            self.force_hand_only = true;
            Admission::HandOnly
        } else if self.force_hand_only && inference_ms < SLOW_FRAME_MS && self.face_enabled {
            self.force_hand_only = false;
            Admission::HandsAndFace
        } else {
            self.admission()
        }
    }

    #[must_use]
    pub fn total_drops(&self) -> u64 {
        self.total_drops
    }

    #[must_use]
    pub fn is_degraded(&self) -> bool {
        self.force_hand_only
    }

    #[must_use]
    pub fn last_inference_ms(&self) -> Option<f64> {
        self.last_inference_ms
    }

    /// Builds a metric record for the current frame.
    #[must_use]
    pub fn metric(
        &mut self,
        sequence: u64,
        capture_ms: f64,
        inference_ms: f64,
        pipeline_ms: f64,
        provider: &str,
    ) -> FrameMetric {
        let dropped = self.take_pending_drops();
        FrameMetric {
            sequence,
            capture_ms: capture_ms.round() as u64,
            inference_ms,
            pipeline_ms,
            end_to_end_ms: capture_ms + pipeline_ms,
            fps: 0.0,
            dropped,
            provider: provider.into(),
        }
    }
}
