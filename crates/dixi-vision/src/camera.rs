//! Camera enumeration, device claims, latest-wins frame slots, and the capture thread.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::error::CameraError;
use crate::frame::{Frame, RawFrame, convert_raw};

/// Default capture rate cap, matching the plan's 30 fps ceiling.
pub const DEFAULT_TARGET_FPS: u32 = 30;
/// Default wait between reopen attempts after a disconnect.
pub const DEFAULT_RECONNECT_INTERVAL: Duration = Duration::from_secs(1);

/// Camera or video-capture device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraDescriptor {
    /// Stable backend identifier accepted by [`CameraBackend::open`].
    pub id: String,
    /// Human-readable device name.
    pub name: String,
}

/// Lifecycle state of a capture service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureState {
    Starting,
    Streaming,
    Disconnected,
    Stopped,
}

/// Events emitted by the capture thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureEvent {
    /// The device is open and producing frames.
    Ready { device: String },
    /// A frame read failed; recovery attempts are underway.
    Disconnected { device: String, reason: String },
    /// The capture thread exited.
    Stopped { device: String },
}

/// Capture settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureConfig {
    /// Frame rate cap; `0` disables pacing.
    pub target_fps: u32,
    /// Delay between reopen attempts while disconnected.
    pub reconnect_interval: Duration,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            target_fps: DEFAULT_TARGET_FPS,
            reconnect_interval: DEFAULT_RECONNECT_INTERVAL,
        }
    }
}

/// One open camera device.
pub trait CameraSource: Send {
    /// Reads the next frame, blocking up to the driver timeout.
    fn read_frame(&mut self) -> Result<RawFrame, CameraError>;
    /// Attempts to reopen after a failure. `Ok(true)` means frames can resume.
    fn reopen(&mut self) -> Result<bool, CameraError>;
    /// Releases the device.
    fn close(&mut self);
}

/// Platform backend for listing and opening cameras.
pub trait CameraBackend: Send + Sync {
    /// Lists available cameras.
    fn list(&self) -> Result<Vec<CameraDescriptor>, CameraError>;
    /// Opens the camera with the given descriptor id.
    fn open(&self, id: &str, config: &CaptureConfig) -> Result<Box<dyn CameraSource>, CameraError>;
}

/// Lists cameras through a backend.
pub fn list_cameras_with(
    backend: &dyn CameraBackend,
) -> Result<Vec<CameraDescriptor>, CameraError> {
    backend.list()
}

fn active_devices() -> &'static Mutex<HashSet<String>> {
    static ACTIVE: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Exclusive claim on a device id while a capture service is alive.
#[derive(Debug)]
pub struct DeviceClaim {
    id: String,
}

impl Drop for DeviceClaim {
    fn drop(&mut self) {
        if let Ok(mut active) = active_devices().lock() {
            active.remove(&self.id);
        }
    }
}

/// Claims a device id, refusing a second concurrent open.
pub fn claim_device(id: &str) -> Result<DeviceClaim, CameraError> {
    let mut active = active_devices().lock().map_err(|_| CameraError::Backend {
        device: id.to_owned(),
        reason: "device registry lock poisoned".into(),
    })?;
    if !active.insert(id.to_owned()) {
        return Err(CameraError::AlreadyOpen {
            device: id.to_owned(),
        });
    }
    Ok(DeviceClaim { id: id.to_owned() })
}

/// Counters reported by a [`LatestSlot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotCounters {
    /// Frames published by the producer.
    pub produced: u64,
    /// Frames handed to the consumer.
    pub consumed: u64,
    /// Unconsumed frames overwritten by a newer frame.
    pub dropped: u64,
}

#[derive(Debug, Default)]
struct SlotState {
    latest: Option<Frame>,
    produced: u64,
    consumed: u64,
    dropped: u64,
}

/// Single-frame slot where a newer frame overwrites an unconsumed one.
#[derive(Debug, Default)]
pub struct LatestSlot {
    state: Mutex<SlotState>,
}

impl LatestSlot {
    /// Creates an empty slot.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Publishes a frame. Returns `true` when an unconsumed frame was dropped.
    pub fn publish(&self, frame: Frame) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        state.produced = state.produced.saturating_add(1);
        let dropped = state.latest.is_some();
        if dropped {
            state.dropped = state.dropped.saturating_add(1);
        }
        state.latest = Some(frame);
        dropped
    }

    /// Takes the newest frame, if any.
    pub fn take_latest(&self) -> Option<Frame> {
        let Ok(mut state) = self.state.lock() else {
            return None;
        };
        let frame = state.latest.take();
        if frame.is_some() {
            state.consumed = state.consumed.saturating_add(1);
        }
        frame
    }

    /// Current counters.
    #[must_use]
    pub fn counters(&self) -> SlotCounters {
        let Ok(state) = self.state.lock() else {
            return SlotCounters::default();
        };
        SlotCounters {
            produced: state.produced,
            consumed: state.consumed,
            dropped: state.dropped,
        }
    }
}

/// Cloneable handle to the capture thread's event channel.
#[derive(Clone)]
pub struct EventStream {
    receiver: Arc<Mutex<mpsc::Receiver<CaptureEvent>>>,
}

impl EventStream {
    /// Receives one event, waiting up to `timeout`.
    pub fn recv_timeout(&self, timeout: Duration) -> Result<CaptureEvent, mpsc::RecvTimeoutError> {
        match self.receiver.lock() {
            Ok(receiver) => receiver.recv_timeout(timeout),
            Err(_) => Err(mpsc::RecvTimeoutError::Disconnected),
        }
    }

    /// Receives one event without waiting.
    pub fn try_recv(&self) -> Result<CaptureEvent, mpsc::TryRecvError> {
        match self.receiver.lock() {
            Ok(receiver) => receiver.try_recv(),
            Err(_) => Err(mpsc::TryRecvError::Disconnected),
        }
    }
}

/// Running capture service with a background thread.
pub struct CaptureService {
    device: String,
    slot: Arc<LatestSlot>,
    events: EventStream,
    state: Arc<Mutex<CaptureState>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl CaptureService {
    /// Claims the device, opens it through `backend`, and starts capturing.
    pub fn start(
        backend: &dyn CameraBackend,
        id: &str,
        config: CaptureConfig,
    ) -> Result<Self, CameraError> {
        let claim = claim_device(id)?;
        let source = backend.open(id, &config)?;
        Self::spawn(source, id.to_owned(), config, Some(claim))
    }

    /// Starts capturing from an already-open source without a device claim.
    pub fn start_with_source(
        source: Box<dyn CameraSource>,
        device: impl Into<String>,
        config: CaptureConfig,
    ) -> Result<Self, CameraError> {
        Self::spawn(source, device.into(), config, None)
    }

    fn spawn(
        source: Box<dyn CameraSource>,
        device: String,
        config: CaptureConfig,
        claim: Option<DeviceClaim>,
    ) -> Result<Self, CameraError> {
        let slot = Arc::new(LatestSlot::new());
        let (sender, receiver) = mpsc::channel();
        let events = EventStream {
            receiver: Arc::new(Mutex::new(receiver)),
        };
        let state = Arc::new(Mutex::new(CaptureState::Starting));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = Worker {
            source,
            device: device.clone(),
            config,
            slot: Arc::clone(&slot),
            sender,
            state: Arc::clone(&state),
            stop: Arc::clone(&stop),
            _claim: claim,
        };
        let thread = thread::Builder::new()
            .name("dixi-capture".into())
            .spawn(move || worker.run())
            .map_err(|err| CameraError::ThreadSpawn {
                reason: err.to_string(),
            })?;
        Ok(Self {
            device,
            slot,
            events,
            state,
            stop,
            thread: Some(thread),
        })
    }

    /// Device identifier.
    #[must_use]
    pub fn device(&self) -> &str {
        &self.device
    }

    /// Shared latest-wins slot.
    #[must_use]
    pub fn slot(&self) -> Arc<LatestSlot> {
        Arc::clone(&self.slot)
    }

    /// Takes the newest unconsumed frame.
    pub fn take_latest(&self) -> Option<Frame> {
        self.slot.take_latest()
    }

    /// Slot counters.
    #[must_use]
    pub fn counters(&self) -> SlotCounters {
        self.slot.counters()
    }

    /// Current lifecycle state.
    #[must_use]
    pub fn state(&self) -> CaptureState {
        self.state
            .lock()
            .map_or(CaptureState::Stopped, |state| *state)
    }

    /// Cloneable event handle.
    #[must_use]
    pub fn events(&self) -> EventStream {
        self.events.clone()
    }

    /// Stops the thread and releases the device claim.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for CaptureService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct Worker {
    source: Box<dyn CameraSource>,
    device: String,
    config: CaptureConfig,
    slot: Arc<LatestSlot>,
    sender: mpsc::Sender<CaptureEvent>,
    state: Arc<Mutex<CaptureState>>,
    stop: Arc<AtomicBool>,
    _claim: Option<DeviceClaim>,
}

impl Worker {
    fn run(mut self) {
        self.set_state(CaptureState::Streaming);
        self.emit(CaptureEvent::Ready {
            device: self.device.clone(),
        });
        let min_interval = if self.config.target_fps == 0 {
            None
        } else {
            Some(Duration::from_secs_f64(
                1.0 / f64::from(self.config.target_fps),
            ))
        };
        let mut sequence: u64 = 0;
        while !self.stop.load(Ordering::SeqCst) {
            let cycle_start = Instant::now();
            match self.source.read_frame() {
                Ok(raw) => match convert_raw(raw, sequence) {
                    Ok(frame) => {
                        sequence = sequence.saturating_add(1);
                        self.slot.publish(frame);
                        if let Some(interval) = min_interval {
                            let elapsed = cycle_start.elapsed();
                            if elapsed < interval {
                                sleep_until_stop(&self.stop, interval - elapsed);
                            }
                        }
                    }
                    Err(err) => {
                        self.recover(&err.to_string());
                    }
                },
                Err(err) => {
                    self.recover(&err.to_string());
                }
            }
        }
        self.source.close();
        self.set_state(CaptureState::Stopped);
        self.emit(CaptureEvent::Stopped {
            device: self.device.clone(),
        });
    }

    fn recover(&mut self, reason: &str) {
        self.set_state(CaptureState::Disconnected);
        self.emit(CaptureEvent::Disconnected {
            device: self.device.clone(),
            reason: reason.to_owned(),
        });
        while !self.stop.load(Ordering::SeqCst) {
            if let Ok(true) = self.source.reopen() {
                self.set_state(CaptureState::Streaming);
                self.emit(CaptureEvent::Ready {
                    device: self.device.clone(),
                });
                return;
            }
            let delay = self.config.reconnect_interval.max(Duration::from_millis(1));
            sleep_until_stop(&self.stop, delay);
        }
    }

    fn set_state(&self, next: CaptureState) {
        if let Ok(mut state) = self.state.lock() {
            *state = next;
        }
    }

    fn emit(&self, event: CaptureEvent) {
        let _ = self.sender.send(event);
    }
}

fn sleep_until_stop(stop: &AtomicBool, duration: Duration) {
    let deadline = Instant::now() + duration;
    while !stop.load(Ordering::SeqCst) {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        thread::sleep((deadline - now).min(Duration::from_millis(5)));
    }
}

/// Platform cameras through `nokhwa`.
#[derive(Debug, Default, Clone, Copy)]
pub struct NokhwaBackend;

impl CameraBackend for NokhwaBackend {
    fn list(&self) -> Result<Vec<CameraDescriptor>, CameraError> {
        let cameras = nokhwa::query(nokhwa::utils::ApiBackend::Auto).map_err(|err| {
            CameraError::EnumerateFailed {
                reason: err.to_string(),
            }
        })?;
        Ok(cameras
            .into_iter()
            .map(|info| CameraDescriptor {
                id: camera_index_id(info.index()),
                name: info.human_name().to_string(),
            })
            .collect())
    }

    fn open(
        &self,
        id: &str,
        _config: &CaptureConfig,
    ) -> Result<Box<dyn CameraSource>, CameraError> {
        let index = parse_camera_index(id).map_err(|reason| CameraError::OpenFailed {
            device: id.to_owned(),
            reason,
        })?;
        let (commands, thread) =
            spawn_nokhwa_worker(id, index).map_err(|reason| CameraError::OpenFailed {
                device: id.to_owned(),
                reason,
            })?;
        Ok(Box::new(NokhwaSource {
            device: id.to_owned(),
            commands,
            thread: Some(thread),
        }))
    }
}

fn camera_index_id(index: &nokhwa::utils::CameraIndex) -> String {
    match index {
        nokhwa::utils::CameraIndex::Index(number) => number.to_string(),
        nokhwa::utils::CameraIndex::String(name) => name.clone(),
    }
}

fn parse_camera_index(id: &str) -> Result<nokhwa::utils::CameraIndex, String> {
    if id.is_empty() {
        return Err("camera id is empty".into());
    }
    if let Ok(number) = id.parse::<u32>() {
        return Ok(nokhwa::utils::CameraIndex::Index(number));
    }
    Ok(nokhwa::utils::CameraIndex::String(id.to_owned()))
}

type OpenCameraResult = Result<(nokhwa::Camera, nokhwa::utils::FrameFormat), String>;

fn select_yuyv_format(
    formats: &[nokhwa::utils::CameraFormat],
) -> Option<nokhwa::utils::CameraFormat> {
    formats
        .iter()
        .filter(|format| format.format() == nokhwa::utils::FrameFormat::YUYV)
        .copied()
        .max_by_key(|format| (format.frame_rate(), format.resolution()))
}

fn open_nokhwa_camera(index: &nokhwa::utils::CameraIndex, device: &str) -> OpenCameraResult {
    use nokhwa::utils::{FrameFormat, RequestedFormat, RequestedFormatType};

    let yuyv_only = RequestedFormat::with_formats(RequestedFormatType::None, &[FrameFormat::YUYV]);
    let mut camera = nokhwa::Camera::new(index.clone(), yuyv_only)
        .map_err(|err| format!("camera {device}: YUYV negotiation failed: {err}"))?;
    let compatible = camera
        .compatible_camera_formats()
        .map_err(|err| format!("camera {device}: cannot list compatible formats: {err}"))?;
    let selected = select_yuyv_format(&compatible).ok_or_else(|| {
        format!(
            "camera {device}: no YUYV format among {} compatible formats",
            compatible.len()
        )
    })?;
    camera
        .set_camera_requset(RequestedFormat::with_formats(
            RequestedFormatType::Exact(selected),
            &[FrameFormat::YUYV],
        ))
        .map_err(|err| format!("camera {device}: cannot select YUYV {selected}: {err}"))?;
    camera.open_stream().map_err(|err| err.to_string())?;
    let format = camera.camera_format().format();
    Ok((camera, format))
}

enum IoCommand {
    Read(mpsc::SyncSender<Result<RawFrame, CameraError>>),
    Reopen(mpsc::SyncSender<bool>),
    Close,
}

fn spawn_nokhwa_worker(
    device: &str,
    index: nokhwa::utils::CameraIndex,
) -> Result<(mpsc::Sender<IoCommand>, JoinHandle<()>), String> {
    let (init_sender, init_receiver) = mpsc::sync_channel(1);
    let (command_sender, command_receiver) = mpsc::channel();
    let thread_device = device.to_owned();
    let thread = thread::Builder::new()
        .name("dixi-camera-io".into())
        .spawn(move || match open_nokhwa_camera(&index, &thread_device) {
            Ok((camera, format)) => {
                let _ = init_sender.send(Ok(()));
                nokhwa_io_loop(thread_device, index, camera, format, command_receiver);
            }
            Err(reason) => {
                let _ = init_sender.send(Err(reason));
            }
        })
        .map_err(|err| err.to_string())?;
    match init_receiver.recv() {
        Ok(Ok(())) => Ok((command_sender, thread)),
        Ok(Err(reason)) => {
            let _ = thread.join();
            Err(reason)
        }
        Err(_) => {
            let _ = thread.join();
            Err("camera worker exited during open".into())
        }
    }
}

fn nokhwa_io_loop(
    device: String,
    index: nokhwa::utils::CameraIndex,
    camera: nokhwa::Camera,
    mut format: nokhwa::utils::FrameFormat,
    receiver: mpsc::Receiver<IoCommand>,
) {
    let mut camera = Some(camera);
    while let Ok(command) = receiver.recv() {
        match command {
            IoCommand::Read(reply) => {
                let result = match camera.as_mut() {
                    Some(open_camera) => read_nokhwa_frame(open_camera, format, &device),
                    None => Err(CameraError::Backend {
                        device: device.clone(),
                        reason: "camera is not open".into(),
                    }),
                };
                let _ = reply.send(result);
            }
            IoCommand::Reopen(reply) => {
                if let Some(mut open_camera) = camera.take() {
                    let _ = open_camera.stop_stream();
                }
                match open_nokhwa_camera(&index, &device) {
                    Ok((opened, opened_format)) => {
                        camera = Some(opened);
                        format = opened_format;
                        let _ = reply.send(true);
                    }
                    Err(_) => {
                        let _ = reply.send(false);
                    }
                }
            }
            IoCommand::Close => {
                if let Some(mut open_camera) = camera.take() {
                    let _ = open_camera.stop_stream();
                }
                break;
            }
        }
    }
}

fn read_nokhwa_frame(
    camera: &mut nokhwa::Camera,
    format: nokhwa::utils::FrameFormat,
    device: &str,
) -> Result<RawFrame, CameraError> {
    use nokhwa::utils::FrameFormat;

    let buffer = camera.frame().map_err(|err| CameraError::Backend {
        device: device.to_owned(),
        reason: err.to_string(),
    })?;
    let resolution = buffer.resolution();
    let pixel_format = match format {
        FrameFormat::YUYV => crate::frame::PixelFormat::Yuyv,
        FrameFormat::RAWRGB => crate::frame::PixelFormat::Rgb,
        other => {
            return Err(CameraError::Backend {
                device: device.to_owned(),
                reason: format!("unsupported negotiated frame format {other:?}"),
            });
        }
    };
    Ok(RawFrame {
        width: resolution.width(),
        height: resolution.height(),
        format: pixel_format,
        data: buffer.buffer().to_vec(),
        captured_at: Instant::now(),
    })
}

struct NokhwaSource {
    device: String,
    commands: mpsc::Sender<IoCommand>,
    thread: Option<JoinHandle<()>>,
}

impl CameraSource for NokhwaSource {
    fn read_frame(&mut self) -> Result<RawFrame, CameraError> {
        let (reply, response) = mpsc::sync_channel(1);
        if self.commands.send(IoCommand::Read(reply)).is_err() {
            return Err(CameraError::Backend {
                device: self.device.clone(),
                reason: "camera worker stopped".into(),
            });
        }
        match response.recv() {
            Ok(result) => result,
            Err(_) => Err(CameraError::Backend {
                device: self.device.clone(),
                reason: "camera worker exited while reading".into(),
            }),
        }
    }

    fn reopen(&mut self) -> Result<bool, CameraError> {
        if self.thread.is_none() {
            return Ok(false);
        }
        let (reply, response) = mpsc::sync_channel(1);
        if self.commands.send(IoCommand::Reopen(reply)).is_err() {
            return Ok(false);
        }
        Ok(response.recv().unwrap_or(false))
    }

    fn close(&mut self) {
        let _ = self.commands.send(IoCommand::Close);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for NokhwaSource {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::{camera_index_id, parse_camera_index, select_yuyv_format};
    use nokhwa::utils::{CameraFormat, CameraIndex, FrameFormat, Resolution};

    #[test]
    fn numeric_ids_parse_as_indexes() {
        let parsed = parse_camera_index("0").expect("numeric id parses");
        assert!(matches!(parsed, CameraIndex::Index(0)));
        assert_eq!(camera_index_id(&parsed), "0");
    }

    #[test]
    fn non_numeric_ids_parse_as_strings() {
        let parsed = parse_camera_index("usb-cam").expect("named id parses");
        assert!(matches!(&parsed, CameraIndex::String(name) if name == "usb-cam"));
        assert_eq!(camera_index_id(&parsed), "usb-cam");
    }

    #[test]
    fn empty_ids_are_rejected() {
        let error = parse_camera_index("").expect_err("empty id is rejected");
        assert!(error.contains("empty"));
    }

    #[test]
    fn selects_highest_frame_rate_yuyv_format() {
        let formats = vec![
            CameraFormat::new_from(1920, 1080, FrameFormat::MJPEG, 60),
            CameraFormat::new_from(1280, 720, FrameFormat::YUYV, 10),
            CameraFormat::new_from(640, 480, FrameFormat::YUYV, 30),
            CameraFormat::new_from(800, 600, FrameFormat::YUYV, 20),
        ];
        let selected = select_yuyv_format(&formats).expect("YUYV exists");
        assert_eq!(selected.format(), FrameFormat::YUYV);
        assert_eq!(selected.resolution(), Resolution::new(640, 480));
        assert_eq!(selected.frame_rate(), 30);
    }

    #[test]
    fn prefers_highest_resolution_at_equal_frame_rate() {
        let formats = vec![
            CameraFormat::new_from(640, 480, FrameFormat::YUYV, 30),
            CameraFormat::new_from(1280, 720, FrameFormat::YUYV, 30),
        ];
        let selected = select_yuyv_format(&formats).expect("YUYV exists");
        assert_eq!(selected.resolution(), Resolution::new(1280, 720));
    }

    #[test]
    fn rejects_format_lists_without_yuyv() {
        let formats = vec![CameraFormat::new_from(1920, 1080, FrameFormat::MJPEG, 60)];
        assert!(select_yuyv_format(&formats).is_none());
    }
}
