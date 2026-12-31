use dixi_core::gesture::{
    CursorSample, FINGER_EXTENSION_RATIO, Gesture, HandCursorState, PINCH_OFF, PINCH_ON,
    PinchState, classify_gesture, cursor_point, dist, finger_states, pinch_strength,
};
use dixi_core::landmarks::{
    INDEX_MCP, INDEX_TIP, LANDMARK_COUNT, Landmark, MIDDLE_MCP, MIDDLE_TIP, PINKY_MCP, PINKY_TIP,
    RING_MCP, RING_TIP, THUMB_MCP, THUMB_TIP, WRIST,
};

const WRIST_POS: (f64, f64) = (0.5, 0.8);
const INDEX_MCP_POS: (f64, f64) = (0.55, 0.65);

fn base_landmarks() -> Vec<Landmark> {
    let mut pts: Vec<Landmark> = (0..LANDMARK_COUNT)
        .map(|i| {
            let i = i as f64;
            Landmark::new(0.5 + i * 0.005, 0.8 - i * 0.02, 0.0)
        })
        .collect();
    pts[WRIST] = Landmark::new(WRIST_POS.0, WRIST_POS.1, 0.0);
    pts[INDEX_MCP] = Landmark::new(INDEX_MCP_POS.0, INDEX_MCP_POS.1, 0.0);
    pts
}

fn hand_size() -> f64 {
    (INDEX_MCP_POS.0 - WRIST_POS.0).hypot(INDEX_MCP_POS.1 - WRIST_POS.1)
}

/// Base landmarks with thumb and index tips set to a given tip distance ratio.
fn landmarks_with_tip_ratio(ratio: f64) -> Vec<Landmark> {
    let mut lm = base_landmarks();
    let d = ratio * hand_size();
    lm[THUMB_TIP] = Landmark::new(0.6, 0.6, 0.0);
    lm[INDEX_TIP] = Landmark::new(0.6 + d, 0.6, 0.0);
    lm
}

/// Hand used for gesture classification: wrist at (0.5, 0.9), every MCP at (0.6, 0.9),
/// thumb tip far from the index so pinch strength is zero.
fn classify_hand() -> Vec<Landmark> {
    let mut lm = vec![Landmark::new(0.5, 0.9, 0.0); LANDMARK_COUNT];
    for mcp in [THUMB_MCP, INDEX_MCP, MIDDLE_MCP, RING_MCP, PINKY_MCP] {
        lm[mcp] = Landmark::new(0.6, 0.9, 0.0);
    }
    lm[WRIST] = Landmark::new(0.5, 0.9, 0.0);
    lm[THUMB_TIP] = Landmark::new(0.3, 0.4, 0.0);
    for tip in [INDEX_TIP, MIDDLE_TIP, RING_TIP, PINKY_TIP] {
        lm[tip] = Landmark::new(0.6, 0.9, 0.0);
    }
    lm
}

fn set_extended(lm: &mut [Landmark], tip: usize, mcp: usize, extended: bool) {
    lm[tip] = if extended {
        Landmark::new(0.63, 0.9, 0.0)
    } else {
        lm[mcp]
    };
}

#[test]
fn pinch_strength_hits_bounds() {
    assert!((pinch_strength(&landmarks_with_tip_ratio(0.25)) - 1.0).abs() < 1e-12);
    assert!(pinch_strength(&landmarks_with_tip_ratio(1.0)).abs() < 1e-12);
    assert!((pinch_strength(&landmarks_with_tip_ratio(0.05)) - 1.0).abs() < 1e-12);
    assert!(pinch_strength(&landmarks_with_tip_ratio(2.0)).abs() < 1e-12);
}

#[test]
fn pinch_strength_zero_when_hand_size_zero() {
    let mut lm = base_landmarks();
    lm[INDEX_MCP] = lm[WRIST];
    assert!(pinch_strength(&lm).abs() < 1e-12);
}

#[test]
fn hysteresis_follows_thresholds() {
    let mut state = PinchState::new();
    assert!(!state.update(0.75), "0.75 does not enter from idle");
    assert!(!state.update(PINCH_ON), "0.82 exactly does not enter");
    assert!(state.update(0.85), "0.85 enters");
    assert!(state.update(0.75), "0.75 stays pinched");
    assert!(!state.update(PINCH_OFF), "0.70 exactly releases");
    assert!(!state.update(0.68), "0.68 is released");
    assert!(!state.is_pinching());
}

#[test]
fn finger_extension_boundary_uses_ratio() {
    assert!((FINGER_EXTENSION_RATIO - 1.15).abs() < 1e-12);
    let mut lm = classify_hand();
    lm[INDEX_TIP] = Landmark::new(0.62, 0.9, 0.0); // 1.2x MCP distance
    assert!(finger_states(&lm).index);
    lm[INDEX_TIP] = Landmark::new(0.61, 0.9, 0.0); // 1.1x MCP distance
    assert!(!finger_states(&lm).index);
}

#[test]
fn gesture_classification_from_fingers_and_pinch() {
    let mut state = PinchState::new();

    let neutral = classify_hand();
    assert_eq!(classify_gesture(&neutral, &mut state), Gesture::ClosedFist);

    let mut pointing = classify_hand();
    set_extended(&mut pointing, INDEX_TIP, INDEX_MCP, true);
    assert_eq!(classify_gesture(&pointing, &mut state), Gesture::Point);

    let mut two_fingers = classify_hand();
    set_extended(&mut two_fingers, INDEX_TIP, INDEX_MCP, true);
    set_extended(&mut two_fingers, MIDDLE_TIP, MIDDLE_MCP, true);
    assert_eq!(classify_gesture(&two_fingers, &mut state), Gesture::None);

    let mut open = classify_hand();
    set_extended(&mut open, INDEX_TIP, INDEX_MCP, true);
    set_extended(&mut open, MIDDLE_TIP, MIDDLE_MCP, true);
    set_extended(&mut open, RING_TIP, RING_MCP, true);
    set_extended(&mut open, PINKY_TIP, PINKY_MCP, true);
    assert_eq!(classify_gesture(&open, &mut state), Gesture::OpenPalm);

    let mut pinched_open = open.clone();
    pinched_open[THUMB_TIP] = Landmark::new(0.6, 0.9, 0.0);
    pinched_open[INDEX_TIP] = Landmark::new(0.6, 0.9, 0.0);
    let mut fresh = PinchState::new();
    assert_eq!(classify_gesture(&pinched_open, &mut fresh), Gesture::Pinch);
}

#[test]
fn cursor_point_switches_on_pinch() {
    let mut lm = base_landmarks();
    lm[INDEX_TIP] = Landmark::new(0.42, 0.33, 0.0);
    let point = cursor_point(&lm, Gesture::Point);
    assert!((point[0] - 0.42).abs() < 1e-12);
    assert!((point[1] - 0.33).abs() < 1e-12);

    lm[THUMB_TIP] = Landmark::new(0.4, 0.4, 0.0);
    lm[INDEX_TIP] = Landmark::new(0.5, 0.4, 0.0);
    let pinch = cursor_point(&lm, Gesture::Pinch);
    assert!((pinch[0] - 0.45).abs() < 1e-12);
    assert!((pinch[1] - 0.4).abs() < 1e-12);
}

fn cursor_sample(state: &mut HandCursorState, lm: &[Landmark]) -> CursorSample {
    state.update(lm).expect("sample")
}

#[test]
fn lost_hand_resets_smoothing_and_pinch() {
    let mut state = HandCursorState::new();
    let touching = landmarks_with_tip_ratio(0.0);
    let first = cursor_sample(&mut state, &touching);
    assert_eq!(first.gesture, Gesture::Pinch);
    assert!((first.pinch_strength - 1.0).abs() < 1e-12);

    let overlapping = landmarks_with_tip_ratio(0.4375); // strength 0.75: between off and on
    assert!((pinch_strength(&overlapping) - 0.75).abs() < 1e-9);
    let held = cursor_sample(&mut state, &overlapping);
    assert_eq!(held.gesture, Gesture::Pinch, "hysteresis keeps the pinch");
    let raw_index_tip = [overlapping[INDEX_TIP].x, overlapping[INDEX_TIP].y];
    assert!(dist(&overlapping[INDEX_TIP], &overlapping[THUMB_TIP]) > 0.0);
    assert!(
        (held.cursor[0] - raw_index_tip[0]).abs() > 1e-6,
        "smoothed cursor differs from the raw anchor while pinched"
    );

    state.reset();
    let fresh = cursor_sample(&mut state, &overlapping);
    assert_ne!(fresh.gesture, Gesture::Pinch, "pinch state was cleared");
    assert!((fresh.cursor[0] - raw_index_tip[0]).abs() < 1e-12);
    assert!((fresh.cursor[1] - raw_index_tip[1]).abs() < 1e-12);
}
