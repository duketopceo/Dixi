use dixi_core::smooth::{DEFAULT_ALPHA, DEFAULT_OUTLIER_THRESHOLD, PositionSmoother};

#[test]
fn defaults_match_legacy() {
    assert!((DEFAULT_ALPHA - 0.35).abs() < 1e-12);
    assert!((DEFAULT_OUTLIER_THRESHOLD - 0.25).abs() < 1e-12);
}

#[test]
fn first_point_passes_through() {
    let mut smoother = PositionSmoother::new();
    assert_eq!(smoother.smooth(0.5, 0.5), [0.5, 0.5]);
    assert_eq!(smoother.last(), Some([0.5, 0.5]));
}

#[test]
fn moves_35_percent_closer_in_one_step() {
    let mut smoother = PositionSmoother::new();
    smoother.smooth(0.0, 0.0);
    let out = smoother.smooth(0.2, 0.0);
    assert!((out[0] - 0.07).abs() < 1e-12);
    assert!(out[1].abs() < 1e-12);
}

#[test]
fn rejects_jumps_over_threshold() {
    let mut smoother = PositionSmoother::new();
    smoother.smooth(0.5, 0.5);
    let out = smoother.smooth(1.0, 0.5);
    assert_eq!(out, [0.5, 0.5]);
    // A jump exactly at the threshold still passes.
    let at_threshold = smoother.smooth(0.75, 0.5);
    assert!((at_threshold[0] - (0.35 * 0.75 + 0.65 * 0.5)).abs() < 1e-12);
}

#[test]
fn reset_clears_state() {
    let mut smoother = PositionSmoother::with_params(0.5, 0.25);
    smoother.smooth(0.5, 0.5);
    smoother.reset();
    assert_eq!(smoother.last(), None);
    assert_eq!(smoother.smooth(0.9, 0.9), [0.9, 0.9]);
}
