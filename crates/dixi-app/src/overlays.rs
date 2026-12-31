//! Geometry helpers for debug overlays. Coordinates are normalized projector units.

use dixi_core::homography::Point2;
use dixi_core::landmarks::Landmark;

/// Hand skeleton connections used when the connections overlay is enabled.
pub const HAND_CONNECTIONS: [(usize, usize); 21] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 4),
    (0, 5),
    (5, 6),
    (6, 7),
    (7, 8),
    (5, 9),
    (9, 10),
    (10, 11),
    (11, 12),
    (9, 13),
    (13, 14),
    (14, 15),
    (15, 16),
    (13, 17),
    (17, 18),
    (18, 19),
    (19, 20),
    (0, 17),
];

/// Converts normalized landmarks to canvas space.
#[must_use]
pub fn scaled(landmarks: &[Landmark], width: f32, height: f32) -> Vec<[f32; 2]> {
    landmarks
        .iter()
        .map(|point| [point.x as f32 * width, point.y as f32 * height])
        .collect()
}

/// Returns endpoint pairs for hand skeleton segments.
#[must_use]
pub fn connection_segments(points: &[[f32; 2]]) -> Vec<([f32; 2], [f32; 2])> {
    HAND_CONNECTIONS
        .iter()
        .filter_map(|&(a, b)| Some((*points.get(a)?, *points.get(b)?)))
        .collect()
}

/// Builds a calibration marker crosshair in canvas space.
#[must_use]
pub fn crosshair(center: Point2, width: f32, height: f32, radius: f32) -> ([f32; 2], [f32; 2]) {
    let x = center[0] as f32 * width;
    let y = center[1] as f32 * height;
    ([x - radius, y], [x + radius, y])
}

/// Homography grid line endpoints for a normalized rectangle.
#[must_use]
pub fn grid_lines(divisions: usize, width: f32, height: f32) -> Vec<([f32; 2], [f32; 2])> {
    let divisions = divisions.max(1);
    let mut lines = Vec::new();
    for i in 1..divisions {
        let fraction = i as f32 / divisions as f32;
        lines.push(([fraction * width, 0.0], [fraction * width, height]));
        lines.push(([0.0, fraction * height], [width, fraction * height]));
    }
    lines
}
