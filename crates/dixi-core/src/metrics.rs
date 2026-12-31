//! Per-frame pipeline metrics with bounded history and on-demand percentiles.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// Maximum samples retained in the ring buffer.
pub const METRICS_CAPACITY: usize = 600;

/// One frame's measured pipeline timing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameMetric {
    pub sequence: u64,
    /// Capture timestamp in milliseconds on the monotonic pipeline clock.
    pub capture_ms: u64,
    pub inference_ms: f64,
    pub pipeline_ms: f64,
    pub end_to_end_ms: f64,
    /// Frames per second in the one-second window ending at this sample.
    pub fps: f64,
    /// Cumulative dropped-frame count at this sample.
    pub dropped: u64,
    pub provider: String,
}

/// Computable percentiles over inference latency.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatencyPercentiles {
    pub p50_ms: f64,
    pub p95_ms: f64,
}

/// Bounded metrics history.
#[derive(Debug, Clone)]
pub struct MetricsRecorder {
    capacity: usize,
    samples: VecDeque<FrameMetric>,
}

impl Default for MetricsRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricsRecorder {
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(METRICS_CAPACITY)
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            samples: VecDeque::with_capacity(capacity.max(1)),
        }
    }

    /// Records a sample, evicting the oldest once capacity is reached.
    pub fn push(&mut self, mut sample: FrameMetric) {
        sample.fps = self.fps_with_tick(sample.capture_ms);
        if self.samples.len() >= self.capacity {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.samples.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &FrameMetric> {
        self.samples.iter()
    }

    #[must_use]
    pub fn last(&self) -> Option<&FrameMetric> {
        self.samples.back()
    }

    /// Samples per second in the inclusive one-second window ending at `now_ms`.
    #[must_use]
    pub fn fps_at(&self, now_ms: u64) -> f64 {
        self.ticks_in_window(now_ms) as f64
    }

    fn ticks_in_window(&self, now_ms: u64) -> usize {
        let start = now_ms.saturating_sub(1000);
        self.samples
            .iter()
            .filter(|sample| sample.capture_ms >= start && sample.capture_ms <= now_ms)
            .count()
    }

    /// Current fps including a new tick at `now_ms`.
    #[must_use]
    pub fn fps_with_tick(&self, now_ms: u64) -> f64 {
        (self.ticks_in_window(now_ms) + 1) as f64
    }

    /// Nearest-rank percentiles over the retained samples.
    #[must_use]
    pub fn percentiles(&self) -> LatencyPercentiles {
        let mut values: Vec<f64> = self.samples.iter().map(|s| s.inference_ms).collect();
        LatencyPercentiles {
            p50_ms: nearest_rank(&mut values, 0.50),
            p95_ms: nearest_rank(&mut values, 0.95),
        }
    }
}

fn nearest_rank(values: &mut [f64], quantile: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(|a, b| a.total_cmp(b));
    let rank = (quantile * values.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(values.len() - 1);
    values[index]
}
