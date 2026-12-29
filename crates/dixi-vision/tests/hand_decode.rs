mod hand_fixtures;

use dixi_vision::hand::palm::{ANCHOR_COUNT, anchors, decode_palm};
use dixi_vision::{HandError, PALM_NMS_THRESHOLD, PALM_SCORE_THRESHOLD, TrackerConfig};

use hand_fixtures::{cpu_tracker, load_fixtures, load_frame, nearest_fixture_hand};

#[test]
fn fixture_palm_boxes_match_expected_within_one_pixel() {
    let fixtures = load_fixtures();
    let mut tracker = cpu_tracker(TrackerConfig::default());
    for (name, fixture) in &fixtures.images {
        tracker.reset();
        let frame = load_frame(name);
        let hands = tracker
            .detect(&frame)
            .unwrap_or_else(|error| panic!("detect {name}: {error}"));
        assert_eq!(hands.len(), fixture.onnx_hands.len(), "{name} hand count");
        for tracked in &hands {
            let wrist = [tracked.landmarks[0].x, tracked.landmarks[0].y];
            let expected = nearest_fixture_hand(fixture, wrist);
            let max_difference = tracked
                .palm_bbox
                .iter()
                .zip(expected.palm_bbox.iter())
                .map(|(actual, expected)| (actual - expected).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_difference <= 1.0,
                "{name} palm box differs by {max_difference} px"
            );
        }
    }
}

fn synthetic_outputs() -> (Vec<f32>, Vec<f32>, Vec<usize>) {
    let mut boxes = vec![0.0_f32; ANCHOR_COUNT * 18];
    let mut scores = vec![-10.0_f32; ANCHOR_COUNT];
    let high = [0_usize, 1, 2015];
    for index in high {
        scores[index] = 5.0;
        let offset = index * 18;
        boxes[offset] = 0.0;
        boxes[offset + 1] = 0.0;
        boxes[offset + 2] = 6.0;
        boxes[offset + 3] = 6.0;
    }
    scores[10] = -0.1;
    (boxes, scores, high.to_vec())
}

#[test]
fn overlapping_duplicate_boxes_collapse_to_one_and_low_scores_drop() {
    let (boxes, scores, high) = synthetic_outputs();
    assert_eq!(anchors().len(), ANCHOR_COUNT);
    let candidates = decode_palm(
        &boxes,
        &scores,
        640,
        480,
        [0.0, 0.0],
        PALM_SCORE_THRESHOLD,
        PALM_NMS_THRESHOLD,
    )
    .unwrap_or_else(|error| panic!("decode: {error}"));
    assert_eq!(candidates.len(), 2, "duplicate anchor boxes must collapse");
    assert!(candidates.iter().all(|candidate| candidate.score > 0.99));
    for candidate in &candidates {
        let width = candidate.bbox[2] - candidate.bbox[0];
        let height = candidate.bbox[3] - candidate.bbox[1];
        assert!((width - 20.0).abs() < 0.1, "width {width}");
        assert!((height - 20.0).abs() < 0.1, "height {height}");
    }
    let first = anchors()[high[0]];
    let last = anchors()[high[2]];
    assert!((candidates[0].bbox[0] - (first[0] * 640.0 - 10.0)).abs() < 0.1);
    assert!((candidates[1].bbox[0] - (last[0] * 640.0 - 10.0)).abs() < 0.1);
    assert!(candidates.iter().all(|candidate| candidate.bbox[0] > 0.0));
}

#[test]
fn palm_decode_rejects_wrong_tensor_sizes() {
    let error = decode_palm(
        &[0.0; 5],
        &[0.0; ANCHOR_COUNT],
        640,
        480,
        [0.0, 0.0],
        PALM_SCORE_THRESHOLD,
        PALM_NMS_THRESHOLD,
    )
    .unwrap_err();
    assert!(matches!(error, HandError::InvalidOutput { .. }));
    let error = decode_palm(
        &[0.0; ANCHOR_COUNT * 18],
        &[0.0; 3],
        640,
        480,
        [0.0, 0.0],
        PALM_SCORE_THRESHOLD,
        PALM_NMS_THRESHOLD,
    )
    .unwrap_err();
    assert!(matches!(error, HandError::InvalidOutput { .. }));
}
