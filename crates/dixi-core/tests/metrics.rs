use dixi_core::logbuf::{LogEntry, LogRing, allows_level};
use dixi_core::metrics::{FrameMetric, MetricsRecorder};
use dixi_core::settings::LogLevel;

fn sample(sequence: u64, capture_ms: u64, inference_ms: f64) -> FrameMetric {
    FrameMetric {
        sequence,
        capture_ms,
        inference_ms,
        pipeline_ms: inference_ms + 1.0,
        end_to_end_ms: inference_ms + 2.0,
        fps: 0.0,
        dropped: 0,
        provider: "cpu".into(),
    }
}

#[test]
fn ring_evicts_oldest_at_capacity_plus_one() {
    let mut recorder = MetricsRecorder::new();
    for i in 1..=601 {
        recorder.push(sample(i, i, i as f64));
    }
    assert_eq!(recorder.len(), 600);
    assert_eq!(recorder.last().unwrap().sequence, 601);
    assert_eq!(recorder.iter().next().unwrap().sequence, 2);
}

#[test]
fn percentiles_use_nearest_rank() {
    let mut recorder = MetricsRecorder::new();
    for i in 1..=100 {
        recorder.push(sample(i, i, i as f64));
    }
    let p = recorder.percentiles();
    assert_eq!(p.p50_ms, 50.0);
    assert_eq!(p.p95_ms, 95.0);
}

#[test]
fn fps_uses_one_second_window() {
    let mut recorder = MetricsRecorder::new();
    for i in 0..30 {
        recorder.push(sample(i, i * 30, 1.0));
    }
    assert_eq!(recorder.last().unwrap().fps, 30.0);
    let mut second = MetricsRecorder::new();
    for i in 0..12 {
        second.push(sample(i, i * 70, 1.0));
    }
    assert_eq!(second.last().unwrap().fps, 12.0);
}

#[test]
fn log_ring_filters_and_clears_without_disabling_capture() {
    let mut ring = LogRing::new();
    for level in [
        LogLevel::Error,
        LogLevel::Warn,
        LogLevel::Info,
        LogLevel::Debug,
        LogLevel::Trace,
    ] {
        ring.push(LogEntry {
            timestamp_ms: 1,
            level,
            target: "test".into(),
            message: format!("{level:?}"),
        });
    }
    assert_eq!(ring.filtered(LogLevel::Info).len(), 3);
    assert!(allows_level(LogLevel::Info, LogLevel::Warn));
    assert!(!allows_level(LogLevel::Info, LogLevel::Debug));
    ring.clear();
    assert!(ring.is_empty());
    ring.push(LogEntry {
        timestamp_ms: 2,
        level: LogLevel::Info,
        target: "test".into(),
        message: "later".into(),
    });
    assert_eq!(ring.len(), 1);
}
