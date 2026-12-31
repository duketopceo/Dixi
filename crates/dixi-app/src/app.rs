//! Shared application engine that bridges native UI windows and tracking.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dixi_core::gesture::Gesture;
use dixi_core::landmarks::Landmark;
use dixi_core::logbuf::LogEntry;
use dixi_core::metrics::FrameMetric;
use dixi_core::scene::{CursorState, FaceBoundingBox, FaceKeyPoints, FaceState, Hand};
use dixi_core::settings::{ExecutionProvider, LogLevel, Settings};
use dixi_core::store::{CALIBRATION_FILE, CalibrationFile, Store};
use dixi_vision::{
    BundleKind, CameraDescriptor, CaptureConfig, CaptureService, FaceTracker, Frame, FrameSource,
    HandTracker, LiveSource, NokhwaBackend, RecordedFrame, Runtime, SourceItem, TrackerConfig,
    verify_embedded_models,
};

use dixi_vision::source::{FrameBundleSource, LandmarkSource};

use crate::calibration_ui::CalibrationUi;
use crate::monitor::MonitorInfo;
use crate::pipeline::{Admission, PipelineController};
use crate::state::{AppState, AppStatus, SceneId};

/// Options supplied by the CLI to launch the native windows.
#[derive(Debug, Clone)]
pub struct NativeLaunchOptions {
    pub settings: Settings,
    pub config_root: PathBuf,
    pub camera_id: Option<String>,
    pub monitor_id: Option<String>,
    pub replay: Option<PathBuf>,
    pub record: Option<PathBuf>,
    pub start_calibration: bool,
}

/// One detected hand sent from the tracking worker to the UI engine.
#[derive(Debug, Clone)]
pub struct WorkerHand {
    pub hand: Hand,
    pub landmarks: Vec<Landmark>,
}

/// One processed frame published by the tracking worker.
#[derive(Debug, Clone)]
pub struct WorkerFrame {
    pub sequence: u64,
    pub timestamp_ms: u64,
    pub cursors: Vec<CursorState>,
    pub hands: Vec<WorkerHand>,
    pub face: Option<FaceState>,
    pub metric: FrameMetric,
    pub error: Option<String>,
}

/// Returns monitors reported by the Rune display backend.
#[must_use]
pub fn platform_monitors() -> Vec<MonitorInfo> {
    rune::displays()
        .into_iter()
        .enumerate()
        .map(|(index, display)| MonitorInfo {
            index,
            name: display
                .name
                .unwrap_or_else(|| format!("Display {}", index + 1)),
            position: [display.position.0, display.position.1],
            size: [display.size.0, display.size.1],
            primary: display.primary,
        })
        .collect()
}

fn requested_monitor_index(requested: Option<&str>, monitors: &[MonitorInfo]) -> Option<usize> {
    let requested = requested?;
    if let Ok(index) = requested.parse::<usize>()
        && monitors.iter().any(|monitor| monitor.index == index)
    {
        return Some(index);
    }
    monitors
        .iter()
        .find(|monitor| monitor.name == requested)
        .map(|monitor| monitor.index)
}

/// Maps camera coordinates into projector space, mirroring when uncalibrated.
#[must_use]
pub fn projector_point(homography: Option<&[f64; 9]>, point: [f64; 2], mirrored: bool) -> [f64; 2] {
    if let Some(h) = homography {
        let x = point[0];
        let y = point[1];
        let w = h[6] * x + h[7] * y + h[8];
        if w.abs() > 1e-12 {
            return [
                ((h[0] * x + h[1] * y + h[2]) / w).clamp(0.0, 1.0),
                ((h[3] * x + h[4] * y + h[5]) / w).clamp(0.0, 1.0),
            ];
        }
    }
    let x = if mirrored { 1.0 - point[0] } else { point[0] };
    [x.clamp(0.0, 1.0), point[1].clamp(0.0, 1.0)]
}

fn project_landmarks(homography: Option<&[f64; 9]>, landmarks: &mut [Landmark], mirrored: bool) {
    for landmark in landmarks {
        let mapped = projector_point(homography, [landmark.x, landmark.y], mirrored);
        landmark.x = mapped[0];
        landmark.y = mapped[1];
    }
}

fn map_point(homography: Option<&[f64; 9]>, point: [f64; 2], mirrored: bool) -> [f64; 2] {
    projector_point(homography, point, mirrored)
}

fn map_face(
    homography: Option<&[f64; 9]>,
    face: Option<FaceState>,
    mirrored: bool,
) -> Option<FaceState> {
    face.map(|mut face| {
        project_landmarks(homography, &mut face.landmarks, mirrored);
        let boxed = project_box(&face.bounding_box, homography, mirrored);
        face.bounding_box = FaceBoundingBox {
            x_min: boxed[0],
            y_min: boxed[1],
            width: boxed[2],
            height: boxed[3],
        };
        face.key_points = FaceKeyPoints {
            left_eye: map_point(homography, face.key_points.left_eye, mirrored),
            right_eye: map_point(homography, face.key_points.right_eye, mirrored),
            nose_tip: map_point(homography, face.key_points.nose_tip, mirrored),
            mouth_center: map_point(homography, face.key_points.mouth_center, mirrored),
        };
        face
    })
}

fn project_box(bbox: &FaceBoundingBox, homography: Option<&[f64; 9]>, mirrored: bool) -> [f64; 4] {
    let a = projector_point(homography, [bbox.x_min, bbox.y_min], mirrored);
    let b = projector_point(
        homography,
        [bbox.x_min + bbox.width, bbox.y_min + bbox.height],
        mirrored,
    );
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        (a[0] - b[0]).abs(),
        (a[1] - b[1]).abs(),
    ]
}

struct BackendHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    capture: Option<CaptureService>,
    latest: Arc<Mutex<Option<WorkerFrame>>>,
}

impl BackendHandle {
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        if let Some(capture) = self.capture.take() {
            capture.stop();
        }
    }
}

impl Drop for BackendHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Shared session engine owned by both Rune windows.
pub struct Engine {
    pub state: AppState,
    pub calibration: CalibrationUi,
    pub settings: Settings,
    pub config_root: PathBuf,
    pub cameras: Vec<CameraDescriptor>,
    pub now_ms: u64,
    mirror: bool,
    backend: Option<BackendHandle>,
    previous_pinch: Vec<(Hand, bool)>,
    last_frame_ms: Option<u64>,
    revision: u64,
    store: Option<Store>,
    provider: String,
}

impl Engine {
    /// Creates an engine with persisted calibration for the config root.
    #[must_use]
    pub fn new(settings: Settings, config_root: impl Into<PathBuf>) -> Self {
        let config_root = config_root.into();
        let store = Store::new(&config_root);
        let calibration_load = store.load_calibration();
        let saved = calibration_load
            .calibration()
            .map(CalibrationFile::saved_calibration);
        let warning = calibration_load.warning();
        let mut state = AppState {
            face_tracking: settings.face_tracking,
            face_overlay: settings.face_overlay,
            provider: settings.execution_provider,
            ..AppState::default()
        };
        if let Some(warning) = warning {
            state.log(LogLevel::Warn, "store", warning);
        }
        state.log(LogLevel::Info, "app", "config loaded");
        Self {
            state,
            calibration: CalibrationUi::new(saved),
            settings,
            config_root,
            cameras: Vec::new(),
            now_ms: 0,
            mirror: true,
            backend: None,
            previous_pinch: Vec::new(),
            last_frame_ms: None,
            revision: 0,
            store: Some(store),
            provider: "cpu".into(),
        }
    }

    /// Returns the saved homography when a calibration exists.
    #[must_use]
    pub fn homography(&self) -> Option<[f64; 9]> {
        self.calibration.saved().map(|saved| saved.homography)
    }

    /// Current engine revision used by projection windows to skip unchanged frames.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Begins the calibration wizard using the saved calibration as fallback.
    pub fn start_calibration(&mut self) {
        self.calibration.begin();
        self.state.begin_calibration();
        self.bump();
    }

    /// Cancels calibration and restores the prior saved calibration.
    pub fn cancel_calibration(&mut self) {
        self.calibration.cancel();
        self.state.end_calibration();
        self.bump();
    }

    /// Removes the saved calibration file and resets the wizard.
    pub fn clear_calibration(&mut self) {
        let path = self.config_root.join(CALIBRATION_FILE);
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => self.state.log(
                LogLevel::Warn,
                "calibration",
                format!("remove failed: {err}"),
            ),
        }
        self.calibration = CalibrationUi::new(None);
        self.state.end_calibration();
        self.bump();
    }

    /// Applies a shortcut key to engine-owned UI state.
    pub fn handle_shortcut(&mut self, ch: char) -> bool {
        match ch {
            'C' | 'c' => {
                self.start_calibration();
                true
            }
            other => {
                if self.state.handle_shortcut_char(other) {
                    self.bump();
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Routes Escape through calibration cancel and chrome priority.
    pub fn handle_escape(&mut self) -> bool {
        if self.calibration.is_calibrating() || self.state.calibrating {
            self.cancel_calibration();
            return true;
        }
        let handled = self.state.handle_escape();
        if handled {
            self.bump();
        }
        handled
    }

    /// Starts the camera or replay tracking worker.
    pub fn start_backend(
        &mut self,
        camera_id: Option<String>,
        replay: Option<PathBuf>,
        record: Option<PathBuf>,
    ) -> Result<(), String> {
        if self.backend.is_some() {
            return Ok(());
        }
        let cameras = dixi_vision::list_cameras_with(&NokhwaBackend).unwrap_or_default();
        self.cameras = cameras;
        let settings = self.settings.clone();
        if let Some(bundle) = replay {
            let (manifest, _) = dixi_vision::load_bundle(&bundle).map_err(|err| err.to_string())?;
            let source: Box<dyn FrameSource> = match manifest.kind {
                BundleKind::Landmarks => Box::new(
                    LandmarkSource::open("replay", &bundle).map_err(|err| err.to_string())?,
                ),
                BundleKind::Frames => Box::new(
                    FrameBundleSource::open("replay", &bundle).map_err(|err| err.to_string())?,
                ),
            };
            return self.spawn_worker(source, record, None, settings);
        }
        let selected = camera_id
            .or_else(|| self.settings.camera_id.clone())
            .or_else(|| self.cameras.first().map(|camera| camera.id.clone()))
            .ok_or_else(|| "no camera available".to_string())?;
        self.settings.camera_id = Some(selected.clone());
        if let Some(store) = &self.store {
            let _ = store.save_settings(&self.settings);
        }
        let config = CaptureConfig {
            target_fps: self.settings.fps_cap,
            ..CaptureConfig::default()
        };
        let service = CaptureService::start(&NokhwaBackend, &selected, config)
            .map_err(|err| err.to_string())?;
        let source = LiveSource::new(selected, service.slot());
        self.spawn_worker(Box::new(source), record, Some(service), settings)
    }

    fn spawn_worker(
        &mut self,
        source: Box<dyn FrameSource>,
        record: Option<PathBuf>,
        capture: Option<CaptureService>,
        settings: Settings,
    ) -> Result<(), String> {
        self.state.begin_start();
        self.revision += 1;
        let latest = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let face_enabled = settings.face_tracking;
        let provider = settings.execution_provider;
        let max_frames = settings.fps_cap.clamp(1, 120) as usize * 6;
        let worker_latest = Arc::clone(&latest);
        let worker_stop = Arc::clone(&stop);
        let join = std::thread::Builder::new()
            .name("dixi-tracker".into())
            .spawn(move || {
                run_worker(
                    source,
                    provider,
                    face_enabled,
                    record.as_deref(),
                    max_frames,
                    settings,
                    (worker_latest, worker_stop),
                );
            })
            .map_err(|err| format!("failed to spawn tracking worker: {err}"))?;
        self.backend = Some(BackendHandle {
            stop,
            join: Some(join),
            capture,
            latest,
        });
        Ok(())
    }

    /// Marks the engine changed after direct UI state mutation.
    pub fn bump_external(&mut self) {
        self.bump();
    }

    /// Stops tracking and returns to idle.
    pub fn stop_backend(&mut self) {
        self.shutdown();
        self.state.status = AppStatus::Idle;
        self.state.error = None;
        self.state.cursors.clear();
        self.state.hand_landmarks.clear();
        self.state.sync_chrome();
        self.state.log(LogLevel::Info, "app", "tracking stopped");
        self.bump();
    }

    /// Selects the next discovered camera for the next start.
    pub fn cycle_camera(&mut self) {
        if self.cameras.is_empty() {
            return;
        }
        let current = self
            .settings
            .camera_id
            .as_ref()
            .and_then(|id| self.cameras.iter().position(|camera| &camera.id == id));
        let next = current.map_or(0, |index| (index + 1) % self.cameras.len());
        self.settings.camera_id = Some(self.cameras[next].id.clone());
        if let Some(store) = &self.store {
            let _ = store.save_settings(&self.settings);
        }
        self.state.log(
            LogLevel::Info,
            "camera",
            format!("selected {}", self.cameras[next].id),
        );
        self.bump();
    }

    /// Stops the tracking worker and releases devices.
    pub fn shutdown(&mut self) {
        if let Some(mut backend) = self.backend.take() {
            backend.shutdown();
        }
    }

    fn bump(&mut self) {
        self.revision += 1;
    }

    /// Advances engine state from the latest worker frame.
    pub fn poll(&mut self, dt_secs: f64) -> bool {
        let frame = self
            .backend
            .as_ref()
            .and_then(|backend| backend.latest.lock().ok().and_then(|mut slot| slot.take()));
        let Some(frame) = frame else {
            return false;
        };
        self.now_ms = self
            .now_ms
            .saturating_add((dt_secs.max(0.0) * 1000.0) as u64)
            .max(1);
        self.state.now_ms = self.now_ms;
        if let Some(error) = frame.error {
            self.state.set_error(error);
            self.bump();
            return true;
        }
        let homography = self.homography();
        let face = map_face(homography.as_ref(), frame.face.clone(), self.mirror);
        let mut landmarks = Vec::new();
        for hand in &frame.hands {
            let mut points = hand.landmarks.clone();
            project_landmarks(homography.as_ref(), &mut points, self.mirror);
            landmarks.push(points);
        }
        if self.calibration.is_calibrating() {
            let right_tip = frame
                .hands
                .iter()
                .find(|hand| hand.hand == Hand::Right)
                .and_then(|hand| hand.landmarks.get(8))
                .map(|tip| [tip.x, tip.y]);
            let left_tip = frame
                .hands
                .iter()
                .find(|hand| hand.hand == Hand::Left)
                .and_then(|hand| hand.landmarks.get(8))
                .map(|tip| [tip.x, tip.y]);
            self.calibration
                .poll_hands(self.now_ms, right_tip, left_tip);
            let event = self.calibration.last_event();
            self.state
                .log(LogLevel::Debug, "calibration", format!("{event:?}"));
            if self.calibration.is_complete() {
                self.finish_calibration();
            }
        }
        let projected: Vec<CursorState> = frame
            .cursors
            .iter()
            .map(|cursor| CursorState {
                hand: cursor.hand,
                position: projector_point(homography.as_ref(), cursor.position, self.mirror),
                pinching: cursor.pinching,
                gesture: cursor.gesture,
            })
            .collect();
        let dt = self.last_frame_ms.map_or(dt_secs, |last| {
            frame.timestamp_ms.saturating_sub(last) as f64 / 1000.0
        });
        self.last_frame_ms = Some(frame.timestamp_ms);
        self.state
            .apply_frame(frame.timestamp_ms, dt, projected.clone(), face);
        self.state.hand_landmarks = landmarks;
        self.state.provider = match frame.metric.provider.as_str() {
            "cpu" => ExecutionProvider::Cpu,
            "coreml" => ExecutionProvider::Coreml,
            _ => self.settings.execution_provider,
        };
        self.provider = frame.metric.provider.clone();
        self.state.record_metric(frame.metric);
        if self.state.status == AppStatus::Starting || self.state.status == AppStatus::Ready {
            self.state.set_running();
        }
        self.route_projection_pinches(&projected);
        self.bump();
        true
    }

    fn route_projection_pinches(&mut self, cursors: &[CursorState]) {
        if self.state.calibrating {
            return;
        }
        let mut actions = Vec::new();
        for cursor in cursors {
            let was = self
                .previous_pinch
                .iter()
                .find(|(hand, _)| *hand == cursor.hand)
                .is_some_and(|(_, pinching)| *pinching);
            if cursor.pinching && !was {
                if self.state.launcher_open {
                    if let Some(scene) = launcher_hit(cursor.position) {
                        actions.push(ProjectionAction::Select(scene));
                    }
                } else if self.state.dock_visible
                    && let Some(action) = dock_hit(cursor.position)
                {
                    actions.push(action);
                }
            }
        }
        for cursor in cursors {
            if let Some(entry) = self
                .previous_pinch
                .iter_mut()
                .find(|(hand, _)| *hand == cursor.hand)
            {
                entry.1 = cursor.pinching;
            } else {
                self.previous_pinch.push((cursor.hand, cursor.pinching));
            }
        }
        for action in actions {
            match action {
                ProjectionAction::Select(scene) => {
                    self.state.select_scene(scene);
                    if self.state.status.is_running() {
                        self.state.set_launcher_open(false);
                    }
                }
                ProjectionAction::Menu => self.state.toggle_launcher(),
                ProjectionAction::DockScene(scene) => self.state.select_scene(scene),
            }
        }
    }

    fn finish_calibration(&mut self) {
        let Some(saved) = self.calibration.saved().cloned() else {
            return;
        };
        let Some(store) = &self.store else {
            return;
        };
        let model_hashes = model_digest_map();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs());
        let record = CalibrationFile::from_saved(
            &saved,
            self.settings.camera_id.clone(),
            self.settings.monitor_id.clone(),
            model_hashes,
            timestamp,
        );
        let outcome = record
            .map_err(|err| err.to_string())
            .and_then(|file| store.save_calibration(&file).map_err(|err| err.to_string()));
        match outcome {
            Ok(()) => self
                .state
                .log(LogLevel::Info, "calibration", "calibration saved"),
            Err(err) => self.state.log(
                LogLevel::Error,
                "calibration",
                format!("save failed: {err}"),
            ),
        }
        self.state.end_calibration();
    }
}

fn model_digest_map() -> BTreeMap<String, String> {
    match dixi_vision::parse_manifest(dixi_vision::MANIFEST_JSON) {
        Ok(manifest) => manifest
            .models
            .into_iter()
            .map(|entry| (entry.id.as_str().to_string(), entry.sha256))
            .collect(),
        Err(_) => BTreeMap::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectionAction {
    Select(SceneId),
    DockScene(SceneId),
    Menu,
}

fn launcher_hit(point: [f64; 2]) -> Option<SceneId> {
    if !(0.30..=0.70).contains(&point[1]) {
        return None;
    }
    if (0.14..=0.46).contains(&point[0]) {
        Some(SceneId::Shapes)
    } else if (0.54..=0.86).contains(&point[0]) {
        Some(SceneId::Draw)
    } else {
        None
    }
}

fn dock_hit(point: [f64; 2]) -> Option<ProjectionAction> {
    if !(0.88..=0.99).contains(&point[1]) {
        return None;
    }
    if (0.34..=0.43).contains(&point[0]) {
        Some(ProjectionAction::DockScene(SceneId::Shapes))
    } else if (0.43..=0.52).contains(&point[0]) {
        Some(ProjectionAction::DockScene(SceneId::Draw))
    } else if (0.52..=0.62).contains(&point[0]) {
        Some(ProjectionAction::Menu)
    } else {
        None
    }
}

fn run_worker(
    mut source: Box<dyn FrameSource>,
    provider: ExecutionProvider,
    face_enabled: bool,
    record_path: Option<&Path>,
    max_record_frames: usize,
    settings: Settings,
    channels: (Arc<Mutex<Option<WorkerFrame>>>, Arc<AtomicBool>),
) {
    let (latest, stop) = channels;
    let mut runtime: Option<Runtime> = None;
    let mut hand_tracker: Option<HandTracker> = None;
    let mut face_tracker: Option<FaceTracker> = None;
    let mut controller = PipelineController::new(face_enabled);
    let mut recorded_landmarks: Vec<RecordedFrame> = Vec::new();
    let mut recorded_frames: Vec<(u64, Frame)> = Vec::new();
    let mut record_is_frames = false;
    let mut record_truncated = false;
    let mut provider_name = "cpu".to_string();
    let origin = Instant::now();
    let mut previous_timestamp: Option<u64> = None;

    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let item = match source.next_item() {
            Ok(Some(item)) => item,
            Ok(None) => {
                if source.name() == "replay" {
                    break;
                }
                std::thread::sleep(Duration::from_millis(4));
                continue;
            }
            Err(err) => {
                publish_error(&latest, &err.to_string());
                break;
            }
        };
        if source.name() == "replay" {
            let target = match &item {
                SourceItem::Frame { timestamp_ms, .. } => *timestamp_ms,
                SourceItem::Landmarks(frame) => frame.timestamp_ms,
            };
            if let Some(previous) = previous_timestamp {
                let delta = target.saturating_sub(previous);
                std::thread::sleep(Duration::from_millis(delta).min(Duration::from_millis(100)));
            }
            previous_timestamp = Some(target);
        }
        let capture_ms = origin.elapsed().as_secs_f64() * 1000.0;
        let (sequence, timestamp_ms, cursors, hands, face, inference_ms, error) = match item {
            SourceItem::Landmarks(frame) => {
                if record_path.is_some() {
                    record_is_frames = false;
                    if recorded_landmarks.len() < max_record_frames {
                        recorded_landmarks.push(frame.clone());
                    } else {
                        record_truncated = true;
                    }
                }
                let cursors = frame
                    .cursors
                    .iter()
                    .map(|cursor| CursorState {
                        hand: cursor.hand,
                        position: cursor.position,
                        pinching: cursor.pinching,
                        gesture: cursor.gesture,
                    })
                    .collect();
                let hands = frame
                    .hands
                    .iter()
                    .map(|hand| WorkerHand {
                        hand: hand.hand,
                        landmarks: hand.landmarks.clone(),
                    })
                    .collect();
                (
                    frame.sequence,
                    frame.timestamp_ms,
                    cursors,
                    hands,
                    frame.face,
                    0.0,
                    None,
                )
            }
            SourceItem::Frame {
                timestamp_ms,
                sequence,
                frame,
            } => {
                let started = Instant::now();
                if record_path.is_some() {
                    record_is_frames = true;
                    if recorded_frames.len() < max_record_frames {
                        recorded_frames.push((timestamp_ms, frame.clone()));
                    } else {
                        record_truncated = true;
                    }
                }
                if runtime.is_none() {
                    let created: Result<_, String> = Runtime::new(provider)
                        .map_err(|err| err.to_string())
                        .and_then(|value| {
                            let tracker = HandTracker::new(&value, TrackerConfig::default())
                                .map_err(|err| err.to_string())?;
                            let face = if face_enabled {
                                Some(FaceTracker::new(&value).map_err(|err| err.to_string())?)
                            } else {
                                None
                            };
                            Ok((value, tracker, face))
                        });
                    match created {
                        Ok((value, tracker, face)) => {
                            provider_name = value.provider().as_str().to_string();
                            hand_tracker = Some(tracker);
                            face_tracker = face;
                            runtime = Some(value);
                        }
                        Err(err) => {
                            publish_error(&latest, &err.to_string());
                            break;
                        }
                    }
                }
                let Some(tracker) = hand_tracker.as_mut() else {
                    break;
                };
                let mut error = None;
                let mut cursors = Vec::new();
                let mut hands = Vec::new();
                match tracker.detect(&frame) {
                    Ok(detected) => {
                        for tracked in detected {
                            cursors.push(CursorState {
                                hand: tracked.hand,
                                position: tracked.cursor.cursor,
                                pinching: tracked.cursor.gesture == Gesture::Pinch,
                                gesture: tracked.cursor.gesture,
                            });
                            hands.push(WorkerHand {
                                hand: tracked.hand,
                                landmarks: tracked.landmarks,
                            });
                        }
                    }
                    Err(err) => error = Some(err.to_string()),
                }
                let mut detected_face = None;
                if controller.admission() == Admission::HandsAndFace
                    && let Some(face_detector) = face_tracker.as_ref()
                {
                    match face_detector.detect(&frame) {
                        Ok(face) => detected_face = face,
                        Err(err) => error = Some(err.to_string()),
                    }
                }
                let inference_ms = started.elapsed().as_secs_f64() * 1000.0;
                (
                    sequence,
                    timestamp_ms,
                    cursors,
                    hands,
                    detected_face,
                    inference_ms,
                    error,
                )
            }
        };
        controller.record_inference(inference_ms);
        let metric = controller.metric(
            sequence,
            capture_ms,
            inference_ms,
            inference_ms,
            &provider_name,
        );
        let mut result = WorkerFrame {
            sequence,
            timestamp_ms,
            cursors,
            hands,
            face,
            metric,
            error,
        };
        if let Ok(mut slot) = latest.lock() {
            if slot.is_some() {
                controller.submit_frame(true);
            }
            result.metric.dropped = controller.take_pending_drops();
            *slot = Some(result);
        }
    }

    if let Some(path) = record_path {
        let outcome = if record_is_frames {
            dixi_vision::record_frame_bundle(path, &recorded_frames, settings, false)
        } else {
            dixi_vision::record_landmark_bundle(path, &recorded_landmarks, settings, false)
        };
        if let Err(err) = outcome {
            publish_error(&latest, &format!("record failed: {err}"));
            return;
        }
        if record_truncated {
            publish_error(
                &latest,
                &format!("recording stopped after {max_record_frames} frames"),
            );
        }
    }
}

fn publish_error(latest: &Arc<Mutex<Option<WorkerFrame>>>, message: &str) {
    if let Ok(mut slot) = latest.lock() {
        *slot = Some(WorkerFrame {
            sequence: 0,
            timestamp_ms: 0,
            cursors: Vec::new(),
            hands: Vec::new(),
            face: None,
            metric: FrameMetric {
                sequence: 0,
                capture_ms: 0,
                inference_ms: 0.0,
                pipeline_ms: 0.0,
                end_to_end_ms: 0.0,
                fps: 0.0,
                dropped: 0,
                provider: "none".into(),
            },
            error: Some(message.to_string()),
        });
    }
}

/// Applies a synthetic log and metric history for snapshot scenes.
pub fn seed_demo_state(engine: &mut Engine) {
    engine.state.status = AppStatus::Running;
    engine.state.metrics.push(FrameMetric {
        sequence: 1,
        capture_ms: 1200,
        inference_ms: 8.4,
        pipeline_ms: 8.4,
        end_to_end_ms: 8.4,
        fps: 30.0,
        dropped: 0,
        provider: "cpu".into(),
    });
    engine.state.logs.push(LogEntry {
        timestamp_ms: 1200,
        level: LogLevel::Info,
        target: "app".into(),
        message: "tracking running".into(),
    });
    engine.state.sync_chrome();
}

/// Launches the native control and projection windows.
pub fn launch_native(options: NativeLaunchOptions) -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let headless = args.iter().any(|arg| {
        matches!(
            arg.as_str(),
            "--snap" | "--tree" | "--html" | "--script" | "--list-windows" | "--help" | "-h"
        )
    });
    if !headless {
        verify_embedded_models().map_err(|err| err.to_string())?;
    }
    let mut engine = Engine::new(options.settings.clone(), options.config_root.clone());
    if options.start_calibration {
        engine.start_calibration();
    }
    if !headless
        && let Err(err) = engine.start_backend(
            options.camera_id.clone(),
            options.replay.clone(),
            options.record.clone(),
        )
    {
        engine.state.set_error(err.clone());
        if options.replay.is_some() {
            return Err(err);
        }
    }
    let shared = Arc::new(Mutex::new(engine));
    let requested_monitor = options.monitor_id.clone();
    let factory_shared = Arc::clone(&shared);
    let factory =
        move |displays: &[rune::Display]| -> Vec<rune::WindowSpec<crate::windows::WindowState>> {
            let monitors: Vec<MonitorInfo> = displays
                .iter()
                .enumerate()
                .map(|(index, display)| MonitorInfo {
                    index,
                    name: display
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("Display {}", index + 1)),
                    position: [display.position.0, display.position.1],
                    size: [display.size.0, display.size.1],
                    primary: display.primary,
                })
                .collect();
            let selected = requested_monitor_index(requested_monitor.as_deref(), &monitors)
                .and_then(|index| monitors.iter().find(|monitor| monitor.index == index))
                .or_else(|| crate::monitor::select_monitor(&monitors, None));
            let display_index = selected.map_or(0, |monitor| monitor.index);
            let display = displays.get(display_index).or_else(|| displays.first());
            crate::windows::build_windows(&factory_shared, selected, display)
        };
    rune::try_run_windows_with_args(rune::RunOptions::default(), args, factory)
        .map_err(|err| format!("native window startup failed: {err}"))?;
    if let Ok(mut engine) = shared.lock() {
        engine.shutdown();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_shutdown_joins_worker_within_one_second() {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let join = std::thread::spawn(move || {
            while !worker_stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        let mut backend = BackendHandle {
            stop,
            join: Some(join),
            capture: None,
            latest: Arc::new(Mutex::new(None)),
        };
        let started = Instant::now();
        backend.shutdown();
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
