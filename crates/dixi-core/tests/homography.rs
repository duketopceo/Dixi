use dixi_core::homography::{
    Homography, Point2, apply_homography, compute_homography, reprojection_error, validate_corners,
};
use proptest::prelude::*;

const UNIT_SQUARE: [Point2; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
const QUAD: [Point2; 4] = [[0.2, 0.15], [0.8, 0.1], [0.85, 0.9], [0.15, 0.85]];

fn assert_close(actual: f64, expected: f64, tol: f64) {
    assert!(
        (actual - expected).abs() <= tol,
        "expected {expected}, got {actual} (tol {tol})"
    );
}

fn assert_point_close(actual: Point2, expected: Point2, tol: f64) {
    assert_close(actual[0], expected[0], tol);
    assert_close(actual[1], expected[1], tol);
}

#[test]
fn identity_corners_yield_identity_matrix() {
    let h = compute_homography(&UNIT_SQUARE, &UNIT_SQUARE).expect("identity homography");
    let expected: Homography = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    for (a, e) in h.iter().zip(expected) {
        assert_close(*a, e, 1e-9);
    }
}

#[test]
fn corners_map_to_targets_within_tolerance() {
    let h = compute_homography(&QUAD, &UNIT_SQUARE).expect("homography");
    for (src, dst) in QUAD.iter().zip(UNIT_SQUARE) {
        let out = apply_homography(&h, src[0], src[1]).expect("finite mapping");
        assert_point_close(out, dst, 1e-9);
    }
    let err = reprojection_error(&h, &QUAD, &UNIT_SQUARE).expect("error");
    assert!(err < 1e-9, "reprojection error {err}");
}

#[test]
fn interior_point_maps_near_center() {
    let h = compute_homography(&QUAD, &UNIT_SQUARE).expect("homography");
    let cx = f64::midpoint(QUAD[0][0], QUAD[2][0]);
    let cy = f64::midpoint(QUAD[0][1], QUAD[2][1]);
    let out = apply_homography(&h, cx, cy).expect("finite mapping");
    assert!(out[0] > 0.3 && out[0] < 0.7, "x = {}", out[0]);
    assert!(out[1] > 0.3 && out[1] < 0.7, "y = {}", out[1]);
}

#[test]
fn inverse_mapping_round_trips() {
    let forward = compute_homography(&QUAD, &UNIT_SQUARE).expect("forward");
    let backward = compute_homography(&UNIT_SQUARE, &QUAD).expect("backward");
    let p = apply_homography(&forward, QUAD[1][0], QUAD[1][1]).expect("forward point");
    let back = apply_homography(&backward, p[0], p[1]).expect("backward point");
    assert_point_close(back, QUAD[1], 1e-9);
}

#[test]
fn rejects_degenerate_inputs() {
    let duplicate: [Point2; 4] = [[0.5, 0.5], [0.5, 0.5], [0.9, 0.9], [0.1, 0.9]];
    assert!(compute_homography(&duplicate, &UNIT_SQUARE).is_none());

    let overlapping: [Point2; 4] = [[0.5, 0.5], [0.505, 0.5], [0.9, 0.1], [0.1, 0.9]];
    assert!(!validate_corners(&overlapping));

    let collinear: [Point2; 4] = [[0.1, 0.5], [0.3, 0.5], [0.7, 0.5], [0.9, 0.5]];
    assert!(!validate_corners(&collinear));
    assert!(compute_homography(&collinear, &UNIT_SQUARE).is_none());

    assert!(compute_homography(&QUAD[..3], &UNIT_SQUARE).is_none());
    assert!(compute_homography(&QUAD, &UNIT_SQUARE[..3]).is_none());
}

#[test]
fn apply_rejects_near_zero_w() {
    let degenerate: Homography = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    assert!(apply_homography(&degenerate, 0.5, 0.5).is_none());
    let tiny_w: Homography = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1e-11];
    assert!(apply_homography(&tiny_w, 0.5, 0.5).is_none());
}

fn quad_strategy() -> impl Strategy<Value = [Point2; 4]> {
    (
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        -0.02..0.02_f64,
        0.15..0.35_f64,
        0.15..0.35_f64,
    )
        .prop_map(|(j0, j1, j2, j3, j4, j5, j6, j7, half_w, half_h)| {
            let cx = 0.5;
            let cy = 0.5;
            [
                [
                    cx - half_w + j0 * half_w * 0.2,
                    cy - half_h + j1 * half_h * 0.2,
                ],
                [
                    cx + half_w + j2 * half_w * 0.2,
                    cy - half_h + j3 * half_h * 0.2,
                ],
                [
                    cx + half_w + j4 * half_w * 0.2,
                    cy + half_h + j5 * half_h * 0.2,
                ],
                [
                    cx - half_w + j6 * half_w * 0.2,
                    cy + half_h + j7 * half_h * 0.2,
                ],
            ]
        })
}

proptest! {
    #[test]
    fn random_quads_round_trip_through_inverse(quad in quad_strategy(), p in (0.1..0.9_f64, 0.1..0.9_f64)) {
        prop_assume!(validate_corners(&quad));
        let forward = compute_homography(&quad, &UNIT_SQUARE).expect("forward");
        let backward = compute_homography(&UNIT_SQUARE, &quad).expect("backward");
        let mapped = apply_homography(&forward, p.0, p.1).expect("mapped");
        let back = apply_homography(&backward, mapped[0], mapped[1]).expect("back");
        prop_assert!((back[0] - p.0).abs() < 1e-6, "x {} -> {}", p.0, back[0]);
        prop_assert!((back[1] - p.1).abs() < 1e-6, "y {} -> {}", p.1, back[1]);
    }

    #[test]
    fn random_quads_map_their_corners_exactly(quad in quad_strategy()) {
        prop_assume!(validate_corners(&quad));
        let h = compute_homography(&quad, &UNIT_SQUARE).expect("homography");
        for (src, dst) in quad.iter().zip(UNIT_SQUARE) {
            let out = apply_homography(&h, src[0], src[1]).expect("mapped");
            prop_assert!((out[0] - dst[0]).abs() < 1e-6);
            prop_assert!((out[1] - dst[1]).abs() < 1e-6);
        }
    }
}
