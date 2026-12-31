//! Shared image resampling and affine transform helpers.
//!
//! These operations mirror the OpenCV primitives used by the MediaPipe
//! reference pipelines: bilinear resize, area resize, and affine warps with
//! black borders and integer destination coordinates.

/// Forward affine rotation matrix in OpenCV's row form.
///
/// It maps a point as `x' = a*x + b*y + tx` and `y' = -b*x + a*y + ty`.
/// With unit scale, `a = cos(angle)` and `b = sin(angle)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RotationMatrix {
    /// Row 0, column 0: scale times cosine.
    pub a: f64,
    /// Row 0, column 1: scale times sine.
    pub b: f64,
    /// Row 0, column 2: horizontal translation.
    pub tx: f64,
    /// Row 1, column 2: vertical translation.
    pub ty: f64,
}

impl RotationMatrix {
    /// Builds the rotation matrix used by `cv2.getRotationMatrix2D` at scale 1.
    pub(crate) fn new(center: [f64; 2], angle_degrees: f64) -> Self {
        Self::scaled(center, angle_degrees, 1.0)
    }

    /// Builds the scaled rotation matrix used by `cv2.getRotationMatrix2D`.
    pub(crate) fn scaled(center: [f64; 2], angle_degrees: f64, scale: f64) -> Self {
        let radians = angle_degrees.to_radians();
        let a = radians.cos() * scale;
        let b = radians.sin() * scale;
        Self {
            a,
            b,
            tx: (1.0 - a) * center[0] - b * center[1],
            ty: b * center[0] + (1.0 - a) * center[1],
        }
    }

    /// Maps a point through the forward transform.
    pub(crate) fn apply(&self, point: [f64; 2]) -> [f64; 2] {
        [
            self.a * point[0] + self.b * point[1] + self.tx,
            -self.b * point[0] + self.a * point[1] + self.ty,
        ]
    }

    /// Returns the inverse transform in the same forward matrix form.
    pub(crate) fn inverse(&self) -> Self {
        let det = self.a * self.a + self.b * self.b;
        let a = self.a / det;
        let b = -self.b / det;
        Self {
            a,
            b,
            tx: -(a * self.tx + b * self.ty),
            ty: -(-b * self.tx + a * self.ty),
        }
    }
}

fn clamp_u8(value: f64) -> u8 {
    // Values are finite in all callers; casting a clamped value is exact.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        value.round().clamp(0.0, 255.0) as u8
    }
}

fn pixel(src: &[u8], width: usize, height: usize, x: isize, y: isize) -> [f64; 3] {
    if x < 0 || y < 0 {
        return [0.0; 3];
    }
    let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
        return [0.0; 3];
    };
    if x >= width || y >= height {
        return [0.0; 3];
    }
    let offset = (y * width + x) * 3;
    [
        f64::from(src[offset]),
        f64::from(src[offset + 1]),
        f64::from(src[offset + 2]),
    ]
}

/// Bilinear RGB resize matching OpenCV's half-pixel `INTER_LINEAR` mapping.
pub(crate) fn resize_bilinear(
    src: &[u8],
    src_width: usize,
    src_height: usize,
    dst_width: usize,
    dst_height: usize,
) -> Vec<u8> {
    let mut out = vec![0_u8; dst_width * dst_height * 3];
    if src_width == 0 || src_height == 0 || dst_width == 0 || dst_height == 0 {
        return out;
    }
    let scale_x = src_width as f64 / dst_width as f64;
    let scale_y = src_height as f64 / dst_height as f64;
    for y in 0..dst_height {
        let fy = ((y as f64 + 0.5) * scale_y - 0.5).clamp(0.0, (src_height - 1) as f64);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(src_height - 1);
        let wy = fy - y0 as f64;
        for x in 0..dst_width {
            let fx = ((x as f64 + 0.5) * scale_x - 0.5).clamp(0.0, (src_width - 1) as f64);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(src_width - 1);
            let wx = fx - x0 as f64;
            let p00 = pixel(src, src_width, src_height, x0 as isize, y0 as isize);
            let p10 = pixel(src, src_width, src_height, x1 as isize, y0 as isize);
            let p01 = pixel(src, src_width, src_height, x0 as isize, y1 as isize);
            let p11 = pixel(src, src_width, src_height, x1 as isize, y1 as isize);
            let out_offset = (y * dst_width + x) * 3;
            for channel in 0..3 {
                let top = p00[channel] * (1.0 - wx) + p10[channel] * wx;
                let bottom = p01[channel] * (1.0 - wx) + p11[channel] * wx;
                out[out_offset + channel] = clamp_u8(top * (1.0 - wy) + bottom * wy);
            }
        }
    }
    out
}

fn area_weights(src_len: usize, dst_len: usize) -> Vec<Vec<(usize, f64)>> {
    let scale = src_len as f64 / dst_len as f64;
    let mut weights = Vec::with_capacity(dst_len);
    for dst in 0..dst_len {
        let start = dst as f64 * scale;
        let end = (dst + 1) as f64 * scale;
        let width = end - start;
        let first = start.floor() as usize;
        let last = (end.ceil() as usize).min(src_len);
        let mut row = Vec::new();
        for src in first..last {
            let overlap = end.min((src + 1) as f64) - start.max(src as f64);
            if overlap > 0.0 {
                row.push((src, overlap / width));
            }
        }
        weights.push(row);
    }
    weights
}

/// Separable area-average RGB resize matching OpenCV's `INTER_AREA`.
pub(crate) fn resize_area(
    src: &[u8],
    src_width: usize,
    src_height: usize,
    dst_width: usize,
    dst_height: usize,
) -> Vec<u8> {
    let mut out = vec![0_u8; dst_width * dst_height * 3];
    if src_width == 0 || src_height == 0 || dst_width == 0 || dst_height == 0 {
        return out;
    }
    let x_weights = area_weights(src_width, dst_width);
    let mut horizontal = vec![0.0_f64; dst_width * src_height * 3];
    for y in 0..src_height {
        for (x, weights) in x_weights.iter().enumerate() {
            let mut accum = [0.0_f64; 3];
            for &(sx, weight) in weights {
                let offset = (y * src_width + sx) * 3;
                for channel in 0..3 {
                    accum[channel] += f64::from(src[offset + channel]) * weight;
                }
            }
            let offset = (y * dst_width + x) * 3;
            horizontal[offset..offset + 3].copy_from_slice(&accum);
        }
    }
    let y_weights = area_weights(src_height, dst_height);
    for (y, weights) in y_weights.iter().enumerate() {
        for x in 0..dst_width {
            let mut accum = [0.0_f64; 3];
            for &(sy, weight) in weights {
                let offset = (sy * dst_width + x) * 3;
                accum[0] += horizontal[offset] * weight;
                accum[1] += horizontal[offset + 1] * weight;
                accum[2] += horizontal[offset + 2] * weight;
            }
            let offset = (y * dst_width + x) * 3;
            for channel in 0..3 {
                out[offset + channel] = clamp_u8(accum[channel]);
            }
        }
    }
    out
}

/// Converts packed RGB bytes to normalized `f32` tensor values.
pub(crate) fn rgb_to_f32(rgb: &[u8]) -> Vec<f32> {
    rgb.iter().map(|&value| f32::from(value) / 255.0).collect()
}

/// Warps an RGB image with the forward affine matrix and black borders.
///
/// The output has the same dimensions as the input. Sampling is bilinear.
pub(crate) fn warp_affine(
    rgb: &[u8],
    width: usize,
    height: usize,
    forward: &RotationMatrix,
) -> Vec<u8> {
    warp_affine_to(rgb, width, height, forward, width, height)
}

/// Warps an RGB image into a destination size with black borders.
///
/// Integer destination coordinates map through the inverse matrix without a
/// half-pixel offset, matching `cv2.warpAffine`. Sampling is bilinear.
pub(crate) fn warp_affine_to(
    rgb: &[u8],
    width: usize,
    height: usize,
    forward: &RotationMatrix,
    dst_width: usize,
    dst_height: usize,
) -> Vec<u8> {
    let inverse = forward.inverse();
    let mut out = vec![0_u8; dst_width * dst_height * 3];
    for y in 0..dst_height {
        for x in 0..dst_width {
            let src = inverse.apply([x as f64, y as f64]);
            let x0 = src[0].floor() as isize;
            let y0 = src[1].floor() as isize;
            let wx = src[0] - x0 as f64;
            let wy = src[1] - y0 as f64;
            let p00 = pixel(rgb, width, height, x0, y0);
            let p10 = pixel(rgb, width, height, x0 + 1, y0);
            let p01 = pixel(rgb, width, height, x0, y0 + 1);
            let p11 = pixel(rgb, width, height, x0 + 1, y0 + 1);
            let offset = (y * dst_width + x) * 3;
            for channel in 0..3 {
                let top = p00[channel] * (1.0 - wx) + p10[channel] * wx;
                let bottom = p01[channel] * (1.0 - wx) + p11[channel] * wx;
                out[offset + channel] = clamp_u8(top * (1.0 - wy) + bottom * wy);
            }
        }
    }
    out
}
