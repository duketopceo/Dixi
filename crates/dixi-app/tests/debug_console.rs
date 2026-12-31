use dixi_app::debug::{DebugConsole, console_lines, metrics_lines};
use dixi_app::overlays::{connection_segments, grid_lines, scaled};
use dixi_core::landmarks::Landmark;
use dixi_core::logbuf::{LogEntry, LogRing};
use dixi_core::metrics::{FrameMetric, MetricsRecorder};
use dixi_core::settings::LogLevel;

fn entry(level: LogLevel, message: &str) -> LogEntry {
    LogEntry {
        timestamp_ms: 10,
        level,
        target: "test".into(),
        message: message.into(),
    }
}

#[test]
fn console_filters_by_level_and_keeps_newest_lines() {
    let mut ring = LogRing::new();
    ring.push(entry(LogLevel::Error, "failure"));
    ring.push(entry(LogLevel::Warn, "warning"));
    ring.push(entry(LogLevel::Info, "info"));
    ring.push(entry(LogLevel::Debug, "detail"));
    let lines = console_lines(&ring, LogLevel::Warn, 500);
    assert_eq!(lines.len(), 2);
    assert!(lines[0].contains("failure"));
    assert!(lines[1].contains("warning"));
    ring.clear();
    assert!(console_lines(&ring, LogLevel::Trace, 500).is_empty());
    ring.push(entry(LogLevel::Info, "after clear"));
    assert_eq!(console_lines(&ring, LogLevel::Debug, 500).len(), 1);
}

#[test]
fn debug_console_reports_empty_source_and_sample_metrics() {
    let metrics = MetricsRecorder::new();
    let lines = metrics_lines(&metrics);
    assert!(lines.iter().any(|line| line.contains("no source")));
    let logs = LogRing::new();
    let console = DebugConsole::build(&metrics, &logs, LogLevel::Info, 500);
    assert!(
        console
            .metrics
            .iter()
            .any(|line| line.contains("no source"))
    );
    let mut metrics = MetricsRecorder::new();
    for index in 0..4u64 {
        metrics.push(FrameMetric {
            sequence: index,
            capture_ms: 2,
            inference_ms: 8.0 + index as f64,
            pipeline_ms: 12.0,
            end_to_end_ms: 14.0,
            fps: 30.0,
            dropped: 1,
            provider: "cpu".into(),
        });
    }
    let lines = metrics_lines(&metrics);
    assert!(lines.iter().any(|line| line.contains("p50")));
    assert!(lines.iter().any(|line| line.contains("provider cpu")));
}

#[test]
fn overlay_geometry_scales_landmarks_and_builds_grid_and_connections() {
    let landmarks = vec![
        Landmark {
            x: 0.5,
            y: 0.25,
            z: 0.0
        };
        21
    ];
    let points = scaled(&landmarks, 1000.0, 500.0);
    assert_eq!(points[0], [500.0, 125.0]);
    assert_eq!(connection_segments(&points).len(), 21);
    assert_eq!(grid_lines(4, 1000.0, 500.0).len(), 6);
}
