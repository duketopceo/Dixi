//! Camera capture for Dixi.

pub mod camera;
pub mod error;
pub mod frame;

pub use camera::{
    CameraBackend, CameraDescriptor, CameraSource, CaptureConfig, CaptureEvent, CaptureService,
    CaptureState, DEFAULT_RECONNECT_INTERVAL, DEFAULT_TARGET_FPS, DeviceClaim, EventStream,
    LatestSlot, NokhwaBackend, SlotCounters, claim_device, list_cameras_with,
};
pub use error::CameraError;
pub use frame::{Frame, PixelFormat, RawFrame, convert_raw, yuyv_to_rgb};
