//! Bounded in-memory log tail shared by tracing and the debug console.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::settings::LogLevel;

/// Default maximum retained log lines.
pub const LOG_RING_CAPACITY: usize = 500;

/// One captured log line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogEntry {
    pub timestamp_ms: u64,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}

/// Returns whether `level` passes a minimum-level filter.
///
/// A filter of `Info` accepts error, warn, and info events and rejects debug
/// and trace events.
#[must_use]
pub fn allows_level(filter: LogLevel, level: LogLevel) -> bool {
    level <= filter
}

/// Fixed-capacity FIFO log buffer.
#[derive(Debug, Clone)]
pub struct LogRing {
    capacity: usize,
    entries: VecDeque<LogEntry>,
}

impl Default for LogRing {
    fn default() -> Self {
        Self::new()
    }
}

impl LogRing {
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(LOG_RING_CAPACITY)
    }

    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            capacity,
            entries: VecDeque::with_capacity(capacity),
        }
    }

    /// Appends a line, evicting the oldest when full.
    pub fn push(&mut self, entry: LogEntry) {
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Discards retained lines without disabling future captures.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> impl Iterator<Item = &LogEntry> {
        self.entries.iter()
    }

    /// Retained entries passing a minimum-level filter, newest last.
    pub fn filtered(&self, filter: LogLevel) -> Vec<LogEntry> {
        self.entries
            .iter()
            .filter(|entry| allows_level(filter, entry.level))
            .cloned()
            .collect()
    }
}
