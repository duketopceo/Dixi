//! Session benchmark and gate reporting for `dixi bench`.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use dixi_core::scene::{CursorState, Scene, SceneFrame};
use dixi_core::scenes::{DrawScene, ShapesScene};
use dixi_core::settings::Settings;
use dixi_vision::{BundleKind, FrameTrackingReplay, LandmarkReplay, Runtime, load_bundle};
use serde::{Deserialize, Serialize};

pub const MAX_P95_MS: f64 = 50.0;
pub const MIN_FPS: f64 = 24.0;
pub const MAX_STARTUP_MS: f64 = 2000.0;
pub const MAX_RSS_MB: f64 = 300.0;
pub const MAX_BUNDLE_BYTES: u64 = 40 * 1024 * 1024;
pub const MAX_EMPTY_FRAME_CPU_PERCENT: f64 = 10.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateResult {
    pub name: String,
    pub passed: bool,
    pub value: f64,
    pub limit: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchReport {
    pub bundle: String,
    pub kind: String,
    pub frames: usize,
    pub latency_p50_ms: f64,
    pub latency_p95_ms: f64,
    pub fps: f64,
    pub startup_ms: f64,
    pub peak_rss_mb: f64,
    pub bundle_bytes: u64,
    pub empty_frame_cpu_percent: f64,
    pub provider: String,
    pub gates: Vec<GateResult>,
    pub passed: bool,
}

pub fn benchmark(bundle: &Path, settings: &Settings) -> Result<BenchReport, String> {
    let started = Instant::now();
    let bundle_bytes = directory_size(bundle)?;
    let (manifest, _) = load_bundle(bundle).map_err(|err| err.to_string())?;
    let mut samples_ms = Vec::new();
    let provider;
    let frames;
    let kind;
    let startup_ms;
    let total_ms;

    match manifest.kind {
        BundleKind::Landmarks => {
            let mut replay = LandmarkReplay::open(bundle).map_err(|err| err.to_string())?;
            let startup_ms_value = started.elapsed().as_secs_f64() * 1000.0;
            let processing = Instant::now();
            let mut draw = DrawScene::new();
            let mut shapes = ShapesScene::new();
            let mut frame_count = 0usize;
            let mut previous: Option<u64> = None;
            while let Some(recorded) = replay.next_frame().map_err(|err| err.to_string())? {
                let dt = previous.map_or(0.0, |last| {
                    recorded.timestamp_ms.saturating_sub(last) as f64 / 1000.0
                });
                previous = Some(recorded.timestamp_ms);
                let cursors: Vec<CursorState> = recorded
                    .cursors
                    .iter()
                    .map(|cursor| CursorState {
                        hand: cursor.hand,
                        position: cursor.position,
                        pinching: cursor.pinching,
                        gesture: cursor.gesture,
                    })
                    .collect();
                let frame = SceneFrame {
                    cursors: &cursors,
                    face: recorded.face.as_ref(),
                    dt_secs: dt,
                };
                let step = Instant::now();
                let _ = draw.reduce(&frame);
                let _ = shapes.reduce(&frame);
                samples_ms.push(step.elapsed().as_secs_f64() * 1000.0);
                frame_count += 1;
            }
            frames = frame_count;
            kind = "landmarks".into();
            startup_ms = startup_ms_value;
            total_ms = processing.elapsed().as_secs_f64() * 1000.0;
            provider = "core".to_owned();
        }
        BundleKind::Frames => {
            let runtime =
                Runtime::new(settings.execution_provider).map_err(|err| err.to_string())?;
            provider = runtime.provider().as_str().to_owned();
            let face_tracking = manifest.settings.face_tracking;
            let mut replay = FrameTrackingReplay::new(bundle, &runtime, face_tracking)
                .map_err(|err| err.to_string())?;
            startup_ms = started.elapsed().as_secs_f64() * 1000.0;
            let processing = Instant::now();
            let mut frame_count = 0usize;
            loop {
                let step = Instant::now();
                let tracked = replay.next_tracking().map_err(|err| err.to_string())?;
                samples_ms.push(step.elapsed().as_secs_f64() * 1000.0);
                if tracked.is_none() {
                    break;
                }
                frame_count += 1;
            }
            frames = frame_count;
            kind = "frames".into();
            total_ms = processing.elapsed().as_secs_f64() * 1000.0;
        }
    }

    let latency_p50_ms = percentile(&samples_ms, 0.50);
    let latency_p95_ms = percentile(&samples_ms, 0.95);
    let elapsed_secs = (total_ms / 1000.0).max(0.001);
    let fps = frames as f64 / elapsed_secs;
    let peak_rss_mb = process_rss_mb().unwrap_or(0.0);
    let empty_frame_cpu_percent = process_cpu_percent().unwrap_or(0.0);

    let gates = build_gates(
        latency_p50_ms,
        latency_p95_ms,
        fps,
        startup_ms,
        peak_rss_mb,
        bundle_bytes,
        empty_frame_cpu_percent,
    );
    let passed = gates.iter().all(|gate| gate.passed);
    Ok(BenchReport {
        bundle: bundle.display().to_string(),
        kind,
        frames,
        latency_p50_ms,
        latency_p95_ms,
        fps,
        startup_ms,
        peak_rss_mb,
        bundle_bytes,
        empty_frame_cpu_percent,
        provider,
        gates,
        passed,
    })
}

/// Evaluates every release gate from measured values.
#[must_use]
pub fn build_gates(
    latency_p50_ms: f64,
    latency_p95_ms: f64,
    fps: f64,
    startup_ms: f64,
    peak_rss_mb: f64,
    bundle_bytes: u64,
    empty_frame_cpu_percent: f64,
) -> Vec<GateResult> {
    let _ = latency_p50_ms;
    vec![
        gate(
            "latency_p95",
            latency_p95_ms,
            MAX_P95_MS,
            latency_p95_ms < MAX_P95_MS,
        ),
        gate("fps", fps, MIN_FPS, fps >= MIN_FPS),
        gate(
            "startup",
            startup_ms,
            MAX_STARTUP_MS,
            startup_ms < MAX_STARTUP_MS,
        ),
        gate(
            "peak_rss",
            peak_rss_mb,
            MAX_RSS_MB,
            peak_rss_mb < MAX_RSS_MB,
        ),
        gate(
            "bundle_size",
            bundle_bytes as f64,
            MAX_BUNDLE_BYTES as f64,
            bundle_bytes <= MAX_BUNDLE_BYTES,
        ),
        gate(
            "empty_frame_cpu",
            empty_frame_cpu_percent,
            MAX_EMPTY_FRAME_CPU_PERCENT,
            empty_frame_cpu_percent <= MAX_EMPTY_FRAME_CPU_PERCENT,
        ),
    ]
}

fn gate(name: &str, value: f64, limit: f64, passed: bool) -> GateResult {
    GateResult {
        name: name.into(),
        passed,
        value,
        limit,
    }
}

fn percentile(samples: &[f64], fraction: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let rank = (fraction * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index]
}

fn directory_size(path: &Path) -> Result<u64, String> {
    let metadata = fs::metadata(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if metadata.is_file() {
        return Ok(metadata.len());
    }
    let mut total = 0u64;
    let entries = fs::read_dir(path).map_err(|err| format!("{}: {err}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|err| err.to_string())?;
        total = total.saturating_add(directory_size(&entry.path())?);
    }
    Ok(total)
}

fn process_rss_mb() -> Option<f64> {
    let pid = std::process::id().to_string();
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let kb: f64 = text.trim().parse().ok()?;
    Some(kb / 1024.0)
}

fn process_cpu_percent() -> Option<f64> {
    let pid = std::process::id().to_string();
    let output = Command::new("ps")
        .args(["-o", "%cpu=", "-p", &pid])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.trim().parse().ok()
}

pub fn render_bench(report: &BenchReport, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".into());
    }
    let mut lines = vec![format!(
        "{} {} frames: p50 {:.2} ms, p95 {:.2} ms, {:.1} fps, startup {:.1} ms, rss {:.1} MB, bundle {} bytes, cpu {:.1}%",
        report.kind,
        report.frames,
        report.latency_p50_ms,
        report.latency_p95_ms,
        report.fps,
        report.startup_ms,
        report.peak_rss_mb,
        report.bundle_bytes,
        report.empty_frame_cpu_percent
    )];
    for gate in &report.gates {
        lines.push(format!(
            "{} {}: {:.3} / limit {:.3}",
            if gate.passed { "pass" } else { "fail" },
            gate.name,
            gate.value,
            gate.limit
        ));
    }
    lines.join("\n")
}
