use dixi_app::state::{AppState, AppStatus, DebugOverlays, SceneId};
use dixi_core::gesture::Gesture;
use dixi_core::landmarks::Landmark;
use dixi_core::metrics::FrameMetric;
use dixi_core::scene::{
    CursorState, FaceBoundingBox, FaceExpression, FaceKeyPoints, FaceState, Hand, HeadPose,
};

fn metric(inference_ms: f64) -> FrameMetric {
    FrameMetric {
        sequence: 1,
        capture_ms: 2,
        inference_ms,
        pipeline_ms: 10.0,
        end_to_end_ms: 12.0,
        fps: 30.0,
        dropped: 0,
        provider: "cpu".into(),
    }
}

#[test]
fn hud_reports_warning_only_above_25ms_and_tracks_fps() {
    let mut state = AppState::default();
    state.set_running();
    for _ in 0..30 {
        state.record_metric(metric(20.0));
    }
    assert!(!state.hud_summary().contains("slow"));
    assert!(state.hud_summary().contains("30 fps"));
    state.record_metric(metric(30.0));
    assert!(state.hud_summary().contains("slow"));
}

#[test]
fn dock_hides_while_calibrating_and_launcher_gates_scene_selection() {
    let mut state = AppState::default();
    assert_eq!(state.status, AppStatus::Idle);
    state.select_scene(SceneId::Draw);
    assert_eq!(state.scene, SceneId::Shapes);
    state.begin_start();
    state.set_running();
    state.set_launcher_open(false);
    assert!(state.dock_visible);
    state.begin_calibration();
    assert!(!state.dock_visible);
    assert!(!state.launcher_open);
    state.end_calibration();
    assert!(state.dock_visible);
}

#[test]
fn face_overlay_toggle_preserves_face_data_and_absent_face_is_none() {
    let mut state = AppState::default();
    state.set_running();
    assert!(!state.face_overlay);
    state.handle_shortcut_char('f');
    assert!(state.face_overlay);
    let landmarks = vec![
        Landmark {
            x: 0.5,
            y: 0.5,
            z: 0.0
        };
        21
    ];
    let face = FaceState {
        landmarks: landmarks.clone(),
        bounding_box: FaceBoundingBox {
            x_min: 0.2,
            y_min: 0.2,
            width: 0.3,
            height: 0.4,
        },
        key_points: FaceKeyPoints {
            left_eye: [0.3, 0.3],
            right_eye: [0.5, 0.3],
            nose_tip: [0.4, 0.4],
            mouth_center: [0.4, 0.5],
        },
        head_pose: HeadPose {
            tilt_degrees: 0.0,
            turn_degrees: 0.0,
        },
        presence_score: 0.9,
        expressions: vec![FaceExpression {
            name: "happy".into(),
            score: 0.8,
        }],
        expression_scores: Vec::new(),
    };
    state.apply_frame(
        16,
        0.016,
        vec![CursorState {
            hand: Hand::Right,
            position: [0.4, 0.4],
            pinching: false,
            gesture: Gesture::None,
        }],
        Some(face),
    );
    assert_eq!(state.face.as_ref().unwrap().landmarks.len(), 21);
    state.apply_frame(33, 0.016, Vec::new(), None);
    assert!(state.face.is_none());
    assert!(state.cursors.is_empty());
    assert_eq!(state.overlays, DebugOverlays::default());
}

#[test]
fn launcher_is_disabled_until_running_and_launcher_stays_available_when_running() {
    let mut state = AppState::default();
    state.set_launcher_open(true);
    assert!(!state.launcher_open);
    state.set_running();
    state.set_launcher_open(true);
    assert!(state.launcher_open);
    assert!(!state.dock_visible);
    state.set_launcher_open(false);
    assert!(state.dock_visible);
}
