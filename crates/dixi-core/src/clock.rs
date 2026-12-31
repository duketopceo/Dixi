//! Monotonic clocks for the live pipeline and deterministic replay.

use std::time::Instant;

/// Source of monotonic timestamps in milliseconds.
pub trait Clock: Send {
    /// Milliseconds since an arbitrary monotonic origin.
    fn now_ms(&self) -> u64;
}

/// Real monotonic wall clock.
#[derive(Debug, Clone)]
pub struct SystemClock {
    origin: Instant,
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemClock {
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Clock for SystemClock {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX)
    }
}

/// Deterministic clock driven by replay timestamps or tests.
#[derive(Debug, Clone, Copy, Default)]
pub struct VirtualClock {
    now_ms: u64,
}

impl VirtualClock {
    #[must_use]
    pub const fn new(now_ms: u64) -> Self {
        Self { now_ms }
    }

    #[must_use]
    pub const fn now(&self) -> u64 {
        self.now_ms
    }

    /// Sets an absolute timestamp. Time never moves backwards.
    pub fn set(&mut self, timestamp_ms: u64) {
        self.now_ms = self.now_ms.max(timestamp_ms);
    }

    /// Advances by a non-negative duration.
    pub fn advance(&mut self, delta_ms: u64) {
        self.now_ms = self.now_ms.saturating_add(delta_ms);
    }
}

impl Clock for VirtualClock {
    fn now_ms(&self) -> u64 {
        self.now_ms
    }
}
