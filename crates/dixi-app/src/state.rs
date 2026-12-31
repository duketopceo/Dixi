//! Pure application state shared by the Rune views and the tests.

use dixi_core::landmarks::Landmark;
use dixi_core::logbuf::LogRing;
use dixi_core::metrics::{FrameMetric, MetricsRecorder};
use dixi_core::scene::{CursorState, FaceState, Scene, SceneFrame};
use dixi_core::scenes::draw::{DrawModel, DrawScene};
use dixi_core::scenes::shapes::{ShapesModel, ShapesScene};
use dixi_core::settings::ExecutionProvider;
use dixi_core::settings::LogLevel;
use serde::{Deserialize, Serialize};

/// Runtime status shown in the HUD and launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppStatus {
    Idle,
    Starting,
    Ready,
    Running,
    Error(String),
}

impl AppStatus {
    #[must_use]
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Error(_) => "error",
        }
    }
}

/// Built-in gesture scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SceneId {
    Shapes,
    Draw,
}

impl SceneId {
    pub const ALL: [SceneId; 2] = [SceneId::Shapes, SceneId::Draw];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Shapes => "Shapes",
            Self::Draw => "Draw",
        }
    }

    #[must_use]
    pub fn description(self) -> &'static str {
        match self {
            Self::Shapes => "Pinch to grab. Two hands to scale.",
            Self::Draw => "Pinch = pen down. Fist = clear.",
        }
    }
}

/// Debug overlay switches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DebugOverlays {
    pub landmarks: bool,
    pub connections: bool,
    pub face_mesh: bool,
    pub face_box: bool,
    pub face_keypoints: bool,
    pub calibration_markers: bool,
    pub homography_grid: bool,
}

/// Status, scenes, overlays, and metrics for one session.
pub struct AppState {
    pub status: AppStatus,
    pub scene: SceneId,
    pub launcher_open: bool,
    pub calibrating: bool,
    pub dock_visible: bool,
    pub hud_visible: bool,
    pub debug_console: bool,
    pub face_tracking: bool,
    pub face_overlay: bool,
    pub overlays: DebugOverlays,
    pub draw: DrawScene,
    pub shapes: ShapesScene,
    pub draw_model: DrawModel,
    pub shapes_model: ShapesModel,
    pub cursors: Vec<CursorState>,
    pub face: Option<FaceState>,
    pub hand_landmarks: Vec<Vec<Landmark>>,
    pub metrics: MetricsRecorder,
    pub logs: LogRing,
    pub provider: ExecutionProvider,
    pub now_ms: u64,
    pub degraded_next_frame: bool,
    pub error: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        let mut shapes = ShapesScene::new();
        let mut draw = DrawScene::new();
        let shapes_model = shapes.reduce(&SceneFrame {
            cursors: &[],
            face: None,
            dt_secs: 0.0,
        });
        let draw_model = draw.reduce(&SceneFrame {
            cursors: &[],
            face: None,
            dt_secs: 0.0,
        });
        let logs = LogRing::new();
        let mut state = Self {
            status: AppStatus::Idle,
            scene: SceneId::Shapes,
            launcher_open: true,
            calibrating: false,
            dock_visible: true,
            hud_visible: true,
            debug_console: false,
            face_tracking: true,
            face_overlay: false,
            overlays: DebugOverlays::default(),
            draw,
            shapes,
            draw_model,
            shapes_model,
            cursors: Vec::new(),
            face: None,
            hand_landmarks: Vec::new(),
            metrics: MetricsRecorder::new(),
            logs,
            provider: ExecutionProvider::Auto,
            now_ms: 0,
            degraded_next_frame: false,
            error: None,
        };
        state.sync_chrome();
        state
    }
}

impl AppState {
    /// Enters the starting state and logs the transition.
    pub fn begin_start(&mut self) {
        self.status = AppStatus::Starting;
        self.error = None;
        self.log(LogLevel::Info, "app", "starting tracking runtime");
        self.sync_chrome();
    }

    /// Models and capture are ready. Scenes remain gated until Running.
    pub fn set_ready(&mut self) {
        self.status = AppStatus::Ready;
        self.log(LogLevel::Info, "app", "runtime ready");
        self.sync_chrome();
    }

    /// First tracking frame accepted; unlocks scenes and closing the launcher.
    pub fn set_running(&mut self) {
        self.status = AppStatus::Running;
        self.log(LogLevel::Info, "app", "tracking running");
        self.sync_chrome();
    }

    /// Enters the error state with a human-readable message.
    pub fn set_error(&mut self, message: impl Into<String>) {
        let message = message.into();
        self.status = AppStatus::Error(message.clone());
        self.error = Some(message.clone());
        self.log(LogLevel::Error, "app", format!("runtime error: {message}"));
        self.sync_chrome();
    }

    /// Scene selection is ignored until tracking is running.
    pub fn select_scene(&mut self, scene: SceneId) {
        if !self.status.is_running() {
            return;
        }
        self.scene = scene;
        self.log(
            LogLevel::Info,
            "scene",
            format!("selected {}", scene.label()),
        );
    }

    /// Opens or closes the launcher. Esc closes it.
    pub fn set_launcher_open(&mut self, open: bool) {
        self.launcher_open = open && self.status.is_running();
        self.sync_chrome();
    }

    /// Opens the launcher from a shortcut even before running to show readiness.
    pub fn toggle_launcher(&mut self) {
        self.launcher_open = !self.launcher_open;
        self.sync_chrome();
    }

    /// Starts calibration; the dock and launcher hide while calibrating.
    pub fn begin_calibration(&mut self) {
        self.calibrating = true;
        self.launcher_open = false;
        self.sync_chrome();
    }

    /// Ends calibration and restores chrome.
    pub fn end_calibration(&mut self) {
        self.calibrating = false;
        self.sync_chrome();
    }

    /// Applies Esc in priority order: calibration, debug console, launcher.
    pub fn handle_escape(&mut self) -> bool {
        if self.calibrating {
            self.end_calibration();
            true
        } else if self.debug_console {
            self.debug_console = false;
            true
        } else if self.launcher_open {
            self.launcher_open = false;
            true
        } else {
            false
        }
    }

    /// Applies a single-character shortcut to UI state. Returns true when handled.
    pub fn handle_shortcut_char(&mut self, ch: char) -> bool {
        match ch.to_ascii_lowercase() {
            '1' => {
                self.select_scene(SceneId::Shapes);
                true
            }
            '2' => {
                self.select_scene(SceneId::Draw);
                true
            }
            'm' => {
                self.toggle_launcher();
                true
            }
            'd' => {
                self.debug_console = !self.debug_console;
                true
            }
            'f' => {
                self.face_overlay = !self.face_overlay;
                true
            }
            'g' => {
                self.overlays.homography_grid = !self.overlays.homography_grid;
                true
            }
            'l' => {
                self.overlays.landmarks = !self.overlays.landmarks;
                true
            }
            'c' => {
                self.overlays.connections = !self.overlays.connections;
                true
            }
            'b' => {
                self.overlays.face_box = !self.overlays.face_box;
                true
            }
            'k' => {
                self.overlays.face_keypoints = !self.overlays.face_keypoints;
                true
            }
            'v' => {
                self.overlays.face_mesh = !self.overlays.face_mesh;
                true
            }
            _ => false,
        }
    }

    /// Recomputes visibility rules shared by all views.
    pub fn sync_chrome(&mut self) {
        self.dock_visible = !self.launcher_open && !self.calibrating;
        self.hud_visible = !self.calibrating;
    }

    /// Applies recorded tracking for one frame.
    pub fn apply_frame(
        &mut self,
        timestamp_ms: u64,
        dt_secs: f64,
        cursors: Vec<CursorState>,
        face: Option<FaceState>,
    ) {
        self.now_ms = timestamp_ms;
        self.cursors = cursors;
        self.face = face.clone();
        let frame = SceneFrame {
            cursors: &self.cursors,
            face: self.face.as_ref(),
            dt_secs,
        };
        self.draw_model = self.draw.reduce(&frame);
        self.shapes_model = self.shapes.reduce(&frame);
        let _ = timestamp_ms;
    }

    /// Records one processed frame into the metrics window.
    pub fn record_metric(&mut self, mut metric: FrameMetric) {
        if self.degraded_next_frame {
            metric.provider = format!("{}+hand_only", metric.provider);
        }
        self.metrics.push(metric);
    }

    /// Appends a log line to the in-memory ring.
    pub fn log(&mut self, level: LogLevel, target: &str, message: impl Into<String>) {
        self.logs.push(dixi_core::logbuf::LogEntry {
            timestamp_ms: self.now_ms,
            level,
            target: target.into(),
            message: message.into(),
        });
    }

    /// Telemetry summary shown in the HUD.
    #[must_use]
    pub fn hud_summary(&self) -> String {
        let Some(last) = self.metrics.last() else {
            return "no frames yet".into();
        };
        let warn = if last.inference_ms > 25.0 {
            " slow"
        } else {
            ""
        };
        format!(
            "{:.0} fps  {:.1} ms{}{}",
            last.fps,
            last.inference_ms,
            warn,
            if last.dropped > 0 {
                format!("  {} dropped", last.dropped)
            } else {
                String::new()
            }
        )
    }
}
