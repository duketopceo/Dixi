use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use dixi_core::clock::{Clock, VirtualClock};
use dixi_core::gesture::Gesture;
use dixi_core::scene::{Hand, Scene, SceneFrame};
use dixi_core::scenes::draw::DrawScene;
use dixi_core::settings::Settings;
use dixi_vision::{
    BUNDLE_MANIFEST_FILE, BundleKind, Frame, LandmarkReplay, RecordedCursor, RecordedFrame,
    ReplayError, load_bundle, record_frame_bundle, record_landmark_bundle,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_path(name: &str) -> PathBuf {
    let id = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
    let path = std::env::temp_dir().join(format!("dixi-replay-{}-{id}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    path
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sessions")
        .join(name)
}

fn recorded(sequence: u64, timestamp_ms: u64) -> RecordedFrame {
    RecordedFrame {
        sequence,
        timestamp_ms,
        cursors: vec![RecordedCursor {
            hand: Hand::Right,
            position: [0.2 + sequence as f64 * 0.05, 0.3],
            pinching: true,
            gesture: Gesture::Pinch,
        }],
        hands: Vec::new(),
        face: None,
    }
}

#[test]
fn recording_ten_landmark_frames_writes_ten_hashed_entries() {
    let path = temp_path("ten");
    let frames: Vec<_> = (0..10).map(|i| recorded(i, i * 33)).collect();
    let manifest = record_landmark_bundle(&path, &frames, Settings::default(), false).unwrap();
    assert_eq!(manifest.kind, BundleKind::Landmarks);
    assert_eq!(manifest.entries.len(), 10);
    for (i, entry) in manifest.entries.iter().enumerate() {
        assert_eq!(entry.sequence, i as u64);
        assert_eq!(entry.timestamp_ms, i as u64 * 33);
        assert_eq!(entry.sha256.len(), 64);
        assert!(path.join(&entry.file).is_file());
    }
    let (loaded, _) = load_bundle(&path).unwrap();
    assert_eq!(loaded, manifest);
    let _ = fs::remove_dir_all(path);
}

#[test]
fn replaying_landmark_bundle_twice_is_identical_and_uses_manifest_timestamps() {
    let path = fixture("landmark_bundle");
    let replay = |path: &Path| {
        let mut bundle = LandmarkReplay::open(path).unwrap();
        let mut draw = DrawScene::new();
        let mut clock = VirtualClock::new(0);
        let mut models = Vec::new();
        while let Some(frame) = bundle.next_frame().unwrap() {
            clock.set(frame.timestamp_ms);
            let cursors: Vec<_> = frame
                .cursors
                .iter()
                .map(|cursor| dixi_core::scene::CursorState {
                    hand: cursor.hand,
                    position: cursor.position,
                    pinching: cursor.pinching,
                    gesture: cursor.gesture,
                })
                .collect();
            let model = draw.reduce(&SceneFrame {
                cursors: &cursors,
                face: frame.face.as_ref(),
                dt_secs: 0.1,
            });
            models.push((clock.now_ms(), model));
        }
        models
    };
    let first = replay(&path);
    let second = replay(&path);
    assert_eq!(first, second);
    assert_eq!(first.len(), 2);
    assert_eq!(first[1].0, 100);
    assert_eq!(first[1].1.strokes[0].points.len(), 2);
}

#[test]
fn frame_bundle_replays_compressed_frames_in_order() {
    let path = fixture("short_frame_bundle");
    let mut replay = dixi_vision::FrameReplay::open(&path).unwrap();
    let (t0, s0, f0) = replay.next_frame().unwrap().unwrap();
    assert_eq!((t0, s0, f0.width, f0.height), (0, 0, 8, 8));
    let (t1, s1, f1) = replay.next_frame().unwrap().unwrap();
    assert_eq!((t1, s1), (50, 1));
    assert_ne!(f0.rgb, f1.rgb);
    assert!(replay.next_frame().unwrap().is_none());
}

#[test]
fn missing_frame_file_returns_typed_error_naming_the_file() {
    let path = temp_path("missing");
    let frame = Frame::new(2, 2, vec![0; 12], 0, Instant::now()).unwrap();
    let manifest = record_frame_bundle(&path, &[(0, frame)], Settings::default(), false).unwrap();
    let missing = manifest.entries[0].file.clone();
    fs::remove_file(path.join(&missing)).unwrap();
    let mut replay = dixi_vision::FrameReplay::open(&path).unwrap();
    let err = replay.next_frame().unwrap_err();
    match err {
        ReplayError::MissingFile { file } => assert_eq!(file, missing),
        other => panic!("unexpected error: {other}"),
    }
    let _ = fs::remove_dir_all(path);
}

#[test]
fn recording_refuses_existing_path_unless_overwrite() {
    let path = temp_path("overwrite");
    let frame = Frame::new(2, 2, vec![0; 12], 0, Instant::now()).unwrap();
    record_frame_bundle(&path, &[(0, frame.clone())], Settings::default(), false).unwrap();
    let err =
        record_frame_bundle(&path, &[(0, frame.clone())], Settings::default(), false).unwrap_err();
    assert!(matches!(err, ReplayError::AlreadyExists { .. }));
    let manifest = record_frame_bundle(&path, &[(0, frame)], Settings::default(), true).unwrap();
    assert_eq!(manifest.entries.len(), 1);
    assert!(path.join(BUNDLE_MANIFEST_FILE).is_file());
    let _ = fs::remove_dir_all(path);
}
