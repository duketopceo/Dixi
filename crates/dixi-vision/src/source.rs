//! Source abstraction shared by live camera capture and bundle replay.

use std::sync::Arc;
use std::time::Instant;

use crate::camera::LatestSlot;
use crate::frame::Frame;
use crate::replay::{FrameReplay, LandmarkReplay, RecordedFrame, ReplayError};

/// One item yielded by a tracking source.
#[derive(Debug)]
pub enum SourceItem {
    /// A camera or recorded RGB frame that still needs inference.
    Frame {
        timestamp_ms: u64,
        sequence: u64,
        frame: Frame,
    },
    /// A recorded landmark frame that can go straight to core reducers.
    Landmarks(RecordedFrame),
}

/// Pull-based source of tracking input.
pub trait FrameSource: Send {
    /// Human-readable source name.
    fn name(&self) -> &str;
    /// Returns the next item, or `None` at the end of a bundle or when idle.
    fn next_item(&mut self) -> Result<Option<SourceItem>, ReplayError>;
}

/// Polls a live latest-wins frame slot without blocking the UI thread.
pub struct LiveSource {
    name: String,
    slot: Arc<LatestSlot>,
    origin: Instant,
}

impl LiveSource {
    #[must_use]
    pub fn new(name: impl Into<String>, slot: Arc<LatestSlot>) -> Self {
        Self {
            name: name.into(),
            slot,
            origin: Instant::now(),
        }
    }
}

impl FrameSource for LiveSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn next_item(&mut self) -> Result<Option<SourceItem>, ReplayError> {
        let Some(frame) = self.slot.take_latest() else {
            return Ok(None);
        };
        let timestamp_ms = u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        let sequence = frame.sequence;
        Ok(Some(SourceItem::Frame {
            timestamp_ms,
            sequence,
            frame,
        }))
    }
}

/// Deterministically replays a landmark bundle.
pub struct LandmarkSource {
    name: String,
    replay: LandmarkReplay,
}

impl LandmarkSource {
    pub fn open(name: impl Into<String>, path: &std::path::Path) -> Result<Self, ReplayError> {
        Ok(Self {
            name: name.into(),
            replay: LandmarkReplay::open(path)?,
        })
    }
}

impl FrameSource for LandmarkSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn next_item(&mut self) -> Result<Option<SourceItem>, ReplayError> {
        Ok(self.replay.next_frame()?.map(SourceItem::Landmarks))
    }
}

/// Replays compressed frames for real model inference.
pub struct FrameBundleSource {
    name: String,
    replay: FrameReplay,
}

impl FrameBundleSource {
    pub fn open(name: impl Into<String>, path: &std::path::Path) -> Result<Self, ReplayError> {
        Ok(Self {
            name: name.into(),
            replay: FrameReplay::open(path)?,
        })
    }
}

impl FrameSource for FrameBundleSource {
    fn name(&self) -> &str {
        &self.name
    }

    fn next_item(&mut self) -> Result<Option<SourceItem>, ReplayError> {
        Ok(self
            .replay
            .next_frame()?
            .map(|(timestamp_ms, sequence, frame)| SourceItem::Frame {
                timestamp_ms,
                sequence,
                frame,
            }))
    }
}
