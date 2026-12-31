use dixi_app::pipeline::{Admission, PipelineController, SLOW_FRAME_MS};
use dixi_app::state::{AppState, AppStatus, SceneId};
use dixi_core::gesture::Gesture;
use dixi_core::scene::{CursorState, Hand};

#[test]
fn scenes_are_gated_until_running() {
    let mut state = AppState::default();
    assert_eq!(state.status, AppStatus::Idle);
    state.select_scene(SceneId::Draw);
    assert_eq!(state.scene, SceneId::Shapes);
    state.begin_start();
    state.set_ready();
    state.select_scene(SceneId::Draw);
    assert_eq!(state.scene, SceneId::Shapes);
    state.set_running();
    state.select_scene(SceneId::Draw);
    assert_eq!(state.scene, SceneId::Draw);
    state.select_scene(SceneId::Shapes);
    assert_eq!(state.scene, SceneId::Shapes);
}

#[test]
fn latest_wins_drops_queued_frame_and_counts_it() {
    let mut pipeline = PipelineController::new(true);
    assert!(pipeline.submit_frame(false));
    assert!(!pipeline.submit_frame(true));
    assert!(!pipeline.submit_frame(true));
    assert_eq!(pipeline.total_drops(), 2);
    let metric = pipeline.metric(1, 3.0, 8.0, 10.0, "cpu");
    assert_eq!(metric.dropped, 2);
    assert_eq!(pipeline.metric(2, 1.0, 1.0, 1.0, "cpu").dropped, 0);
}

#[test]
fn slow_frame_forces_next_frame_hand_only_then_recovers_face() {
    let mut pipeline = PipelineController::new(true);
    assert_eq!(pipeline.admission(), Admission::HandsAndFace);
    let admission = pipeline.record_inference(SLOW_FRAME_MS + 1.0);
    assert_eq!(admission, Admission::HandOnly);
    assert!(pipeline.is_degraded());
    assert_eq!(pipeline.admission(), Admission::HandOnly);
    let admission = pipeline.record_inference(SLOW_FRAME_MS - 1.0);
    assert_eq!(admission, Admission::HandsAndFace);
    assert!(!pipeline.is_degraded());
    assert_eq!(pipeline.admission(), Admission::HandsAndFace);
}

#[test]
fn face_disabled_setting_keeps_hand_only_even_when_fast() {
    let mut pipeline = PipelineController::new(false);
    assert_eq!(pipeline.record_inference(5.0), Admission::HandOnly);
    assert_eq!(pipeline.admission(), Admission::HandOnly);
}

#[test]
fn chrome_hides_dock_while_calibrating_or_launcher_open_and_hud_on_error() {
    let mut state = AppState::default();
    state.set_running();
    state.set_launcher_open(false);
    assert!(state.dock_visible);
    state.toggle_launcher();
    assert!(!state.dock_visible);
    assert!(state.hud_visible);
    state.begin_calibration();
    assert!(!state.dock_visible);
    assert!(!state.hud_visible);
    state.end_calibration();
    assert!(state.dock_visible);
    state.set_error("camera disconnected");
    assert_eq!(state.status, AppStatus::Error("camera disconnected".into()));
    assert!(state.hud_visible);
}

#[test]
fn missing_hand_removes_its_cursor_and_escape_closes_top_layer() {
    let mut state = AppState::default();
    state.set_running();
    state.apply_frame(
        0,
        0.016,
        vec![CursorState {
            hand: Hand::Right,
            position: [0.4, 0.4],
            pinching: true,
            gesture: Gesture::Pinch,
        }],
        None,
    );
    assert_eq!(state.cursors.len(), 1);
    assert_eq!(state.draw_model.strokes.len(), 1);
    state.apply_frame(33, 0.033, Vec::new(), None);
    assert!(state.cursors.is_empty());
    state.debug_console = true;
    assert!(state.handle_escape());
    assert!(!state.debug_console);
}

#[test]
fn status_machine_reaches_running_and_recovers_from_error() {
    let mut state = AppState::default();
    assert_eq!(state.status, AppStatus::Idle);
    state.begin_start();
    assert_eq!(state.status, AppStatus::Starting);
    state.set_ready();
    assert_eq!(state.status, AppStatus::Ready);
    state.set_running();
    assert_eq!(state.status, AppStatus::Running);
    state.set_error("camera disconnected");
    assert_eq!(state.status, AppStatus::Error("camera disconnected".into()));
    state.begin_start();
    assert_eq!(state.status, AppStatus::Starting);
    assert!(state.error.is_none());
}

#[test]
fn monitor_selection_and_placement_cover_primary_and_secondary() {
    use dixi_app::monitor::{MonitorInfo, projection_placement, select_monitor};
    let monitors = vec![
        MonitorInfo {
            index: 0,
            name: "Built-in".into(),
            position: [0, 0],
            size: [1440, 900],
            primary: true,
        },
        MonitorInfo {
            index: 1,
            name: "Projector".into(),
            position: [1440, 0],
            size: [1920, 1080],
            primary: false,
        },
    ];
    let primary = select_monitor(&monitors, None).unwrap();
    assert_eq!(primary.index, 0);
    let secondary = select_monitor(&monitors, Some(1)).unwrap();
    assert_eq!(
        projection_placement(secondary),
        dixi_app::monitor::Placement {
            position: (1440, 0),
            size: (1920, 1080)
        }
    );
    assert_eq!(select_monitor(&monitors, Some(9)).unwrap().index, 0);
}

#[test]
fn escape_routes_to_cancel_only_during_calibration() {
    use dixi_app::app::Engine;
    use dixi_core::settings::Settings;
    let root = std::env::temp_dir().join(format!("dixi-escape-{}", std::process::id()));
    let mut engine = Engine::new(Settings::default(), root);
    engine.state.set_launcher_open(false);
    engine.state.debug_console = false;
    assert!(!engine.handle_escape());
    engine.start_calibration();
    assert!(engine.calibration.is_calibrating());
    assert!(engine.handle_escape());
    assert!(!engine.calibration.is_calibrating());
    assert!(!engine.state.calibrating);
}

#[test]
fn replay_backend_reaches_running_and_shuts_down_quickly() {
    use dixi_app::app::Engine;
    use dixi_core::settings::Settings;
    use std::time::{Duration, Instant};
    let root = std::env::temp_dir().join(format!("dixi-replay-status-{}", std::process::id()));
    let mut engine = Engine::new(Settings::default(), root);
    let bundle = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../dixi-vision/tests/fixtures/sessions/landmark_bundle");
    engine.start_backend(None, Some(bundle), None).unwrap();
    assert_eq!(engine.state.status, AppStatus::Starting);
    let deadline = Instant::now() + Duration::from_secs(3);
    while engine.state.status != AppStatus::Running && Instant::now() < deadline {
        engine.poll(0.016);
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(engine.state.status, AppStatus::Running);
    let started = Instant::now();
    engine.stop_backend();
    assert!(started.elapsed() < Duration::from_secs(1));
    assert_eq!(engine.state.status, AppStatus::Idle);
}
