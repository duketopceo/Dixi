//! Native Rune window construction and shared window actions.

use std::sync::{Arc, Mutex, MutexGuard};

use dixi_core::gesture::Gesture;
use dixi_core::scene::{CursorState, Hand, Scene};
use dixi_core::settings::Settings;
use rune::Key;
use rune::{AppSpec, KeyEvent, RunOptions, Tx, WindowOptions, WindowSpec};

use crate::app::{Engine, seed_demo_state};
use crate::monitor::{
    CONTROL_HEIGHT, CONTROL_WIDTH, MonitorInfo, control_position, projection_placement,
};
use crate::state::SceneId;
use crate::views;

/// Which window is rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowView {
    Control,
    Projection,
}

/// State owned by each Rune window; the engine is shared by both windows.
#[derive(Clone)]
pub struct WindowState {
    shared: Arc<Mutex<Engine>>,
    pub view: WindowView,
    pub monitor: Option<MonitorInfo>,
    pub revision: u64,
}

impl WindowState {
    fn new(engine: Engine, view: WindowView, monitor: Option<MonitorInfo>) -> Self {
        Self {
            shared: Arc::new(Mutex::new(engine)),
            view,
            monitor,
            revision: 0,
        }
    }

    /// Locks the shared engine for reading or mutation.
    pub fn lock_engine(&self) -> Option<MutexGuard<'_, Engine>> {
        self.shared.lock().ok()
    }

    /// Applies a control-window action to the shared engine.
    pub fn apply_action(&mut self, action: ControlAction) {
        let Ok(mut engine) = self.shared.lock() else {
            return;
        };
        match action {
            ControlAction::StartCamera => {
                let camera = engine.settings.camera_id.clone();
                match engine.start_backend(camera, None, None) {
                    Ok(()) => {}
                    Err(err) => engine.state.set_error(err),
                }
            }
            ControlAction::StopCamera => engine.stop_backend(),
            ControlAction::CycleCamera => engine.cycle_camera(),
            ControlAction::SceneShapes => {
                engine.state.select_scene(SceneId::Shapes);
                if engine.state.status.is_running() {
                    engine.state.set_launcher_open(false);
                }
            }
            ControlAction::SceneDraw => {
                engine.state.select_scene(SceneId::Draw);
                if engine.state.status.is_running() {
                    engine.state.set_launcher_open(false);
                }
            }
            ControlAction::ToggleLauncher => engine.state.toggle_launcher(),
            ControlAction::ToggleDebug => {
                engine.state.debug_console = !engine.state.debug_console;
                engine.bump_external();
            }
            ControlAction::StartCalibration => engine.start_calibration(),
            ControlAction::CancelCalibration => engine.cancel_calibration(),
            ControlAction::ClearCalibration => engine.clear_calibration(),
            ControlAction::ToggleFaceOverlay => {
                engine.state.face_overlay = !engine.state.face_overlay;
                engine.bump_external();
            }
            ControlAction::ToggleLandmarks => {
                engine.state.overlays.landmarks = !engine.state.overlays.landmarks;
                engine.bump_external();
            }
            ControlAction::ToggleGrid => {
                engine.state.overlays.homography_grid = !engine.state.overlays.homography_grid;
                engine.bump_external();
            }
        }
        self.revision = engine.revision();
    }

    fn handle_key(&mut self, event: &KeyEvent) -> bool {
        if let Key::Escape = event.key {
            if let Ok(mut engine) = self.shared.lock() {
                let handled = engine.handle_escape();
                self.revision = engine.revision();
                return handled;
            }
            return false;
        }
        let Key::Text(text) = &event.key else {
            return false;
        };
        let mut chars = text.chars();
        let Some(ch) = chars.next() else {
            return false;
        };
        if chars.next().is_some() {
            return false;
        }
        if self.view == WindowView::Projection {
            let lower = ch.to_ascii_lowercase();
            if !matches!(lower, 'd' | 'm') {
                return false;
            }
        }
        let Ok(mut engine) = self.shared.lock() else {
            return false;
        };
        let handled = engine.handle_shortcut(ch);
        self.revision = engine.revision();
        handled
    }

    fn poll(&mut self, dt: f64) -> bool {
        let Ok(mut engine) = self.shared.lock() else {
            return false;
        };
        let changed = engine.poll(dt);
        let now_revision = engine.revision();
        let changed = changed || now_revision != self.revision;
        self.revision = now_revision;
        changed
    }
}

/// Button actions available in the control sidebar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAction {
    StartCamera,
    StopCamera,
    CycleCamera,
    SceneShapes,
    SceneDraw,
    ToggleLauncher,
    ToggleDebug,
    StartCalibration,
    CancelCalibration,
    ClearCalibration,
    ToggleFaceOverlay,
    ToggleLandmarks,
    ToggleGrid,
}

fn demo_engine(root: &str) -> Engine {
    let mut engine = Engine::new(Settings::default(), std::env::temp_dir().join(root));
    seed_demo_state(&mut engine);
    engine
}

fn demo_control() -> WindowState {
    WindowState::new(demo_engine("dixi-snap-control"), WindowView::Control, None)
}

fn demo_projection() -> WindowState {
    WindowState::new(
        demo_engine("dixi-snap-projection"),
        WindowView::Projection,
        None,
    )
}

fn poll_control(state: &mut WindowState, dt: f64, _tx: &mut Tx) -> bool {
    state.poll(dt)
}

fn poll_projection(state: &mut WindowState, dt: f64, _tx: &mut Tx) -> bool {
    state.poll(dt)
}

fn key_control(state: &mut WindowState, event: &KeyEvent, _tx: &mut Tx) -> bool {
    state.handle_key(event)
}

fn key_projection(state: &mut WindowState, event: &KeyEvent, _tx: &mut Tx) -> bool {
    state.handle_key(event)
}

fn view_control(state: &WindowState, cx: &mut rune::Cx<WindowState>) -> rune::El {
    views::control::view(state, cx)
}

fn view_projection(state: &WindowState, cx: &mut rune::Cx<WindowState>) -> rune::El {
    views::projection::view(state, cx)
}

fn setup_demo(state: &mut WindowState, scene: &str) {
    let Ok(mut engine) = state.shared.lock() else {
        return;
    };
    seed_demo_state(&mut engine);
    engine.state.launcher_open = false;
    engine.state.sync_chrome();
    let now = 1000;
    let stroke = |points: &[(f64, f64)]| -> Vec<CursorState> {
        points
            .iter()
            .map(|&(x, y)| CursorState {
                hand: Hand::Right,
                position: [x, y],
                pinching: true,
                gesture: Gesture::Pinch,
            })
            .collect()
    };
    match scene {
        "launcher" => {
            engine.state.launcher_open = true;
            engine.state.sync_chrome();
        }
        "hud" | "draw" => {
            engine.state.select_scene(SceneId::Draw);
            engine.state.launcher_open = false;
            engine.state.sync_chrome();
            for (index, points) in [
                vec![(0.2, 0.6), (0.3, 0.45), (0.4, 0.5), (0.5, 0.35)],
                vec![(0.55, 0.4), (0.65, 0.55), (0.75, 0.45), (0.82, 0.6)],
            ]
            .iter()
            .enumerate()
            {
                for (step, cursor) in stroke(points).into_iter().enumerate() {
                    let mut cursor = cursor;
                    cursor.hand = if index == 0 { Hand::Left } else { Hand::Right };
                    engine.state.apply_frame(
                        now + (index * 10 + step) as u64 * 16,
                        0.016,
                        vec![cursor],
                        None,
                    );
                }
            }
            engine.state.draw_model = engine.state.draw.reduce(&dixi_core::scene::SceneFrame {
                cursors: &[],
                face: None,
                dt_secs: 0.016,
            });
        }
        "shapes" => {
            engine.state.select_scene(SceneId::Shapes);
            engine.state.launcher_open = false;
            engine
                .state
                .apply_frame(now, 0.016, stroke(&[(0.3, 0.4)]), None);
            engine.state.shapes_model = engine.state.shapes.reduce(&dixi_core::scene::SceneFrame {
                cursors: &[],
                face: None,
                dt_secs: 0.016,
            });
        }
        "debug" => {
            engine.now_ms = 1200;
            engine.state.now_ms = 1200;
            engine.state.debug_console = true;
            engine.state.scene = SceneId::Draw;
            engine.state.launcher_open = false;
            engine.state.log(
                dixi_core::settings::LogLevel::Info,
                "metrics",
                "p50 8.4 ms p95 11.2 ms",
            );
            engine.state.log(
                dixi_core::settings::LogLevel::Debug,
                "overlay",
                "grid enabled",
            );
            engine.state.sync_chrome();
        }
        scene if scene.starts_with("calibration") => {
            engine.start_calibration();
            let corners = scene.trim_start_matches("calibration_");
            let target = corners.parse::<usize>().unwrap_or(1).clamp(1, 4);
            let points = [[0.05, 0.05], [0.95, 0.05], [0.95, 0.95], [0.05, 0.95]];
            let mut time = 2000;
            for point in points.iter().take(target.saturating_sub(1)) {
                engine.calibration.poll_hands(time, Some(*point), None);
                engine
                    .calibration
                    .poll_hands(time + 800, Some(*point), None);
                time += 900;
            }
            if let Some(next) = engine.calibration.target() {
                engine.calibration.poll_hands(time, Some(next), None);
                engine.calibration.poll_hands(time + 400, Some(next), None);
                engine.now_ms = time + 400;
            }
        }
        _ => {}
    }
    state.revision = engine.revision();
}

macro_rules! scene_fn {
    ($name:ident, $scene:literal) => {
        fn $name(state: &mut WindowState) {
            setup_demo(state, $scene);
        }
    };
}

scene_fn!(scene_launcher, "launcher");
scene_fn!(scene_hud, "hud");
scene_fn!(scene_draw, "draw");
scene_fn!(scene_shapes, "shapes");
scene_fn!(scene_debug, "debug");
scene_fn!(scene_cal_1, "calibration_1");
scene_fn!(scene_cal_2, "calibration_2");
scene_fn!(scene_cal_3, "calibration_3");
scene_fn!(scene_cal_4, "calibration_4");

type SceneEntry = (&'static str, fn(&mut WindowState));

const SCENES: &[SceneEntry] = &[
    ("launcher", scene_launcher),
    ("hud", scene_hud),
    ("draw", scene_draw),
    ("shapes", scene_shapes),
    ("debug", scene_debug),
    ("calibration_1", scene_cal_1),
    ("calibration_2", scene_cal_2),
    ("calibration_3", scene_cal_3),
    ("calibration_4", scene_cal_4),
];

fn control_spec(state: WindowState, monitor_index: Option<usize>) -> WindowSpec<WindowState> {
    let spec = AppSpec {
        title: "Dixi Control".into(),
        size: (CONTROL_WIDTH, CONTROL_HEIGHT),
        min_size: Some((CONTROL_WIDTH, CONTROL_HEIGHT)),
        init: demo_control,
        view: view_control,
        scenes: SCENES,
        fonts: &[],
        families: ("Inter", "ui-monospace"),
        setup: None,
        poll: Some(poll_control),
        on_key: Some(key_control),
    };
    let mut options = WindowOptions::default().resizable(false);
    if let Some(monitor) = &state.monitor {
        options = options.position(control_position(monitor));
    }
    let _ = monitor_index;
    WindowSpec::new("control", spec)
        .state(state)
        .options(options)
}

fn projection_spec(
    state: WindowState,
    display: Option<&rune::Display>,
    monitor: Option<&MonitorInfo>,
) -> WindowSpec<WindowState> {
    let spec = AppSpec {
        title: "Dixi Projection".into(),
        size: (1280.0, 720.0),
        min_size: None,
        init: demo_projection,
        view: view_projection,
        scenes: SCENES,
        fonts: &[],
        families: ("Inter", "ui-monospace"),
        setup: None,
        poll: Some(poll_projection),
        on_key: Some(key_projection),
    };
    let options = if let Some(display) = display {
        WindowOptions::overlay(display)
    } else if let Some(monitor) = monitor {
        let placement = projection_placement(monitor);
        WindowOptions::default()
            .borderless(true)
            .always_on_top(true)
            .click_through(true)
            .transparent(true)
            .position(placement.position)
            .physical_size(placement.size)
    } else {
        WindowOptions::default()
    };
    WindowSpec::new("projection", spec)
        .state(state)
        .options(options)
}

/// Builds both windows sharing one engine.
pub fn build_windows(
    shared: &Arc<Mutex<Engine>>,
    selected: Option<&MonitorInfo>,
    display: Option<&rune::Display>,
) -> Vec<WindowSpec<WindowState>> {
    let control = WindowState {
        shared: Arc::clone(shared),
        view: WindowView::Control,
        monitor: selected.cloned(),
        revision: 0,
    };
    let projection = WindowState {
        shared: Arc::clone(shared),
        view: WindowView::Projection,
        monitor: selected.cloned(),
        revision: 0,
    };
    let monitor_index = selected.map(|monitor| monitor.index);
    vec![
        control_spec(control, monitor_index),
        projection_spec(projection, display, selected),
    ]
}

/// Headless demo state used by snapshot tooling.
#[must_use]
pub fn snapshot_state() -> WindowState {
    demo_projection()
}

/// Returns the default run options for the native windows.
#[must_use]
pub fn run_options() -> RunOptions {
    RunOptions::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo(scene: &str) -> WindowState {
        let mut state = demo_projection();
        setup_demo(&mut state, scene);
        state
    }

    fn render_control_with_timeout(state: WindowState, name: &str) {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let rendered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let _ = views::control::render(&state);
            }));
            let _ = tx.send(rendered.is_ok());
        });
        let rendered = rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .unwrap_or_else(|_| panic!("control render timed out in {name} state"));
        handle.join().expect("control render thread panicked");
        assert!(rendered, "control render panicked in {name} state");
    }

    #[test]
    fn control_render_handles_open_launcher() {
        let state = demo("launcher");
        render_control_with_timeout(state, "launcher");
    }

    #[test]
    fn control_render_handles_active_calibration() {
        let state = demo("calibration_2");
        render_control_with_timeout(state, "calibration");
    }

    #[test]
    fn launcher_scene_opens_launcher_with_tracking() {
        let state = demo("launcher");
        let engine = state.lock_engine().unwrap();
        assert!(engine.state.status.is_running());
        assert!(engine.state.launcher_open);
        assert!(!engine.state.dock_visible);
    }

    #[test]
    fn calibration_scenes_advance_through_corners() {
        for (n, scene) in [
            "calibration_1",
            "calibration_2",
            "calibration_3",
            "calibration_4",
        ]
        .iter()
        .enumerate()
        {
            let state = demo(scene);
            let engine = state.lock_engine().unwrap();
            assert!(engine.calibration.is_calibrating(), "{scene}");
            assert_eq!(engine.calibration.completed_corners(), n, "{scene}");
            assert_eq!(
                engine.calibration.target(),
                Some(dixi_core::calibration::PROJECTOR_TARGETS[n]),
                "{scene}"
            );
        }
    }

    #[test]
    fn draw_scene_has_two_strokes_and_hides_launcher() {
        let state = demo("draw");
        let engine = state.lock_engine().unwrap();
        assert_eq!(engine.state.scene, SceneId::Draw);
        assert_eq!(engine.state.draw_model.strokes.len(), 2);
        assert!(!engine.state.launcher_open);
    }
}
