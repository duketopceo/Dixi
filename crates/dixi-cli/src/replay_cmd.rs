//! Deterministic bundle replay for `dixi replay`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use dixi_core::scene::{CursorState, Scene, SceneFrame};
use dixi_core::scenes::{DrawScene, ShapesScene};
use dixi_vision::{BundleKind, FrameTrackingReplay, LandmarkReplay, Runtime, load_bundle};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplaySummary {
    pub bundle: String,
    pub kind: String,
    pub frames: usize,
    pub duration_ms: u64,
    pub scene: String,
    pub strokes: Option<usize>,
    pub shapes: Option<usize>,
    pub hands_detected: Option<usize>,
    pub provider: Option<String>,
    pub elapsed_ms: f64,
}

pub fn replay_bundle(
    bundle: &Path,
    scene: &str,
    settings: &dixi_core::settings::Settings,
) -> Result<ReplaySummary, String> {
    let (manifest, _) = load_bundle(bundle).map_err(|err| err.to_string())?;
    match manifest.kind {
        BundleKind::Landmarks => replay_landmarks(bundle, scene),
        BundleKind::Frames => replay_frames(bundle, settings, &manifest.settings.face_tracking),
    }
}

fn replay_landmarks(bundle: &Path, scene_name: &str) -> Result<ReplaySummary, String> {
    let started = Instant::now();
    let mut replay = LandmarkReplay::open(bundle).map_err(|err| err.to_string())?;
    let mut draw = DrawScene::new();
    let mut shapes = ShapesScene::new();
    let mut frames = 0usize;
    let mut duration_ms = 0u64;
    let mut previous: Option<u64> = None;
    let mut final_strokes = 0usize;
    let mut final_shapes = 0usize;
    while let Some(recorded) = replay.next_frame().map_err(|err| err.to_string())? {
        let dt = previous.map_or(0.0, |last| {
            recorded.timestamp_ms.saturating_sub(last) as f64 / 1000.0
        });
        previous = Some(recorded.timestamp_ms);
        duration_ms = recorded.timestamp_ms;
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
        if scene_name == "shapes" {
            let model = shapes.reduce(&frame);
            final_shapes = model.shapes.len();
        } else {
            let model = draw.reduce(&frame);
            final_strokes = model.strokes.len();
        }
        frames += 1;
    }
    Ok(ReplaySummary {
        bundle: bundle.display().to_string(),
        kind: "landmarks".into(),
        frames,
        duration_ms,
        scene: if scene_name == "shapes" {
            "shapes"
        } else {
            "draw"
        }
        .into(),
        strokes: (scene_name != "shapes").then_some(final_strokes),
        shapes: (scene_name == "shapes").then_some(final_shapes),
        hands_detected: None,
        provider: None,
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

fn replay_frames(
    bundle: &Path,
    settings: &dixi_core::settings::Settings,
    face_tracking: &bool,
) -> Result<ReplaySummary, String> {
    let started = Instant::now();
    let runtime = Runtime::new(settings.execution_provider).map_err(|err| err.to_string())?;
    let provider = runtime.provider().as_str().to_owned();
    let mut replay = FrameTrackingReplay::new(bundle, &runtime, *face_tracking)
        .map_err(|err| err.to_string())?;
    let mut frames = 0usize;
    let mut duration_ms = 0u64;
    let mut hands_detected = 0usize;
    while let Some(tracked) = replay.next_tracking().map_err(|err| err.to_string())? {
        frames += 1;
        duration_ms = tracked.timestamp_ms;
        hands_detected += tracked.hands.len();
    }
    Ok(ReplaySummary {
        bundle: bundle.display().to_string(),
        kind: "frames".into(),
        frames,
        duration_ms,
        scene: "tracking".into(),
        strokes: None,
        shapes: None,
        hands_detected: Some(hands_detected),
        provider: Some(provider),
        elapsed_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

pub fn render_replay(summary: &ReplaySummary, json: bool) -> String {
    if json {
        return serde_json::to_string_pretty(summary).unwrap_or_else(|_| "{}".into());
    }
    let mode = match (&summary.strokes, &summary.shapes) {
        (Some(strokes), _) => format!("strokes={strokes}"),
        (_, Some(shapes)) => format!("shapes={shapes}"),
        _ => summary.hands_detected.map_or_else(
            || "tracking".into(),
            |hands| format!("hands_detected={hands}"),
        ),
    };
    format!(
        "replayed {} {} frame(s) over {} ms ({mode}) in {:.1} ms",
        summary.kind, summary.frames, summary.duration_ms, summary.elapsed_ms
    )
}

pub fn canonical_bundle_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
