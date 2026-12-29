//! Camera capture and ONNX inference for Dixi.

pub mod camera;
pub mod error;
pub mod frame;
pub mod hand;
pub mod models;
pub mod runtime;

#[cfg(test)]
pub(crate) static MODEL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub use camera::{
    CameraBackend, CameraDescriptor, CameraSource, CaptureConfig, CaptureEvent, CaptureService,
    CaptureState, DEFAULT_RECONNECT_INTERVAL, DEFAULT_TARGET_FPS, DeviceClaim, EventStream,
    LatestSlot, NokhwaBackend, SlotCounters, claim_device, list_cameras_with,
};
pub use error::CameraError;
pub use frame::{Frame, PixelFormat, RawFrame, convert_raw, yuyv_to_rgb};
pub use hand::{
    ASSOCIATION_THRESHOLD, HandDetection, HandError, HandTracker, MAX_HANDS, PALM_NMS_THRESHOLD,
    PALM_SCORE_THRESHOLD, TrackedHand, TrackerConfig,
};
pub use models::{
    LICENSES_MD, MANIFEST_JSON, MANIFEST_VERSION, ModelEntry, ModelError, ModelId, ModelManifest,
    REQUIRED_LICENSE, parse_manifest, sha256_hex, verify_embedded_models, verify_manifest,
};
pub use runtime::{
    LoadedModel, ModelOutput, ProviderParseError, ResolvedProvider, Runtime, RuntimeError,
    WarmupReport, parse_provider,
};
