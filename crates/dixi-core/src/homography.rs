//! Four-point homography: camera image space `[0,1]` to projector space `[0,1]`.
//!
//! Normalized Direct Linear Transform, ported verbatim from the legacy
//! `homography.ts` module and its Python ancestor.

use serde::{Deserialize, Serialize};

/// A normalized 2D point.
pub type Point2 = [f64; 2];
/// A 3x3 homography in row-major order.
pub type Homography = [f64; 9];

/// Corners needed for a homography.
pub const NUM_CORNERS: usize = 4;
/// Two corners closer than this are treated as duplicates.
pub const MIN_CORNER_DISTANCE: f64 = 0.01;
/// Cross products below this count as collinear.
pub const COLLINEAR_CROSS: f64 = 1e-4;
/// Pivot magnitudes and projection denominators below this are degenerate.
const EPSILON: f64 = 1e-10;

/// Serialized calibration points, camera space to projector space.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PointPair {
    pub camera: Point2,
    pub projector: Point2,
}

fn dist(a: Point2, b: Point2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Rejects overlapping corners and four collinear points.
#[must_use]
pub fn validate_corners(points: &[Point2]) -> bool {
    if points.len() != NUM_CORNERS {
        return false;
    }
    for i in 0..NUM_CORNERS {
        for j in (i + 1)..NUM_CORNERS {
            if dist(points[i], points[j]) < MIN_CORNER_DISTANCE {
                return false;
            }
        }
    }
    let cross = |u: Point2, v: Point2| u[0] * v[1] - u[1] * v[0];
    let base = points[0];
    let v1 = [points[1][0] - base[0], points[1][1] - base[1]];
    let v2 = [points[2][0] - base[0], points[2][1] - base[1]];
    let v3 = [points[3][0] - base[0], points[3][1] - base[1]];
    !(cross(v1, v2).abs() < COLLINEAR_CROSS && cross(v1, v3).abs() < COLLINEAR_CROSS)
}

fn solve_linear_system(mut a: [[f64; 8]; 8], mut b: [f64; 8]) -> Option<[f64; 8]> {
    for col in 0..8 {
        let mut pivot = col;
        for row in (col + 1)..8 {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() < EPSILON {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        for row in (col + 1)..8 {
            let factor = a[row][col] / a[col][col];
            for k in col..8 {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0; 8];
    for row in (0..8).rev() {
        let mut sum = b[row];
        for k in (row + 1)..8 {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Some(x)
}

fn normalize_points(points: &[Point2; NUM_CORNERS]) -> ([Point2; NUM_CORNERS], Homography) {
    let n = NUM_CORNERS as f64;
    let cx = points.iter().map(|p| p[0]).sum::<f64>() / n;
    let cy = points.iter().map(|p| p[1]).sum::<f64>() / n;
    let mean_dist = points
        .iter()
        .map(|p| (p[0] - cx).hypot(p[1] - cy))
        .sum::<f64>()
        / n;
    let scale = if mean_dist > EPSILON {
        std::f64::consts::SQRT_2 / mean_dist
    } else {
        1.0
    };
    let normalized = points.map(|p| [(p[0] - cx) * scale, (p[1] - cy) * scale]);
    let t = [
        scale,
        0.0,
        -scale * cx,
        0.0,
        scale,
        -scale * cy,
        0.0,
        0.0,
        1.0,
    ];
    (normalized, t)
}

fn mat_mul3(a: &Homography, b: &Homography) -> Homography {
    let mut out = [0.0; 9];
    for r in 0..3 {
        for c in 0..3 {
            for k in 0..3 {
                out[r * 3 + c] += a[r * 3 + k] * b[k * 3 + c];
            }
        }
    }
    out
}

fn invert3x3(m: &Homography) -> Option<Homography> {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let big_a = e * i - f * h;
    let big_b = c * h - b * i;
    let big_c = b * f - c * e;
    let det = a * big_a + d * big_b + g * big_c;
    if det.abs() < EPSILON {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        big_a * inv,
        big_b * inv,
        big_c * inv,
        (f * g - d * i) * inv,
        (a * i - c * g) * inv,
        (c * d - a * f) * inv,
        (d * h - e * g) * inv,
        (b * g - a * h) * inv,
        (a * e - b * d) * inv,
    ])
}

/// Computes the homography mapping `src` corners onto `dst` corners.
///
/// Returns `None` for wrong counts, degenerate corners, or a singular system.
#[must_use]
pub fn compute_homography(src: &[Point2], dst: &[Point2]) -> Option<Homography> {
    if src.len() != NUM_CORNERS || dst.len() != NUM_CORNERS {
        return None;
    }
    if !validate_corners(src) || !validate_corners(dst) {
        return None;
    }
    let src_arr: [Point2; NUM_CORNERS] = [src[0], src[1], src[2], src[3]];
    let dst_arr: [Point2; NUM_CORNERS] = [dst[0], dst[1], dst[2], dst[3]];

    let (norm_src, t_src) = normalize_points(&src_arr);
    let (norm_dst, t_dst) = normalize_points(&dst_arr);

    let mut rows = [[0.0; 8]; 8];
    let mut rhs = [0.0; 8];
    for i in 0..NUM_CORNERS {
        let [x, y] = norm_src[i];
        let [u, v] = norm_dst[i];
        rows[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y];
        rhs[2 * i] = u;
        rows[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y];
        rhs[2 * i + 1] = v;
    }

    let h = solve_linear_system(rows, rhs)?;
    let h_norm: Homography = [h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0];

    let t_dst_inv = invert3x3(&t_dst)?;
    Some(mat_mul3(&t_dst_inv, &mat_mul3(&h_norm, &t_src)))
}

/// Maps a camera-space point through the homography. `None` when it maps to infinity.
#[must_use]
pub fn apply_homography(h: &Homography, x: f64, y: f64) -> Option<Point2> {
    let w = h[6] * x + h[7] * y + h[8];
    if w.abs() < EPSILON {
        return None;
    }
    Some([
        (h[0] * x + h[1] * y + h[2]) / w,
        (h[3] * x + h[4] * y + h[5]) / w,
    ])
}

/// Root-mean-square corner reprojection error, in normalized units.
#[must_use]
pub fn reprojection_error(h: &Homography, src: &[Point2], dst: &[Point2]) -> Option<f64> {
    if src.len() != dst.len() || src.is_empty() {
        return None;
    }
    let mut sum = 0.0;
    for (s, d) in src.iter().zip(dst) {
        let mapped = apply_homography(h, s[0], s[1])?;
        let dx = mapped[0] - d[0];
        let dy = mapped[1] - d[1];
        sum += dx * dx + dy * dy;
    }
    Some((sum / src.len() as f64).sqrt())
}
