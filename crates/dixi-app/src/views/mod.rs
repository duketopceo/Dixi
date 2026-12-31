//! Rune views for the control sidebar and projection overlay.

pub mod control;
pub mod dock;
pub mod launcher;
pub mod overlays;
pub mod projection;
pub mod wizard;

use crate::app::Engine;
use crate::state::{AppStatus, DebugOverlays, SceneId};
use dixi_core::scene::{FaceState, Hand};
use dixi_core::scenes::draw::DrawModel;
use dixi_core::scenes::shapes::ShapesModel;

/// Owned projection state sampled while holding the engine lock.
#[derive(Debug, Clone)]
pub struct ProjectionSnapshot {
    pub status: AppStatus,
    pub scene: SceneId,
    pub launcher_open: bool,
    pub calibrating: bool,
    pub dock_visible: bool,
    pub hud_visible: bool,
    pub debug_console: bool,
    pub overlays: DebugOverlays,
    pub draw_model: DrawModel,
    pub shapes_model: ShapesModel,
    pub cursors: Vec<dixi_core::scene::CursorState>,
    pub hands: Vec<Vec<dixi_core::landmarks::Landmark>>,
    pub hand_ids: Vec<Hand>,
    pub face: Option<FaceState>,
    pub fps: f64,
    pub inference_ms: f64,
    pub p95_ms: f64,
    pub dropped: u64,
    pub provider: String,
    pub error: Option<String>,
    pub calibration_target: Option<[f64; 2]>,
    pub calibration_progress: f64,
    pub calibration_completed: usize,
    pub calibration_flash: f32,
    pub logs: Vec<String>,
    pub metrics_lines: Vec<String>,
}

/// Captures the subsampled projection snapshot from the engine.
#[must_use]
pub fn snapshot(engine: &Engine) -> ProjectionSnapshot {
    let state = &engine.state;
    let (fps, p50, p95, dropped) = summary(state);
    let now = engine.now_ms;
    ProjectionSnapshot {
        status: state.status.clone(),
        scene: state.scene,
        launcher_open: state.launcher_open,
        calibrating: state.calibrating,
        dock_visible: state.dock_visible,
        hud_visible: state.hud_visible,
        debug_console: state.debug_console,
        overlays: state.overlays,
        draw_model: state.draw_model.clone(),
        shapes_model: state.shapes_model.clone(),
        cursors: state.cursors.clone(),
        hands: state.hand_landmarks.clone(),
        hand_ids: state.cursors.iter().map(|cursor| cursor.hand).collect(),
        face: state.face.clone(),
        fps,
        inference_ms: p50,
        p95_ms: p95,
        dropped,
        provider: state.provider.as_str().to_string(),
        error: state.error.clone(),
        calibration_target: engine.calibration.target(),
        calibration_progress: engine.calibration.progress(),
        calibration_completed: engine.calibration.completed_corners(),
        calibration_flash: engine.calibration.success_alpha(now),
        logs: crate::debug::console_lines(&state.logs, dixi_core::settings::LogLevel::Debug, 14),
        metrics_lines: crate::debug::metrics_lines(&state.metrics),
    }
}

/// Linear RGBA color helper.
#[must_use]
pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> rune::Color {
    rune::Color { r, g, b, a }
}

/// Brand colors shared across views.
pub const BG: rune::Color = rune::Color {
    r: 0.025,
    g: 0.035,
    b: 0.055,
    a: 1.0,
};
pub const PANEL: rune::Color = rune::Color {
    r: 0.07,
    g: 0.09,
    b: 0.13,
    a: 1.0,
};
pub const BORDER: rune::Color = rune::Color {
    r: 0.2,
    g: 0.26,
    b: 0.34,
    a: 1.0,
};
pub const TEXT: rune::Color = rune::Color {
    r: 0.9,
    g: 0.94,
    b: 0.98,
    a: 1.0,
};
pub const MUTED: rune::Color = rune::Color {
    r: 0.55,
    g: 0.62,
    b: 0.72,
    a: 1.0,
};
pub const CYAN: rune::Color = rune::Color {
    r: 0.0,
    g: 0.72,
    b: 0.9,
    a: 1.0,
};
pub const PINK: rune::Color = rune::Color {
    r: 1.0,
    g: 0.0,
    b: 0.43,
    a: 1.0,
};
pub const GREEN: rune::Color = rune::Color {
    r: 0.0,
    g: 0.8,
    b: 0.5,
    a: 1.0,
};
pub const AMBER: rune::Color = rune::Color {
    r: 1.0,
    g: 0.7,
    b: 0.2,
    a: 1.0,
};

/// Body text style.
#[must_use]
pub fn body() -> rune::TextStyle {
    rune::TextStyle::new(13.0, 450.0)
}

/// Heading text style.
#[must_use]
pub fn heading() -> rune::TextStyle {
    rune::TextStyle::new(17.0, 650.0)
}

/// Monospace caption style.
#[must_use]
pub fn mono() -> rune::TextStyle {
    rune::TextStyle::new(11.0, 500.0)
}

/// Converts an RGB byte triple into a Rune color.
#[must_use]
pub fn rgb(color: dixi_core::scenes::draw::Rgb8) -> rune::Color {
    rgba(
        f32::from(color.r) / 255.0,
        f32::from(color.g) / 255.0,
        f32::from(color.b) / 255.0,
        1.0,
    )
}

/// Formats a normalized point as canvas coordinates.
#[must_use]
pub fn point_on_canvas(point: [f64; 2], width: f32, height: f32) -> [f32; 2] {
    [(point[0] as f32 * width), (point[1] as f32 * height)]
}

/// Returns fps, p50, p95, and dropped counts from the metrics ring.
#[must_use]
pub fn summary(state: &crate::state::AppState) -> (f64, f64, f64, u64) {
    let percentiles = state.metrics.percentiles();
    let last = state.metrics.last();
    (
        last.map_or(0.0, |sample| sample.fps),
        percentiles.p50_ms,
        percentiles.p95_ms,
        last.map_or(0, |sample| sample.dropped),
    )
}
