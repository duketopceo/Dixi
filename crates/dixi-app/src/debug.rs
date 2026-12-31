//! Debug console projection from the metrics ring and log ring.

use dixi_core::logbuf::{LogEntry, LogRing};
use dixi_core::metrics::MetricsRecorder;
use dixi_core::settings::LogLevel;

/// Minimum log level visible in the console.
pub const DEFAULT_LOG_FILTER: LogLevel = LogLevel::Info;

/// Formats one log line for the debug console or CLI tail.
#[must_use]
pub fn format_log_line(entry: &LogEntry) -> String {
    format!(
        "{:>8}ms  {:<5}  {}  {}",
        entry.timestamp_ms,
        entry.level.as_str(),
        entry.target,
        entry.message
    )
}

/// Returns up to 500 newest log lines matching the filter, oldest first.
#[must_use]
pub fn console_lines(ring: &LogRing, filter: LogLevel, limit: usize) -> Vec<String> {
    let entries = ring.filtered(filter);
    let start = entries.len().saturating_sub(limit);
    entries[start..].iter().map(format_log_line).collect()
}

/// Structured metrics line for the debug console.
#[must_use]
pub fn metrics_lines(metrics: &MetricsRecorder) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!("window {} frames  capacity 600", metrics.len()));
    if metrics.is_empty() {
        lines.push("latency p50 --  p95 --".into());
    } else {
        let percentiles = metrics.percentiles();
        lines.push(format!(
            "latency p50 {:.1} ms  p95 {:.1} ms",
            percentiles.p50_ms, percentiles.p95_ms
        ));
    }
    if let Some(last) = metrics.last() {
        lines.push(format!(
            "fps {:.1}  inference {:.1} ms  dropped {}  provider {}",
            last.fps, last.inference_ms, last.dropped, last.provider
        ));
    } else {
        lines.push("no source".into());
    }
    lines
}

/// Debug console view model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebugConsole {
    pub metrics: Vec<String>,
    pub logs: Vec<String>,
    pub log_filter: LogLevel,
    pub log_lines: usize,
}

impl DebugConsole {
    #[must_use]
    pub fn build(
        metrics: &MetricsRecorder,
        logs: &LogRing,
        filter: LogLevel,
        log_lines: usize,
    ) -> Self {
        Self {
            metrics: metrics_lines(metrics),
            logs: console_lines(logs, filter, log_lines),
            log_filter: filter,
            log_lines,
        }
    }
}
