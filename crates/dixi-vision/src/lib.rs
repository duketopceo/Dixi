//! Camera capture and ONNX inference for Dixi.

pub mod camera;
pub mod error;
pub mod face;
pub mod frame;
pub mod hand;
mod imageops;
pub mod models;
pub mod record;
pub mod replay;
pub mod runtime;
pub mod source;

#[cfg(test)]
pub(crate) static MODEL_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

pub use camera::{
    CameraBackend, CameraDescriptor, CameraSource, CaptureConfig, CaptureEvent, CaptureService,
    CaptureState, DEFAULT_RECONNECT_INTERVAL, DEFAULT_TARGET_FPS, DeviceClaim, EventStream,
    LatestSlot, NokhwaBackend, SlotCounters, claim_device, list_cameras_with,
};
pub use error::CameraError;
pub use face::{
    BLENDSHAPE_INPUT, BLENDSHAPE_OUTPUT, CATEGORY_COUNT, DETECTION_NMS_THRESHOLD,
    DETECTION_SCORE_THRESHOLD, DETECTOR_ANCHOR_COUNT, EXPRESSION_CATEGORIES,
    EXPRESSION_TOP_THRESHOLD, FACE_DETECTOR_INPUT, FACE_LANDMARK_COUNT, FaceError, FaceTracker,
    LEFT_EYE_LANDMARK, MOUTH_CENTER_LANDMARK, NOSE_TIP_LANDMARK, PRESENCE_OUTPUT,
    RIGHT_EYE_LANDMARK,
};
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

pub use record::{record_frame_bundle, record_landmark_bundle};
pub use replay::{
    BUNDLE_MANIFEST_FILE, BUNDLE_VERSION, BundleEntry, BundleKind, BundleManifest, FrameReplay,
    FrameTrackingReplay, LandmarkReplay, RUNE_REVISION, RecordedCursor, RecordedFrame,
    RecordedHand, ReplayError, TrackedReplay, load_bundle,
};
pub use source::{FrameSource, LiveSource, SourceItem};
