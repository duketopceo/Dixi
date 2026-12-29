mod hand_fixtures;

use std::time::Instant;

use dixi_core::gesture::Gesture;
use dixi_core::landmarks::{INDEX_TIP, Landmark};
use dixi_core::scene::Hand;
use dixi_vision::{Frame, HandDetection, HandError, HandTracker, TrackedHand, TrackerConfig};

use hand_fixtures::{
    cpu_tracker, fixture_detection, fixture_landmarks, hand_label, load_fixtures, load_frame,
    nearest_fixture_hand, parse_hand, translate_landmarks,
};

fn wrist(tracked: &TrackedHand) -> [f64; 2] {
    [tracked.landmarks[0].x, tracked.landmarks[0].y]
}

fn find_by_label<'a>(hands: &'a [TrackedHand], label: &str) -> &'a TrackedHand {
    hands
        .iter()
        .find(|hand| hand_label(hand.hand) == label)
        .unwrap_or_else(|| panic!("missing {label} hand in {}", labels(hands)))
}

fn labels(hands: &[TrackedHand]) -> String {
    hands
        .iter()
        .map(|hand| hand_label(hand.hand))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn landmarks_match_reference_within_two_percent_of_frame_width() {
    let fixtures = load_fixtures();
    let mut tracker = cpu_tracker(TrackerConfig::default());
    let mut maximum_deviation = 0.0_f64;
    for (name, fixture) in &fixtures.images {
        tracker.reset();
        let frame = load_frame(name);
        let hands = tracker
            .detect(&frame)
            .unwrap_or_else(|error| panic!("detect {name}: {error}"));
        assert_eq!(hands.len(), fixture.onnx_hands.len(), "{name}");
        for tracked in &hands {
            let expected = nearest_fixture_hand(fixture, wrist(tracked));
            assert_eq!(tracked.landmarks.len(), 21, "{name} must emit 21 landmarks");
            let mut hand_deviation = 0.0_f64;
            for (actual, reference) in tracked.landmarks.iter().zip(expected.landmarks.iter()) {
                let dx = (actual.x - reference[0]) * f64::from(fixture.width);
                let dy = (actual.y - reference[1]) * f64::from(fixture.height);
                hand_deviation = hand_deviation.max(dx.hypot(dy));
            }
            maximum_deviation = maximum_deviation.max(hand_deviation);
            let limit = 0.02 * f64::from(fixture.width);
            assert!(
                hand_deviation <= limit,
                "{name} landmark deviation {hand_deviation:.2} px exceeds {limit:.2} px"
            );
            assert_eq!(
                hand_label(tracked.hand),
                expected.expected_track_label,
                "{name} handedness"
            );
        }
    }
    println!(
        "hand parity report: maximum deviation {maximum_deviation:.3} px across {} fixture images",
        fixtures.images.len()
    );
    assert!(maximum_deviation <= 0.02 * 720.0);
}

#[test]
fn frame_without_hand_returns_empty_without_error() {
    let fixtures = load_fixtures();
    assert!(fixtures.images["cats_and_dogs.jpg"].onnx_hands.is_empty());
    let mut tracker = cpu_tracker(TrackerConfig::default());
    let hands = tracker
        .detect(&load_frame("cats_and_dogs.jpg"))
        .unwrap_or_else(|error| panic!("detect no-hand frame: {error}"));
    assert!(hands.is_empty());
}

#[test]
fn two_hand_frames_have_distinct_labels_and_stable_expected_hands() {
    let fixtures = load_fixtures();
    let mut tracker = cpu_tracker(TrackerConfig::default());
    for name in ["woman_hands.jpg", "left_hands.jpg", "right_hands.jpg"] {
        tracker.reset();
        let fixture = &fixtures.images[name];
        let hands = tracker
            .detect(&load_frame(name))
            .unwrap_or_else(|error| panic!("detect {name}: {error}"));
        assert_eq!(hands.len(), 2, "{name} needs two hands");
        assert_ne!(hands[0].hand, hands[1].hand, "{name} labels must differ");
        assert_ne!(hands[0].id, hands[1].id, "{name} ids must differ");
        for tracked in &hands {
            let expected = nearest_fixture_hand(fixture, wrist(tracked));
            assert_eq!(
                hand_label(tracked.hand),
                expected.expected_track_label,
                "{name} label"
            );
        }
        tracker.reset();
    }
}

#[test]
fn crossing_hands_keep_identities_by_nearest_wrist() {
    let fixtures = load_fixtures();
    let fixture = &fixtures.images["pointing_up.jpg"];
    let base = fixture_landmarks(&fixture.onnx_hands[0]);
    let mut tracker = cpu_tracker(TrackerConfig::default());
    let positions = [
        ([0.40, 0.30], [0.60, 0.70]),
        ([0.50, 0.30], [0.50, 0.70]),
        ([0.60, 0.30], [0.40, 0.70]),
    ];
    let mut ids: Option<(u64, u64)> = None;
    for (left_position, right_position) in positions {
        let detections = vec![
            HandDetection {
                landmarks: translate_landmarks(&base, left_position),
                palm_bbox: [0.0, 0.0, 1.0, 1.0],
                confidence: 0.99,
                geometric_handedness: Hand::Left,
            },
            HandDetection {
                landmarks: translate_landmarks(&base, right_position),
                palm_bbox: [0.0, 0.0, 1.0, 1.0],
                confidence: 0.98,
                geometric_handedness: Hand::Right,
            },
        ];
        let hands = tracker.track_detections(detections);
        assert_eq!(hands.len(), 2);
        let left = find_by_label(&hands, "left");
        let right = find_by_label(&hands, "right");
        match ids {
            None => ids = Some((left.id, right.id)),
            Some((left_id, right_id)) => {
                assert_eq!(left.id, left_id, "left identity must survive crossing");
                assert_eq!(right.id, right_id, "right identity must survive crossing");
            }
        }
        assert!((left.landmarks[0].x - left_position[0]).abs() < 1e-9);
        assert!((right.landmarks[0].x - right_position[0]).abs() < 1e-9);
    }
    let final_hands = tracker.track_detections(Vec::new());
    assert!(final_hands.is_empty());
}

#[test]
fn gesture_fixtures_classify_through_core_rules() {
    let fixtures = load_fixtures();
    let cases = [
        ("ok_hand.jpg", Gesture::Pinch),
        ("right_hands.jpg", Gesture::OpenPalm),
        ("thumb_up.jpg", Gesture::ClosedFist),
        ("pointing_up.jpg", Gesture::Point),
    ];
    for (name, expected) in cases {
        let mut tracker = cpu_tracker(TrackerConfig::default());
        let fixture = &fixtures.images[name];
        let detections: Vec<HandDetection> =
            fixture.onnx_hands.iter().map(fixture_detection).collect();
        let hands = tracker.track_detections(detections);
        assert!(!hands.is_empty(), "{name} produced no hands");
        assert!(
            hands.iter().all(|hand| hand.gesture() == expected),
            "{name} expected {expected:?}, got {:?}",
            hands.iter().map(TrackedHand::gesture).collect::<Vec<_>>()
        );
    }
}

#[test]
fn disappearing_hand_resets_tracking_state_for_next_appearance() {
    let fixtures = load_fixtures();
    let fixture = &fixtures.images["pointing_up.jpg"];
    let base = fixture_landmarks(&fixture.onnx_hands[0]);
    let mut tracker = cpu_tracker(TrackerConfig::default());
    let first_detection = fixture_detection(&fixture.onnx_hands[0]);
    let first = tracker.track_detections(vec![first_detection.clone()]);
    assert_eq!(first.len(), 1);
    let first_id = first[0].id;
    let missing = tracker.track_detections(Vec::new());
    assert!(missing.is_empty(), "hand absence must emit nothing");

    let shifted = translate_landmarks(&base, [0.65, 0.35]);
    let returning = HandDetection {
        landmarks: shifted.clone(),
        palm_bbox: [0.0, 0.0, 1.0, 1.0],
        confidence: 0.99,
        geometric_handedness: parse_hand(&fixture.onnx_hands[0].geometric_handedness),
    };
    let second = tracker.track_detections(vec![returning]);
    assert_eq!(second.len(), 1);
    assert_ne!(second[0].id, first_id, "returning hand must start fresh");
    let tip: Landmark = shifted[INDEX_TIP];
    let cursor = second[0].cursor.cursor;
    assert!(
        (cursor[0] - tip.x).abs() < 1e-9 && (cursor[1] - tip.y).abs() < 1e-9,
        "fresh smoothing must pass first sample through"
    );
}

#[test]
fn mirrored_capture_swaps_geometric_handedness() {
    let fixtures = load_fixtures();
    let fixture = &fixtures.images["pointing_up.jpg"];
    let detection = fixture_detection(&fixture.onnx_hands[0]);
    assert_eq!(detection.geometric_handedness, Hand::Left);
    let mut tracker = cpu_tracker(TrackerConfig { mirrored: true });
    let hands = tracker.track_detections(vec![detection]);
    assert_eq!(hands.len(), 1);
    assert_eq!(hands[0].hand, Hand::Right);
    assert!(HandTracker::config(&tracker).mirrored);
}

#[test]
fn failed_frame_clears_associations_before_the_next_frame() {
    let fixtures = load_fixtures();
    let fixture = &fixtures.images["pointing_up.jpg"];
    let detection = fixture_detection(&fixture.onnx_hands[0]);
    let mut tracker = cpu_tracker(TrackerConfig::default());
    let first = tracker.track_detections(vec![detection.clone()]);
    assert_eq!(first.len(), 1);
    let first_id = first[0].id;

    let malformed = Frame {
        width: 4,
        height: 4,
        rgb: vec![0_u8; 3],
        sequence: 1,
        captured_at: Instant::now(),
    };
    let error = tracker
        .detect(&malformed)
        .expect_err("malformed frame must fail");
    assert!(matches!(error, HandError::InvalidFrame { .. }));

    let recovered = tracker.track_detections(vec![detection]);
    assert_eq!(recovered.len(), 1);
    assert_ne!(recovered[0].id, first_id);
}
