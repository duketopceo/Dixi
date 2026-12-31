//! Bounding box, key points, and head pose derived from face landmarks.

use dixi_core::landmarks::Landmark;
use dixi_core::scene::{FaceBoundingBox, FaceKeyPoints, HeadPose};

use super::landmark::{
    LEFT_EYE_LANDMARK, MOUTH_CENTER_LANDMARK, NOSE_TIP_LANDMARK, RIGHT_EYE_LANDMARK,
};

/// Bounding box over all normalized face landmarks.
pub(crate) fn bounding_box(landmarks: &[Landmark]) -> FaceBoundingBox {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for landmark in landmarks {
        min_x = min_x.min(landmark.x);
        min_y = min_y.min(landmark.y);
        max_x = max_x.max(landmark.x);
        max_y = max_y.max(landmark.y);
    }
    FaceBoundingBox {
        x_min: min_x,
        y_min: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

/// Key points selected from the 478 landmarks using legacy indices.
pub(crate) fn key_points(landmarks: &[Landmark]) -> FaceKeyPoints {
    let point = |index: usize| [landmarks[index].x, landmarks[index].y];
    FaceKeyPoints {
        left_eye: point(LEFT_EYE_LANDMARK),
        right_eye: point(RIGHT_EYE_LANDMARK),
        nose_tip: point(NOSE_TIP_LANDMARK),
        mouth_center: point(MOUTH_CENTER_LANDMARK),
    }
}

/// Legacy head pose: eye-line roll and nose offset from the eye midpoint.
///
/// Positive tilt slopes down toward image right. Positive turn places the nose
/// tip right of the eye-line midpoint.
pub(crate) fn head_pose(landmarks: &[Landmark]) -> HeadPose {
    let left = landmarks[LEFT_EYE_LANDMARK];
    let right = landmarks[RIGHT_EYE_LANDMARK];
    let nose = landmarks[NOSE_TIP_LANDMARK];
    let eye_dx = right.x - left.x;
    let eye_dy = right.y - left.y;
    let tilt_degrees = eye_dy.atan2(eye_dx).to_degrees();
    let eye_midpoint_x = (left.x + right.x) / 2.0;
    let turn_degrees = (nose.x - eye_midpoint_x) * 30.0;
    HeadPose {
        tilt_degrees,
        turn_degrees,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::landmark::FACE_LANDMARK_COUNT;

    fn landmarks_with(left: [f64; 2], right: [f64; 2], nose: [f64; 2]) -> Vec<Landmark> {
        let mut landmarks = vec![Landmark::new(0.0, 0.0, 0.0); FACE_LANDMARK_COUNT];
        landmarks[LEFT_EYE_LANDMARK] = Landmark::new(left[0], left[1], 0.0);
        landmarks[RIGHT_EYE_LANDMARK] = Landmark::new(right[0], right[1], 0.0);
        landmarks[NOSE_TIP_LANDMARK] = Landmark::new(nose[0], nose[1], 0.0);
        landmarks[MOUTH_CENTER_LANDMARK] = Landmark::new(0.5, 0.7, 0.0);
        landmarks
    }

    #[test]
    fn positive_pose_matches_legacy_conventions() {
        let landmarks = landmarks_with([0.4, 0.4], [0.6, 0.5], [0.55, 0.5]);
        let pose = head_pose(&landmarks);
        let expected_tilt = (0.1_f64).atan2(0.2).to_degrees();
        assert!((pose.tilt_degrees - expected_tilt).abs() < 1e-12);
        assert!((pose.turn_degrees - 1.5).abs() < 1e-12);
    }

    #[test]
    fn negative_pose_flips_signs() {
        let landmarks = landmarks_with([0.4, 0.5], [0.6, 0.4], [0.45, 0.5]);
        let pose = head_pose(&landmarks);
        assert!(pose.tilt_degrees < 0.0);
        assert!(pose.turn_degrees < 0.0);
    }

    #[test]
    fn geometry_uses_min_max_and_legacy_indices() {
        let landmarks = landmarks_with([0.4, 0.4], [0.6, 0.5], [0.55, 0.45]);
        let bbox = bounding_box(&landmarks);
        assert_eq!(bbox.x_min, 0.0);
        assert_eq!(bbox.y_min, 0.0);
        assert_eq!(bbox.width, 0.6);
        assert_eq!(bbox.height, 0.7);
        let points = key_points(&landmarks);
        assert_eq!(points.left_eye, [0.4, 0.4]);
        assert_eq!(points.right_eye, [0.6, 0.5]);
        assert_eq!(points.nose_tip, [0.55, 0.45]);
        assert_eq!(points.mouth_center, [0.5, 0.7]);
    }
}
