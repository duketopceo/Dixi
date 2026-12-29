//! Exponential cursor smoothing with outlier rejection.

use crate::homography::Point2;

/// Default trust in each new sample.
pub const DEFAULT_ALPHA: f64 = 0.35;
/// Samples further than this from the previous position are rejected.
pub const DEFAULT_OUTLIER_THRESHOLD: f64 = 0.25;

/// Exponential position filter. The first sample passes through untouched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionSmoother {
    alpha: f64,
    outlier_threshold: f64,
    last: Option<Point2>,
}

impl Default for PositionSmoother {
    fn default() -> Self {
        Self::new()
    }
}

impl PositionSmoother {
    #[must_use]
    pub const fn new() -> Self {
        Self::with_params(DEFAULT_ALPHA, DEFAULT_OUTLIER_THRESHOLD)
    }

    #[must_use]
    pub const fn with_params(alpha: f64, outlier_threshold: f64) -> Self {
        Self {
            alpha,
            outlier_threshold,
            last: None,
        }
    }

    /// Returns the smoothed point, or the previous point when the sample is an outlier.
    pub fn smooth(&mut self, x: f64, y: f64) -> Point2 {
        let Some(last) = self.last else {
            let first = [x, y];
            self.last = Some(first);
            return first;
        };
        if (x - last[0]).hypot(y - last[1]) > self.outlier_threshold {
            return last;
        }
        let next = [
            self.alpha * x + (1.0 - self.alpha) * last[0],
            self.alpha * y + (1.0 - self.alpha) * last[1],
        ];
        self.last = Some(next);
        next
    }

    /// Clears the filter so the next sample passes through untouched.
    pub fn reset(&mut self) {
        self.last = None;
    }

    #[must_use]
    pub const fn last(&self) -> Option<Point2> {
        self.last
    }
}
