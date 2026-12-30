mod face_fixtures;

use std::time::Instant;

use dixi_core::scene::FaceState;
use dixi_vision::{
    CATEGORY_COUNT, DETECTOR_ANCHOR_COUNT, EXPRESSION_CATEGORIES, EXPRESSION_TOP_THRESHOLD,
    FACE_LANDMARK_COUNT, FaceError, FaceTracker, Frame, LEFT_EYE_LANDMARK, MOUTH_CENTER_LANDMARK,
    NOSE_TIP_LANDMARK, RIGHT_EYE_LANDMARK,
};
use face_fixtures::{cpu_face_tracker, load_fixtures, load_frame};

fn detect_required(tracker: &FaceTracker, name: &str) -> FaceState {
    tracker
        .detect(&load_frame(name))
        .unwrap_or_else(|error| panic!("detect {name}: {error}"))
        .unwrap_or_else(|| panic!("{name} returned no face"))
}

#[test]
fn face_categories_and_anchor_count_match_model_contract() {
    let fixtures = load_fixtures();
    assert_eq!(fixtures.version, 1);
    assert_eq!(fixtures.categories.len(), CATEGORY_COUNT);
    assert_eq!(
        fixtures
            .categories
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        EXPRESSION_CATEGORIES
    );
    assert_eq!(DETECTOR_ANCHOR_COUNT, 896);
}

#[test]
fn face_frontal_emits_478_landmarks_and_legacy_key_points() {
    let fixtures = load_fixtures();
    let fixture = &fixtures.images["frontal_neutral.jpg"];
    let tracker = cpu_face_tracker();
    let state = detect_required(&tracker, "frontal_neutral.jpg");
    assert_eq!(state.landmarks.len(), FACE_LANDMARK_COUNT);
    assert_eq!(state.expression_scores.len(), CATEGORY_COUNT);
    let expected = fixture.expected.as_ref().expect("frontal expected face");
    let width = f64::from(fixture.width);
    let height = f64::from(fixture.height);
    let actual_box = [
        state.bounding_box.x_min * width,
        state.bounding_box.y_min * height,
        state.bounding_box.width * width,
        state.bounding_box.height * height,
    ];
    let expected_box = [
        expected.bounding_box[0] * width,
        expected.bounding_box[1] * height,
        expected.bounding_box[2] * width,
        expected.bounding_box[3] * height,
    ];
    for (actual, reference) in actual_box.iter().zip(expected_box.iter()) {
        assert!((actual - reference).abs() <= 0.02 * width);
    }
    let landmark_point = |index: usize| [state.landmarks[index].x, state.landmarks[index].y];
    assert_eq!(state.key_points.left_eye, landmark_point(LEFT_EYE_LANDMARK));
    assert_eq!(
        state.key_points.right_eye,
        landmark_point(RIGHT_EYE_LANDMARK)
    );
    assert_eq!(state.key_points.nose_tip, landmark_point(NOSE_TIP_LANDMARK));
    assert_eq!(
        state.key_points.mouth_center,
        landmark_point(MOUTH_CENTER_LANDMARK)
    );
}

#[test]
fn face_yaw_and_tilt_match_reference_sign_and_magnitude() {
    let fixtures = load_fixtures();
    let tracker = cpu_face_tracker();
    let yaw = detect_required(&tracker, "yaw_positive.jpg");
    let yaw_expected = fixtures.images["yaw_positive.jpg"]
        .expected
        .as_ref()
        .expect("yaw expected face")
        .head_pose;
    assert!(yaw.head_pose.turn_degrees > 0.0);
    assert!(
        (yaw.head_pose.turn_degrees - yaw_expected.turn_degrees).abs() <= 5.0,
        "yaw turn {} vs reference {}",
        yaw.head_pose.turn_degrees,
        yaw_expected.turn_degrees
    );
    assert!(yaw.head_pose.tilt_degrees < 0.0);
    assert!(
        (yaw.head_pose.tilt_degrees - yaw_expected.tilt_degrees).abs() <= 5.0,
        "yaw tilt {} vs reference {}",
        yaw.head_pose.tilt_degrees,
        yaw_expected.tilt_degrees
    );
    let tilt = detect_required(&tracker, "tilt_positive.jpg");
    let tilt_expected = fixtures.images["tilt_positive.jpg"]
        .expected
        .as_ref()
        .expect("tilt expected face")
        .head_pose;
    assert!(tilt.head_pose.tilt_degrees > 0.0);
    assert!(
        (tilt.head_pose.tilt_degrees - tilt_expected.tilt_degrees).abs() <= 5.0,
        "tilt {} vs reference {}",
        tilt.head_pose.tilt_degrees,
        tilt_expected.tilt_degrees
    );
}

#[test]
fn face_open_mouth_has_jaw_open_top_and_neutral_has_no_high_expression() {
    let tracker = cpu_face_tracker();
    let open = detect_required(&tracker, "mouth_open.jpg");
    let top = open.expressions.first().expect("open mouth expressions");
    assert_eq!(top.name, "jawOpen");
    assert!(top.score > EXPRESSION_TOP_THRESHOLD);
    let neutral = detect_required(&tracker, "frontal_neutral.jpg");
    assert!(
        neutral
            .expression_scores
            .iter()
            .all(|expression| expression.score <= 0.9),
        "neutral fixture must have no expression above 0.9"
    );
    assert!(neutral.expressions.is_empty());
}

#[test]
fn face_two_faces_reports_only_the_larger_face() {
    let fixtures = load_fixtures();
    let tracker = cpu_face_tracker();
    let state = detect_required(&tracker, "two_faces.jpg");
    let expected = fixtures.images["two_faces.jpg"]
        .expected
        .as_ref()
        .expect("two-face fixture expected face");
    let width = f64::from(fixtures.images["two_faces.jpg"].width);
    let expected_center_x = (expected.bounding_box[0] + expected.bounding_box[2] / 2.0) * width;
    let actual_center_x = (state.bounding_box.x_min + state.bounding_box.width / 2.0) * width;
    assert!(
        (actual_center_x - expected_center_x).abs() <= 0.02 * width,
        "selected face center {actual_center_x:.2} px vs reference {expected_center_x:.2} px"
    );
    assert!(state.bounding_box.x_min > 0.5);
    assert!(state.key_points.nose_tip[0] > 0.5);
}

#[test]
fn face_empty_frame_returns_none_without_error() {
    let fixtures = load_fixtures();
    assert!(fixtures.images["empty.jpg"].expected.is_none());
    let tracker = cpu_face_tracker();
    let state = tracker
        .detect(&load_frame("empty.jpg"))
        .unwrap_or_else(|error| panic!("detect empty frame: {error}"));
    assert!(state.is_none());
}

#[test]
fn face_every_face_exposes_categories_and_filtered_top_expressions() {
    let fixtures = load_fixtures();
    let tracker = cpu_face_tracker();
    for (name, fixture) in &fixtures.images {
        let state = tracker
            .detect(&load_frame(name))
            .unwrap_or_else(|error| panic!("detect {name}: {error}"));
        let Some(state) = state else {
            assert!(fixture.expected.is_none(), "{name} unexpectedly missing");
            continue;
        };
        assert_eq!(state.expression_scores.len(), CATEGORY_COUNT, "{name}");
        for (index, expression) in state.expression_scores.iter().enumerate() {
            assert_eq!(expression.name, EXPRESSION_CATEGORIES[index], "{name}");
            assert!(expression.score.is_finite(), "{name} score {index}");
        }
        let mut expected_top = state
            .expression_scores
            .iter()
            .enumerate()
            .filter(|(index, expression)| {
                *index != 0 && expression.score > EXPRESSION_TOP_THRESHOLD
            })
            .map(|(_, expression)| expression.clone())
            .collect::<Vec<_>>();
        expected_top.sort_by(|left, right| right.score.total_cmp(&left.score));
        assert_eq!(state.expressions, expected_top, "{name} top expressions");
        assert!(
            state
                .expressions
                .iter()
                .all(|expression| expression.name != "_neutral"),
            "{name} top expressions must exclude _neutral"
        );
    }
}

#[test]
fn face_invalid_frames_surface_structured_errors() {
    let tracker = cpu_face_tracker();
    let zero = Frame {
        width: 0,
        height: 0,
        rgb: Vec::new(),
        sequence: 0,
        captured_at: Instant::now(),
    };
    let error = tracker.detect(&zero).expect_err("zero frame must fail");
    assert!(matches!(error, FaceError::InvalidFrame { .. }));
    let short = Frame {
        width: 2,
        height: 2,
        rgb: vec![0_u8; 3],
        sequence: 0,
        captured_at: Instant::now(),
    };
    let error = tracker.detect(&short).expect_err("short frame must fail");
    assert!(matches!(error, FaceError::InvalidFrame { .. }));
}
