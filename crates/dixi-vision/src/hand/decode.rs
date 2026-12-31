//! Palm crop geometry for the MediaPipe hand pipeline.

use super::HandError;

/// Side length of the palm detector input tensor.
pub(crate) const PALM_INPUT: usize = 192;
/// Side length of the hand landmark input tensor.
pub(crate) const HAND_INPUT: usize = 224;

/// Result of cropping a region, shifting it, and padding it into a square.
#[derive(Debug, Clone)]
pub(crate) struct CropResult {
    pub rgb: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Clipped bounding box in the source image as `[x1, y1, x2, y2]`.
    pub bbox: [i32; 4],
    /// Offset from padded-crop coordinates back to source image coordinates.
    pub bias: [i32; 2],
}

/// Crops a palm region, shifts it for the non-rotation pass, and pads to square.
///
/// This mirrors `_cropAndPadFromPalm` in the OpenCV Zoo hand pipeline,
/// including truncating boxes toward zero and clipping to the image bounds.
pub(crate) fn crop_and_pad(
    rgb: &[u8],
    width: usize,
    height: usize,
    bbox: [[f64; 2]; 2],
    for_rotation: bool,
) -> Result<CropResult, HandError> {
    let mut top_left = bbox[0];
    let mut bottom_right = bbox[1];
    let initial_wh = [bottom_right[0] - top_left[0], bottom_right[1] - top_left[1]];
    let shift = if for_rotation {
        [0.0, 0.0]
    } else {
        [0.0, -0.4 * initial_wh[1]]
    };
    top_left[0] += shift[0];
    top_left[1] += shift[1];
    bottom_right[0] += shift[0];
    bottom_right[1] += shift[1];
    let center = [
        (top_left[0] + bottom_right[0]) / 2.0,
        (top_left[1] + bottom_right[1]) / 2.0,
    ];
    let wh = [bottom_right[0] - top_left[0], bottom_right[1] - top_left[1]];
    let enlarge = if for_rotation { 4.0 } else { 3.0 };
    let half = [wh[0] * enlarge / 2.0, wh[1] * enlarge / 2.0];
    let raw = [
        [center[0] - half[0], center[1] - half[1]],
        [center[0] + half[0], center[1] + half[1]],
    ];
    let max_x = i32::try_from(width).unwrap_or(i32::MAX);
    let max_y = i32::try_from(height).unwrap_or(i32::MAX);
    let mut clipped = [0_i32; 4];
    clipped[0] = (raw[0][0] as i32).clamp(0, max_x);
    clipped[1] = (raw[0][1] as i32).clamp(0, max_y);
    clipped[2] = (raw[1][0] as i32).clamp(0, max_x);
    clipped[3] = (raw[1][1] as i32).clamp(0, max_y);
    let x1 = usize::try_from(clipped[0]).unwrap_or(0);
    let y1 = usize::try_from(clipped[1]).unwrap_or(0);
    let x2 = usize::try_from(clipped[2]).unwrap_or(0);
    let y2 = usize::try_from(clipped[3]).unwrap_or(0);
    if x2 <= x1 || y2 <= y1 {
        return Err(HandError::Geometry {
            reason: format!("empty palm crop [{x1}, {y1}, {x2}, {y2}]"),
        });
    }
    let crop_w = x2 - x1;
    let crop_h = y2 - y1;
    let side_len = if for_rotation {
        ((crop_w * crop_w + crop_h * crop_h) as f64).sqrt() as usize
    } else {
        crop_w.max(crop_h)
    };
    let side_len = side_len.max(crop_w).max(crop_h);
    let pad_w = side_len - crop_w;
    let pad_h = side_len - crop_h;
    let left = pad_w / 2;
    let top = pad_h / 2;
    let mut padded = vec![0_u8; side_len * side_len * 3];
    for row in 0..crop_h {
        let src_start = ((y1 + row) * width + x1) * 3;
        let dst_start = ((top + row) * side_len + left) * 3;
        padded[dst_start..dst_start + crop_w * 3]
            .copy_from_slice(&rgb[src_start..src_start + crop_w * 3]);
    }
    let bias = [
        clipped[0] - i32::try_from(left).unwrap_or(0),
        clipped[1] - i32::try_from(top).unwrap_or(0),
    ];
    Ok(CropResult {
        rgb: padded,
        width: side_len,
        height: side_len,
        bbox: clipped,
        bias,
    })
}
