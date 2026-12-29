use dixi_core::calibration::{
    CalibrationError, CalibrationEvent, CalibrationFsm, DWELL_MS, FsmPhase, POLL_MS,
    PROJECTOR_TARGETS, RELEASE_DISTANCE, STABILITY_RADIUS, SavedCalibration, validate_calibration,
};
use dixi_core::homography::{Homography, Point2, PointPair, compute_homography};

const CAMERA_CORNERS: [Point2; 4] = [[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]];

fn assert_close(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "expected {expected}, got {actual} (tol {tol})"
    );
}

fn finish_calibration(fsm: &mut CalibrationFsm, corners: [Point2; 4]) -> CalibrationEvent {
    fsm.begin();
    let events = capture_all(fsm, corners);
    events[3]
}

/// Captures four camera corners starting from an armed, calibrating machine.
fn capture_all(fsm: &mut CalibrationFsm, corners: [Point2; 4]) -> Vec<CalibrationEvent> {
    let mut events = Vec::with_capacity(4);
    let mut now = 0;
    for (i, corner) in corners.into_iter().enumerate() {
        let event = if i == 0 {
            let _ = fsm.poll(now, Some(corner));
            fsm.poll(now + DWELL_MS, Some(corner))
        } else {
            let away = [corner[0] + 0.05, corner[1]];
            let _ = fsm.poll(now, Some(away));
            let _ = fsm.poll(now + POLL_MS, Some(corner));
            fsm.poll(now + POLL_MS + DWELL_MS, Some(corner))
        };
        events.push(event);
        now += POLL_MS + DWELL_MS + POLL_MS;
    }
    events
}

fn completed_fsm() -> CalibrationFsm {
    let mut fsm = CalibrationFsm::new(None);
    let event = finish_calibration(&mut fsm, CAMERA_CORNERS);
    assert_eq!(
        event,
        CalibrationEvent::Captured {
            corner: 3,
            completed: true
        }
    );
    fsm
}

#[test]
fn constants_match_legacy_wizard() {
    assert_eq!(PROJECTOR_TARGETS[0], [0.05, 0.05]);
    assert_eq!(PROJECTOR_TARGETS[1], [0.95, 0.05]);
    assert_eq!(PROJECTOR_TARGETS[2], [0.95, 0.95]);
    assert_eq!(PROJECTOR_TARGETS[3], [0.05, 0.95]);
    assert_close(STABILITY_RADIUS, 0.02, 1e-12);
    assert_close(RELEASE_DISTANCE, 0.04, 1e-12);
    assert_eq!(DWELL_MS, 800);
    assert_eq!(POLL_MS, 50);
}

#[test]
fn idle_machine_reports_idle() {
    let mut fsm = CalibrationFsm::new(None);
    assert!(!fsm.is_calibrating());
    assert_eq!(fsm.phase(), FsmPhase::Idle);
    assert_eq!(fsm.current_target(), None);
    assert_eq!(fsm.poll(0, Some([0.5, 0.5])), CalibrationEvent::Idle);
    assert_eq!(fsm.progress(), 0.0);
    assert!(fsm.points().is_empty());
    assert!(fsm.saved().is_none());
}

#[test]
fn dwell_progress_and_capture() {
    let mut fsm = CalibrationFsm::new(None);
    fsm.begin();
    assert!(fsm.is_calibrating());
    assert_eq!(fsm.phase(), FsmPhase::Armed);
    assert_eq!(fsm.current_target(), Some(PROJECTOR_TARGETS[0]));

    let tip = Some(CAMERA_CORNERS[0]);
    assert_eq!(
        fsm.poll(0, tip),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(fsm.phase(), FsmPhase::Dwelling);
    assert_eq!(
        fsm.poll(400, tip),
        CalibrationEvent::Dwelling { progress: 0.5 }
    );
    assert_eq!(
        fsm.poll(800, tip),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(fsm.phase(), FsmPhase::Advance);
    assert_eq!(fsm.current_target(), Some(PROJECTOR_TARGETS[1]));
    assert_eq!(fsm.progress(), 0.0);
    assert_eq!(fsm.points().len(), 1);
    assert_eq!(fsm.points()[0].camera, CAMERA_CORNERS[0]);
    assert_eq!(fsm.points()[0].projector, PROJECTOR_TARGETS[0]);
    assert!(fsm.saved().is_none());
}

#[test]
fn moving_early_resets_dwell() {
    let mut fsm = CalibrationFsm::new(None);
    fsm.begin();
    let p = CAMERA_CORNERS[0];
    assert_eq!(
        fsm.poll(0, Some(p)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(
        fsm.poll(300, Some(p)),
        CalibrationEvent::Dwelling { progress: 0.375 }
    );
    let moved = Some([p[0] + 0.03, p[1]]);
    assert_eq!(
        fsm.poll(350, moved),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(fsm.progress(), 0.0);
    assert_eq!(
        fsm.poll(350 + DWELL_MS - 1, moved),
        CalibrationEvent::Dwelling {
            progress: (DWELL_MS - 1) as f64 / DWELL_MS as f64
        }
    );
    assert_eq!(
        fsm.poll(350 + DWELL_MS, moved),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(fsm.points()[0].camera, [p[0] + 0.03, p[1]]);
}

#[test]
fn lost_hand_resets_dwell_and_release() {
    let mut fsm = CalibrationFsm::new(None);
    fsm.begin();
    let p = CAMERA_CORNERS[0];
    let _ = fsm.poll(0, Some(p));
    assert_eq!(
        fsm.poll(400, Some(p)),
        CalibrationEvent::Dwelling { progress: 0.5 }
    );
    assert_eq!(fsm.poll(450, None), CalibrationEvent::Waiting);
    assert_eq!(fsm.phase(), FsmPhase::Armed);
    assert_eq!(fsm.progress(), 0.0);
    let back = [p[0] + 0.005, p[1]];
    assert_eq!(
        fsm.poll(500, Some(back)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(
        fsm.poll(900, Some(back)),
        CalibrationEvent::Dwelling { progress: 0.5 }
    );
    assert_eq!(
        fsm.poll(1300, Some(back)),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );

    // Losing the hand during the release window clears the release anchor too.
    assert_eq!(fsm.poll(1350, None), CalibrationEvent::Waiting);
    assert_eq!(fsm.phase(), FsmPhase::Armed);
    assert_eq!(
        fsm.poll(1400, Some(back)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(
        fsm.poll(1800, Some(back)),
        CalibrationEvent::Dwelling { progress: 0.5 }
    );
}

#[test]
fn release_distance_gates_next_corner() {
    let mut fsm = CalibrationFsm::new(None);
    fsm.begin();
    let p = CAMERA_CORNERS[0];
    let _ = fsm.poll(0, Some(p));
    assert_eq!(
        fsm.poll(800, Some(p)),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    let inside = [p[0] + 0.03, p[1]];
    assert_eq!(fsm.poll(850, Some(inside)), CalibrationEvent::Waiting);
    let outside = [p[0] + 0.045, p[1]];
    assert_eq!(
        fsm.poll(900, Some(outside)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(fsm.phase(), FsmPhase::Dwelling);
    assert_eq!(fsm.progress(), 0.0);
}

#[test]
fn four_corners_complete_and_map_camera_to_projector() {
    let mut fsm = CalibrationFsm::new(None);
    fsm.begin();
    let events = capture_all(&mut fsm, CAMERA_CORNERS);
    assert_eq!(
        events[0],
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(
        events[1],
        CalibrationEvent::Captured {
            corner: 1,
            completed: false
        }
    );
    assert_eq!(
        events[2],
        CalibrationEvent::Captured {
            corner: 2,
            completed: false
        }
    );
    assert_eq!(
        events[3],
        CalibrationEvent::Captured {
            corner: 3,
            completed: true
        }
    );

    assert!(!fsm.is_calibrating());
    assert_eq!(fsm.phase(), FsmPhase::Idle);
    assert_eq!(fsm.current_target(), None);
    assert_eq!(fsm.points().len(), 4);
    for (pair, target) in fsm.points().iter().zip(PROJECTOR_TARGETS) {
        assert_eq!(pair.projector, target);
    }
    let saved = fsm.saved().expect("saved calibration");
    assert_eq!(saved.points, fsm.points());
    assert_eq!(saved.validate(), Ok(()));

    for camera in CAMERA_CORNERS {
        let mapped = fsm.map_cursor(camera[0], camera[1]);
        let direct = fsm.to_projector(camera[0], camera[1]).expect("calibrated");
        assert_eq!(mapped, direct);
    }
    for (camera, target) in CAMERA_CORNERS.iter().zip(PROJECTOR_TARGETS) {
        let mapped = fsm.map_cursor(camera[0], camera[1]);
        assert_close(mapped[0], target[0], 1e-6);
        assert_close(mapped[1], target[1], 1e-6);
    }
}

#[test]
fn uncalibrated_cursor_mirrors_x() {
    let fsm = CalibrationFsm::new(None);
    assert!(fsm.to_projector(0.3, 0.6).is_none());
    let mapped = fsm.map_cursor(0.3, 0.6);
    assert_close(mapped[0], 0.7, 1e-12);
    assert_close(mapped[1], 0.6, 1e-12);
}

#[test]
fn right_hand_wins_and_left_is_fallback() {
    let right = [0.4, 0.3];
    let left = [0.2, 0.7];

    let mut fsm = CalibrationFsm::new(None);
    fsm.begin();
    assert_eq!(
        fsm.poll_hands(0, Some(right), Some(left)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(
        fsm.poll_hands(800, Some(right), Some(left)),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(fsm.points()[0].camera, right);

    let mut left_only = CalibrationFsm::new(None);
    left_only.begin();
    assert_eq!(
        left_only.poll_hands(0, None, Some(left)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    let _ = left_only.poll_hands(400, None, Some(left));
    assert_eq!(
        left_only.poll_hands(450, None, None),
        CalibrationEvent::Waiting
    );
    assert_eq!(
        left_only.poll_hands(500, Some(right), Some(left)),
        CalibrationEvent::Dwelling { progress: 0.0 }
    );
    assert_eq!(
        left_only.poll_hands(1300, Some(right), Some(left)),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(left_only.points()[0].camera, right);
}

#[test]
fn cancel_restores_snapshot() {
    let mut fsm = completed_fsm();
    let saved_before = fsm.saved().cloned().expect("saved");
    let points_before = fsm.points().to_vec();

    fsm.begin();
    assert!(fsm.is_calibrating());
    assert!(fsm.points().is_empty());
    assert_eq!(fsm.phase(), FsmPhase::Armed);
    assert_eq!(fsm.current_target(), Some(PROJECTOR_TARGETS[0]));
    let _ = fsm.poll(0, Some([0.5, 0.5]));
    assert_eq!(
        fsm.poll(800, Some([0.5, 0.5])),
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(fsm.points().len(), 1);

    fsm.cancel();
    assert!(!fsm.is_calibrating());
    assert_eq!(fsm.phase(), FsmPhase::Idle);
    assert_eq!(fsm.points(), points_before.as_slice());
    assert_eq!(fsm.saved(), Some(&saved_before));

    let mut fresh = CalibrationFsm::new(None);
    fresh.begin();
    let _ = fresh.poll(0, Some([0.5, 0.5]));
    fresh.cancel();
    assert!(!fresh.is_calibrating());
    assert!(fresh.points().is_empty());
    assert!(fresh.saved().is_none());
    fresh.cancel();
}

#[test]
fn degenerate_fourth_corner_restarts_and_keeps_saved_calibration() {
    let mut fsm = completed_fsm();
    let saved_before = fsm.saved().cloned().expect("saved");

    fsm.begin();
    let p = [0.5, 0.5];
    let repeated = [p; 4];
    let events = capture_all(&mut fsm, repeated);
    assert_eq!(
        events[0],
        CalibrationEvent::Captured {
            corner: 0,
            completed: false
        }
    );
    assert_eq!(
        events[1],
        CalibrationEvent::Captured {
            corner: 1,
            completed: false
        }
    );
    assert_eq!(
        events[2],
        CalibrationEvent::Captured {
            corner: 2,
            completed: false
        }
    );
    assert_eq!(events[3], CalibrationEvent::Restarted);

    assert!(fsm.is_calibrating(), "still calibrating after a restart");
    assert!(fsm.points().is_empty());
    assert_eq!(fsm.current_target(), Some(PROJECTOR_TARGETS[0]));
    assert_eq!(fsm.phase(), FsmPhase::Armed);
    assert_eq!(fsm.saved(), Some(&saved_before));
    let mapped = fsm.map_cursor(CAMERA_CORNERS[0][0], CAMERA_CORNERS[0][1]);
    assert_close(mapped[0], PROJECTOR_TARGETS[0][0], 1e-6);
    assert_close(mapped[1], PROJECTOR_TARGETS[0][1], 1e-6);

    let fresh_corners: [Point2; 4] = [[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8]];
    let retry = capture_all(&mut fsm, fresh_corners);
    assert_eq!(
        retry[3],
        CalibrationEvent::Captured {
            corner: 3,
            completed: true
        }
    );
    assert!(!fsm.is_calibrating());
    let saved = fsm.saved().expect("new calibration");
    assert_eq!(saved.points[0].camera, fresh_corners[0]);
    assert_ne!(fsm.saved(), Some(&saved_before));
}

#[test]
fn collapsed_calibration_to_same_point_fails_and_stays_calibrating() {
    let mut fsm = CalibrationFsm::new(None);
    let events = {
        fsm.begin();
        capture_all(&mut fsm, [[0.4, 0.4]; 4])
    };
    assert_eq!(events[3], CalibrationEvent::Restarted);
    assert!(!events.iter().any(|e| matches!(
        e,
        CalibrationEvent::Captured {
            completed: true,
            ..
        }
    )));
    assert!(fsm.saved().is_none());
    assert!(fsm.is_calibrating());
    assert!(fsm.points().is_empty());
}

fn valid_pairs() -> Vec<PointPair> {
    CAMERA_CORNERS
        .iter()
        .zip(PROJECTOR_TARGETS)
        .map(|(camera, projector)| PointPair {
            camera: *camera,
            projector,
        })
        .collect()
}

fn identity_h() -> Homography {
    [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
}

#[test]
fn validation_accepts_a_valid_record() {
    let pairs = valid_pairs();
    let h = compute_homography(&CAMERA_CORNERS, &PROJECTOR_TARGETS).expect("homography");
    assert_eq!(validate_calibration(&pairs, &h), Ok(()));
    let saved = SavedCalibration {
        points: pairs,
        homography: h,
    };
    assert_eq!(saved.validate(), Ok(()));
}

#[test]
fn validation_rejects_wrong_count() {
    let pairs = valid_pairs();
    assert_eq!(
        validate_calibration(&pairs[..3], &identity_h()),
        Err(CalibrationError::WrongPointCount {
            expected: 4,
            actual: 3
        })
    );
    assert_eq!(
        validate_calibration(&[], &identity_h()),
        Err(CalibrationError::WrongPointCount {
            expected: 4,
            actual: 0
        })
    );
}

#[test]
fn validation_rejects_non_finite_coordinates() {
    let mut pairs = valid_pairs();
    pairs[1].camera[0] = f64::NAN;
    assert_eq!(
        validate_calibration(&pairs, &identity_h()),
        Err(CalibrationError::NonFiniteCoordinate { index: 4 })
    );
    let mut pairs = valid_pairs();
    pairs[2].projector[1] = f64::INFINITY;
    assert_eq!(
        validate_calibration(&pairs, &identity_h()),
        Err(CalibrationError::NonFiniteCoordinate { index: 11 })
    );
}

#[test]
fn validation_rejects_out_of_range_coordinates() {
    let mut pairs = valid_pairs();
    pairs[2].projector[1] = 1.2;
    assert_eq!(
        validate_calibration(&pairs, &identity_h()),
        Err(CalibrationError::OutOfRangeCoordinate { index: 11 })
    );
    let mut pairs = valid_pairs();
    pairs[0].camera[1] = -0.1;
    assert_eq!(
        validate_calibration(&pairs, &identity_h()),
        Err(CalibrationError::OutOfRangeCoordinate { index: 1 })
    );
}

#[test]
fn validation_rejects_non_finite_homography() {
    let pairs = valid_pairs();
    let mut h = identity_h();
    h[5] = f64::NAN;
    assert_eq!(
        validate_calibration(&pairs, &h),
        Err(CalibrationError::NonFiniteHomography { index: 5 })
    );
}

#[test]
fn saved_calibration_json_round_trips() {
    let saved = completed_fsm().saved().cloned().expect("saved");
    let json = serde_json::to_string(&saved).expect("serialize");
    let value: serde_json::Value = serde_json::from_str(&json).expect("parse");
    assert!(value.get("points").is_some());
    assert!(value.get("homography").is_some());
    let back: SavedCalibration = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, saved);
    assert_eq!(back.validate(), Ok(()));

    let fsm = CalibrationFsm::new(Some(back));
    assert!(!fsm.is_calibrating());
    assert_eq!(fsm.points().len(), 4);
    assert_eq!(fsm.phase(), FsmPhase::Idle);
}

#[test]
fn clear_removes_saved_and_partial_corners() {
    let mut fsm = completed_fsm();
    fsm.begin();
    let _ = fsm.poll(0, Some([0.3, 0.3]));
    let _ = fsm.poll(800, Some([0.3, 0.3]));
    assert_eq!(fsm.points().len(), 1);
    fsm.clear();
    assert!(!fsm.is_calibrating());
    assert!(fsm.points().is_empty());
    assert!(fsm.saved().is_none());
    assert_eq!(fsm.phase(), FsmPhase::Idle);
    assert_eq!(fsm.current_target(), None);
    assert!(fsm.to_projector(0.3, 0.6).is_none());
}
