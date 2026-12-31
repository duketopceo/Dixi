#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use dixi_vision::{
    CameraBackend, CameraDescriptor, CameraError, CameraSource, CaptureConfig, Frame, PixelFormat,
    RawFrame,
};

pub enum ReadStep {
    Frame(RawFrame),
    Fail(String),
}

pub struct Script {
    pub reads: Vec<ReadStep>,
    pub reopens: Vec<bool>,
}

impl Script {
    pub fn new(reads: Vec<ReadStep>, reopens: Vec<bool>) -> Self {
        Self { reads, reopens }
    }
}

pub struct FakeBackend {
    cameras: Vec<CameraDescriptor>,
    open_error: Option<String>,
    scripts: Mutex<VecDeque<Script>>,
    opens: AtomicUsize,
    reopen_attempts: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
}

impl FakeBackend {
    pub fn new(cameras: Vec<CameraDescriptor>) -> Self {
        Self {
            cameras,
            open_error: None,
            scripts: Mutex::new(VecDeque::new()),
            opens: AtomicUsize::new(0),
            reopen_attempts: Arc::new(AtomicUsize::new(0)),
            closed: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn failing(device_count: usize, reason: &str) -> Self {
        let mut backend = Self::new(
            (0..device_count)
                .map(|index| descriptor(&format!("fail-{index}")))
                .collect(),
        );
        backend.open_error = Some(reason.to_owned());
        backend
    }

    pub fn with_script(mut self, script: Script) -> Self {
        self.scripts
            .get_mut()
            .expect("scripts lock")
            .push_back(script);
        self
    }

    pub fn opens(&self) -> usize {
        self.opens.load(Ordering::SeqCst)
    }

    pub fn reopen_attempts(&self) -> usize {
        self.reopen_attempts.load(Ordering::SeqCst)
    }

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

impl CameraBackend for FakeBackend {
    fn list(&self) -> Result<Vec<CameraDescriptor>, CameraError> {
        Ok(self.cameras.clone())
    }

    fn open(
        &self,
        id: &str,
        _config: &CaptureConfig,
    ) -> Result<Box<dyn CameraSource>, CameraError> {
        if let Some(reason) = &self.open_error {
            return Err(CameraError::OpenFailed {
                device: id.to_owned(),
                reason: reason.clone(),
            });
        }
        if !self.cameras.iter().any(|camera| camera.id == id) {
            return Err(CameraError::OpenFailed {
                device: id.to_owned(),
                reason: "no such camera".into(),
            });
        }
        self.opens.fetch_add(1, Ordering::SeqCst);
        let script = self
            .scripts
            .lock()
            .expect("scripts lock")
            .pop_front()
            .unwrap_or_else(|| Script::new(Vec::new(), Vec::new()));
        Ok(Box::new(FakeSource {
            device: id.to_owned(),
            reads: script.reads.into(),
            reopens: script.reopens.into(),
            reopen_attempts: Arc::clone(&self.reopen_attempts),
            closed: Arc::clone(&self.closed),
        }))
    }
}

struct FakeSource {
    device: String,
    reads: VecDeque<ReadStep>,
    reopens: VecDeque<bool>,
    reopen_attempts: Arc<AtomicUsize>,
    closed: Arc<AtomicBool>,
}

impl CameraSource for FakeSource {
    fn read_frame(&mut self) -> Result<RawFrame, CameraError> {
        match self.reads.pop_front() {
            Some(ReadStep::Frame(frame)) => Ok(frame),
            Some(ReadStep::Fail(reason)) => Err(CameraError::Backend {
                device: self.device.clone(),
                reason,
            }),
            None => {
                thread::sleep(Duration::from_millis(2));
                Err(CameraError::Backend {
                    device: self.device.clone(),
                    reason: "script exhausted".into(),
                })
            }
        }
    }

    fn reopen(&mut self) -> Result<bool, CameraError> {
        self.reopen_attempts.fetch_add(1, Ordering::SeqCst);
        Ok(self.reopens.pop_front().unwrap_or(false))
    }

    fn close(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

pub fn descriptor(id: &str) -> CameraDescriptor {
    CameraDescriptor {
        id: id.to_owned(),
        name: format!("Camera {id}"),
    }
}

pub fn fast_config(reconnect_ms: u64) -> CaptureConfig {
    CaptureConfig {
        target_fps: 0,
        reconnect_interval: Duration::from_millis(reconnect_ms),
    }
}

pub fn yuyv_frame(width: u32, height: u32, luma: u8) -> RawFrame {
    let mut data = Vec::with_capacity((width * height * 2) as usize);
    for _ in 0..(width * height / 2) {
        data.extend_from_slice(&[luma, 128, luma, 128]);
    }
    RawFrame {
        width,
        height,
        format: PixelFormat::Yuyv,
        data,
        captured_at: Instant::now(),
    }
}

pub fn rgb_frame(width: u32, height: u32, rgb: [u8; 3]) -> RawFrame {
    let mut data = Vec::with_capacity((width * height * 3) as usize);
    for _ in 0..(width * height) {
        data.extend_from_slice(&rgb);
    }
    RawFrame {
        width,
        height,
        format: PixelFormat::Rgb,
        data,
        captured_at: Instant::now(),
    }
}

pub fn test_frame(sequence: u64) -> Frame {
    Frame::new(1, 1, vec![0, 0, 0], sequence, Instant::now()).expect("frame")
}
