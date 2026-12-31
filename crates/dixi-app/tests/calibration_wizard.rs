use dixi_app::calibration_ui::{CalibrationUi, SUCCESS_FLASH_MS};
use dixi_core::calibration::{DWELL_MS, PROJECTOR_TARGETS, SavedCalibration};
use dixi_core::homography::PointPair;

fn initial_saved() -> SavedCalibration {
    SavedCalibration {
        points: vec![
            PointPair {
                camera: [0.1, 0.1],
                projector: PROJECTOR_TARGETS[0],
            },
            PointPair {
                camera: [0.9, 0.1],
                projector: PROJECTOR_TARGETS[1],
            },
            PointPair {
                camera: [0.9, 0.9],
                projector: PROJECTOR_TARGETS[2],
            },
            PointPair {
                camera: [0.1, 0.9],
                projector: PROJECTOR_TARGETS[3],
            },
        ],
        homography: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
    }
}

fn complete_wizard(ui: &mut CalibrationUi, points: [[f64; 2]; 4]) -> u64 {
    let mut now = 0;
    for (i, point) in points.iter().enumerate() {
        ui.poll_hands(now, Some(*point), None);
        now += DWELL_MS;
        ui.poll_hands(now, Some(*point), None);
        assert_eq!(ui.completed_corners(), i + 1);
        now += 100;
    }
    now
}

#[test]
fn dwell_progress_and_right_hand_priority_capture_four_corners() {
    let mut ui = CalibrationUi::new(None);
    ui.begin();
    let tip = [0.15, 0.15];
    ui.poll_hands(0, None, Some(tip));
    ui.poll_hands(400, None, Some(tip));
    assert!((ui.progress() - 0.5).abs() < 1e-9);
    ui.poll_hands(800, Some(tip), None);
    assert_eq!(ui.completed_corners(), 1);
    assert_eq!(ui.progress(), 0.0);
    assert!(ui.target().is_some());
}

#[test]
fn full_wizard_saves_calibration_and_shows_1200ms_success_flash() {
    let mut ui = CalibrationUi::new(Some(initial_saved()));
    ui.begin();
    let now = complete_wizard(&mut ui, [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]]);
    assert!(!ui.is_calibrating());
    assert!(ui.is_complete());
    assert_eq!(ui.completed_corners(), 4);
    assert!(ui.saved().is_some());
    assert!(ui.reprojection_error().unwrap() < 1e-6);
    let done = now - 100;
    assert!(ui.success_alpha(done) > 0.99);
    assert_eq!(ui.success_alpha(done + SUCCESS_FLASH_MS), 0.0);
}

#[test]
fn degenerate_retry_restarts_at_corner_one_and_keeps_saved_calibration() {
    let saved = initial_saved();
    let mut ui = CalibrationUi::new(Some(saved.clone()));
    ui.begin();
    ui.poll_hands(0, Some([0.2, 0.2]), None);
    ui.poll_hands(DWELL_MS + 1, Some([0.2, 0.2]), None);
    ui.poll_hands(1000, Some([0.8, 0.2]), None);
    ui.poll_hands(1000 + DWELL_MS + 1, Some([0.8, 0.2]), None);
    ui.poll_hands(2000, Some([0.5, 0.5]), None);
    ui.poll_hands(2000 + DWELL_MS + 1, Some([0.5, 0.5]), None);
    ui.poll_hands(3000, Some([0.2, 0.2]), None);
    ui.poll_hands(3000 + DWELL_MS + 1, Some([0.2, 0.2]), None);
    assert_eq!(ui.completed_corners(), 0);
    assert_eq!(ui.target(), Some(PROJECTOR_TARGETS[0]));
    assert!(ui.is_calibrating());
    assert_eq!(ui.saved(), Some(&saved));
}

#[test]
fn cancel_restores_snapshot_and_closes() {
    let saved = initial_saved();
    let mut ui = CalibrationUi::new(Some(saved.clone()));
    ui.begin();
    ui.poll_hands(0, Some([0.2, 0.2]), None);
    ui.poll_hands(DWELL_MS + 1, Some([0.2, 0.2]), None);
    assert_eq!(ui.completed_corners(), 1);
    ui.cancel();
    assert!(!ui.is_calibrating());
    assert_eq!(ui.saved(), Some(&saved));
    assert_eq!(ui.completed_corners(), 0);
}
