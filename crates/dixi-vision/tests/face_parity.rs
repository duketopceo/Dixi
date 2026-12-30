mod face_fixtures;

use face_fixtures::{cpu_face_tracker, load_fixtures, load_frame};

#[test]
fn face_outputs_match_reference_within_gate() {
    let fixtures = load_fixtures();
    let tracker = cpu_face_tracker();
    let mut worst_landmark_ratio = 0.0_f64;
    let mut worst_landmark_pixels = 0.0_f64;
    let mut worst_pose = 0.0_f64;
    let mut worst_expression = 0.0_f64;
    let mut compared = 0_usize;
    for (name, fixture) in &fixtures.images {
        let frame = load_frame(name);
        let state = tracker
            .detect(&frame)
            .unwrap_or_else(|error| panic!("detect {name}: {error}"));
        let Some(expected) = &fixture.expected else {
            assert!(state.is_none(), "{name} must return no face");
            continue;
        };
        compared += 1;
        let state = state.unwrap_or_else(|| panic!("{name} returned no face"));
        let width = f64::from(fixture.width);
        let height = f64::from(fixture.height);
        let limit = 0.02 * width;
        assert_eq!(
            state.landmarks.len(),
            expected.landmarks.len(),
            "{name} landmark count"
        );
        let mut image_max = 0.0_f64;
        for (index, (actual, reference)) in state
            .landmarks
            .iter()
            .zip(expected.landmarks.iter())
            .enumerate()
        {
            let dx = (actual.x - reference[0]) * width;
            let dy = (actual.y - reference[1]) * height;
            let distance = dx.hypot(dy);
            image_max = image_max.max(distance);
            assert!(
                distance <= limit,
                "{name} landmark {index} deviation {distance:.3} px exceeds {limit:.3} px"
            );
        }
        worst_landmark_pixels = worst_landmark_pixels.max(image_max);
        worst_landmark_ratio = worst_landmark_ratio.max(image_max / width);

        let expected_box = [
            expected.bounding_box[0] * width,
            expected.bounding_box[1] * height,
            expected.bounding_box[2] * width,
            expected.bounding_box[3] * height,
        ];
        let actual_box = [
            state.bounding_box.x_min * width,
            state.bounding_box.y_min * height,
            state.bounding_box.width * width,
            state.bounding_box.height * height,
        ];
        for (component, (actual, reference)) in
            actual_box.iter().zip(expected_box.iter()).enumerate()
        {
            let difference = (actual - reference).abs();
            assert!(
                difference <= limit,
                "{name} bounding box component {component} deviation {difference:.3} px"
            );
        }
        let key_points = [
            (
                "left_eye",
                state.key_points.left_eye,
                expected.key_points.left_eye,
            ),
            (
                "right_eye",
                state.key_points.right_eye,
                expected.key_points.right_eye,
            ),
            (
                "nose_tip",
                state.key_points.nose_tip,
                expected.key_points.nose_tip,
            ),
            (
                "mouth_center",
                state.key_points.mouth_center,
                expected.key_points.mouth_center,
            ),
        ];
        for (label, actual, reference) in key_points {
            let distance =
                ((actual[0] - reference[0]) * width).hypot((actual[1] - reference[1]) * height);
            assert!(
                distance <= limit,
                "{name} key point {label} deviation {distance:.3} px exceeds {limit:.3} px"
            );
        }
        let tilt_error = (state.head_pose.tilt_degrees - expected.head_pose.tilt_degrees).abs();
        let turn_error = (state.head_pose.turn_degrees - expected.head_pose.turn_degrees).abs();
        assert!(
            tilt_error <= 5.0,
            "{name} tilt deviation {tilt_error:.3} degrees"
        );
        assert!(
            turn_error <= 5.0,
            "{name} turn deviation {turn_error:.3} degrees"
        );
        worst_pose = worst_pose.max(tilt_error).max(turn_error);
        let presence_error = (state.presence_score - expected.presence_score).abs();
        assert!(
            presence_error <= 0.05,
            "{name} presence deviation {presence_error:.4}"
        );
        assert_eq!(
            state.expression_scores.len(),
            expected.expression_scores.len(),
            "{name} expression score count"
        );
        for (index, (actual, reference)) in state
            .expression_scores
            .iter()
            .zip(expected.expression_scores.iter())
            .enumerate()
        {
            let difference = (actual.score - reference).abs();
            worst_expression = worst_expression.max(difference);
            assert!(
                difference <= 0.05,
                "{name} expression score {index} deviation {difference:.4}"
            );
        }
    }
    println!(
        "face parity report: {compared} faces, worst landmark {worst_landmark_pixels:.3} px ({:.3}% of width), worst pose {worst_pose:.3} deg, worst expression {worst_expression:.4}",
        worst_landmark_ratio * 100.0
    );
    assert!(compared >= 5, "expected at least five face fixtures");
    assert!(worst_landmark_ratio <= 0.02);
}
