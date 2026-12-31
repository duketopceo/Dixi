use dixi_core::gesture::Gesture;
use dixi_core::homography::Point2;
use dixi_core::scene::{CursorState, Hand, Scene, SceneFrame};
use dixi_core::scenes::draw::{DrawScene, HAND_COLOR_LEFT, HAND_COLOR_RIGHT, JITTER_CUTOFF};
use dixi_core::scenes::shapes::{GRAB_THRESHOLD, SHAPE_RADIUS, ShapesScene};

fn cursor(hand: Hand, x: f64, y: f64, gesture: Gesture) -> CursorState {
    CursorState {
        hand,
        position: [x, y],
        pinching: gesture == Gesture::Pinch,
        gesture,
    }
}

fn step<'a>(cursors: &'a [CursorState], dt: f64) -> SceneFrame<'a> {
    SceneFrame {
        cursors,
        face: None,
        dt_secs: dt,
    }
}

#[test]
fn pinch_starts_and_extends_a_stroke_dropping_jitter() {
    let mut scene = DrawScene::new();
    let first = scene.reduce(&step(
        &[cursor(Hand::Right, 0.2, 0.2, Gesture::Pinch)],
        0.016,
    ));
    assert_eq!(first.strokes.len(), 1);
    assert_eq!(first.strokes[0].width, 6.0);
    assert_eq!(first.strokes[0].points.len(), 1);

    let tiny = JITTER_CUTOFF * 0.5;
    scene.reduce(&step(
        &[cursor(Hand::Right, 0.2 + tiny, 0.2, Gesture::Pinch)],
        0.016,
    ));
    let moved = scene.reduce(&step(
        &[cursor(Hand::Right, 0.3, 0.25, Gesture::Pinch)],
        0.016,
    ));
    assert_eq!(moved.strokes[0].points.len(), 2);
    assert!((moved.strokes[0].points[1].x - 0.3).abs() < 1e-12);
}

#[test]
fn single_point_is_a_dot_and_open_hand_ends_the_stroke() {
    let mut scene = DrawScene::new();
    let model = scene.reduce(&step(
        &[cursor(Hand::Right, 0.2, 0.2, Gesture::Pinch)],
        0.016,
    ));
    assert_eq!(model.strokes[0].points.len(), 1);
    scene.reduce(&step(
        &[cursor(Hand::Right, 0.2, 0.2, Gesture::OpenPalm)],
        0.016,
    ));
    let model = scene.reduce(&step(
        &[cursor(Hand::Right, 0.5, 0.5, Gesture::Pinch)],
        0.016,
    ));
    assert_eq!(model.strokes.len(), 2);
    assert_ne!(model.strokes[0].points[0].x, model.strokes[1].points[0].x);
}

#[test]
fn fist_clears_strokes_for_both_hands() {
    let mut scene = DrawScene::new();
    scene.reduce(&step(
        &[
            cursor(Hand::Left, 0.1, 0.1, Gesture::Pinch),
            cursor(Hand::Right, 0.9, 0.9, Gesture::Pinch),
        ],
        0.016,
    ));
    let model = scene.reduce(&step(
        &[
            cursor(Hand::Left, 0.1, 0.1, Gesture::Pinch),
            cursor(Hand::Right, 0.9, 0.9, Gesture::ClosedFist),
        ],
        0.016,
    ));
    assert!(model.strokes.is_empty());
}

#[test]
fn two_hands_use_distinct_colors() {
    let mut scene = DrawScene::new();
    let model = scene.reduce(&step(
        &[
            cursor(Hand::Left, 0.2, 0.2, Gesture::Pinch),
            cursor(Hand::Right, 0.8, 0.8, Gesture::Pinch),
        ],
        0.016,
    ));
    assert_eq!(model.strokes.len(), 2);
    assert_eq!(model.strokes[0].color, HAND_COLOR_LEFT);
    assert_eq!(model.strokes[1].color, HAND_COLOR_RIGHT);
}

#[test]
fn shapes_grab_inside_threshold_and_preserve_offset_while_dragging() {
    let mut scene = ShapesScene::new();
    let offset = GRAB_THRESHOLD * 0.5;
    let model = scene.reduce(&step(
        &[cursor(Hand::Right, 0.3 + offset, 0.4, Gesture::Pinch)],
        0.016,
    ));
    assert_eq!(model.grabbed, vec!["a".to_string()]);
    assert_eq!(model.shapes[0].pulse, 1.0);
    let start = model.shapes[0].position;
    let model = scene.reduce(&step(
        &[cursor(Hand::Right, 0.5 + offset, 0.5, Gesture::Pinch)],
        0.016,
    ));
    assert!((model.shapes[0].position[0] - (start[0] + 0.2)).abs() < 1e-12);
    assert!((model.shapes[0].position[1] - (start[1] + 0.1)).abs() < 1e-12);
    let model = scene.reduce(&step(
        &[cursor(Hand::Right, 0.5 + offset, 0.5, Gesture::OpenPalm)],
        0.016,
    ));
    assert!(model.grabbed.is_empty());
    assert_eq!(SHAPE_RADIUS, 0.07);
}

#[test]
fn second_hand_pinch_scales_with_distance_ratio_and_pulse_decays() {
    let mut scene = ShapesScene::new();
    let grab = cursor(Hand::Left, 0.3, 0.4, Gesture::Pinch);
    let second = cursor(Hand::Right, 0.5, 0.4, Gesture::Pinch);
    scene.reduce(&step(&[grab, second], 0.016));
    let doubled = cursor(Hand::Right, 0.7, 0.4, Gesture::Pinch);
    let model = scene.reduce(&step(&[grab, doubled], 0.5));
    assert!((model.shapes[0].scale - 2.0).abs() < 1e-9);
    let mut clock = 0.0;
    let mut model = model;
    while clock < 0.5 {
        model = scene.reduce(&step(&[grab, doubled], 0.1));
        clock += 0.1;
    }
    assert_eq!(model.shapes[0].pulse, 0.0);
}

#[test]
fn pinch_outside_grab_radius_grabs_nothing() {
    let mut scene = ShapesScene::new();
    let model = scene.reduce(&step(
        &[cursor(Hand::Right, 0.5, 0.2, Gesture::Pinch)],
        0.016,
    ));
    assert!(model.grabbed.is_empty());
}

#[test]
fn switching_scenes_retains_draw_and_missing_hand_hides_cursor() {
    let mut draw = DrawScene::new();
    let mut shapes = ShapesScene::new();
    draw.reduce(&step(
        &[cursor(Hand::Right, 0.3, 0.3, Gesture::Pinch)],
        0.016,
    ));
    shapes.reduce(&step(
        &[cursor(Hand::Right, 0.3, 0.4, Gesture::OpenPalm)],
        0.016,
    ));
    let model = draw.reduce(&step(
        &[cursor(Hand::Right, 0.4, 0.3, Gesture::Pinch)],
        0.016,
    ));
    assert_eq!(model.strokes.len(), 1);
    assert_eq!(model.strokes[0].points.len(), 2);
    let model = shapes.reduce(&step(&[], 0.016));
    assert!(model.cursors.is_empty());
    let _: Point2 = [0.0, 0.0];
}
