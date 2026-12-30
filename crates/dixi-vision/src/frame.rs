//! Frame buffers, pixel formats, and color conversion.

use std::time::Instant;

use crate::error::CameraError;

/// Raw pixel format delivered by a camera source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// Packed Y0 U Y1 V with studio-swing BT.601 luma.
    Yuyv,
    /// Packed 8-bit RGB.
    Rgb,
}

/// Frame as read from the device, before conversion to RGB.
#[derive(Debug, Clone)]
pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    pub format: PixelFormat,
    pub data: Vec<u8>,
    pub captured_at: Instant,
}

/// Converted RGB frame delivered to consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Packed 8-bit RGB with `width * height * 3` bytes.
    pub rgb: Vec<u8>,
    /// Monotonic capture sequence number assigned by the capture service.
    pub sequence: u64,
    /// Monotonic timestamp taken when the device produced the frame.
    pub captured_at: Instant,
}

impl Frame {
    /// Creates a frame after checking buffer length and dimensions.
    pub fn new(
        width: u32,
        height: u32,
        rgb: Vec<u8>,
        sequence: u64,
        captured_at: Instant,
    ) -> Result<Self, CameraError> {
        validate_dimensions(width, height)?;
        validate_len(width, height, rgb.len(), 3)?;
        Ok(Self {
            width,
            height,
            rgb,
            sequence,
            captured_at,
        })
    }
}

pub(crate) fn validate_rgb_frame(frame: &Frame) -> Result<(), String> {
    if frame.width == 0 || frame.height == 0 {
        return Err(format!(
            "frame dimensions {}x{} must be non-zero",
            frame.width, frame.height
        ));
    }
    let expected = usize::try_from(frame.width)
        .ok()
        .and_then(|width| {
            usize::try_from(frame.height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .and_then(|pixels| pixels.checked_mul(3));
    match expected {
        Some(expected) if expected == frame.rgb.len() => Ok(()),
        Some(expected) => Err(format!(
            "expected {expected} RGB bytes for {}x{}, found {}",
            frame.width,
            frame.height,
            frame.rgb.len()
        )),
        None => Err(format!(
            "frame dimensions {}x{} overflow",
            frame.width, frame.height
        )),
    }
}

fn validate_dimensions(width: u32, height: u32) -> Result<(), CameraError> {
    if width == 0 || height == 0 {
        return Err(CameraError::InvalidBuffer {
            reason: format!("frame dimensions {width}x{height} must be non-zero"),
        });
    }
    Ok(())
}

fn validate_len(
    width: u32,
    height: u32,
    actual: usize,
    bytes_per_pixel: usize,
) -> Result<(), CameraError> {
    let expected = usize::try_from(width)
        .ok()
        .and_then(|w| usize::try_from(height).ok().and_then(|h| w.checked_mul(h)))
        .and_then(|pixels| pixels.checked_mul(bytes_per_pixel))
        .ok_or_else(|| CameraError::InvalidBuffer {
            reason: format!("frame size {width}x{height} overflows"),
        })?;
    if actual != expected {
        return Err(CameraError::InvalidBuffer {
            reason: format!("expected {expected} bytes for {width}x{height}, got {actual}"),
        });
    }
    Ok(())
}

fn clamp_channel(value: i32) -> u8 {
    u8::try_from(value.clamp(0, 255)).unwrap_or(0)
}

/// Converts packed YUYV (Y0 U Y1 V) to packed RGB using studio-swing BT.601.
pub fn yuyv_to_rgb(bytes: &[u8]) -> Result<Vec<u8>, CameraError> {
    if !bytes.len().is_multiple_of(4) {
        return Err(CameraError::InvalidBuffer {
            reason: format!("YUYV buffer length {} is not a multiple of 4", bytes.len()),
        });
    }
    let mut rgb = Vec::with_capacity(bytes.len() / 4 * 6);
    for chunk in bytes.as_chunks::<4>().0 {
        let y0 = i32::from(chunk[0]);
        let u = i32::from(chunk[1]);
        let y1 = i32::from(chunk[2]);
        let v = i32::from(chunk[3]);
        let d = u - 128;
        let e = v - 128;
        for y in [y0, y1] {
            let c = y - 16;
            let r = (298 * c + 409 * e + 128) >> 8;
            let g = (298 * c - 100 * d - 208 * e + 128) >> 8;
            let b = (298 * c + 516 * d + 128) >> 8;
            rgb.push(clamp_channel(r));
            rgb.push(clamp_channel(g));
            rgb.push(clamp_channel(b));
        }
    }
    Ok(rgb)
}

/// Converts a raw device frame into an RGB [`Frame`].
pub fn convert_raw(raw: RawFrame, sequence: u64) -> Result<Frame, CameraError> {
    validate_dimensions(raw.width, raw.height)?;
    let rgb = match raw.format {
        PixelFormat::Yuyv => {
            validate_len(raw.width, raw.height, raw.data.len(), 2)?;
            yuyv_to_rgb(&raw.data)?
        }
        PixelFormat::Rgb => {
            validate_len(raw.width, raw.height, raw.data.len(), 3)?;
            raw.data
        }
    };
    Frame::new(raw.width, raw.height, rgb, sequence, raw.captured_at)
}
