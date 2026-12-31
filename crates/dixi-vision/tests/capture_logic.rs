mod common;

use std::thread;
use std::time::{Duration, Instant};

use common::{
    FakeBackend, ReadStep, Script, descriptor, fast_config, rgb_frame, test_frame, yuyv_frame,
};
use dixi_vision::{
    CameraError, CaptureConfig, CaptureEvent, CaptureService, CaptureState, EventStream, Frame,
    LatestSlot, PixelFormat, RawFrame, claim_device, convert_raw, yuyv_to_rgb,
};

fn next_event(events: &EventStream, timeout: Duration) -> CaptureEvent {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            panic!("timed out waiting for capture event");
        }
        match events.recv_timeout(remaining.min(Duration::from_millis(25))) {
            Ok(event) => return event,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                panic!("capture event channel disconnected")
            }
        }
    }
}

fn wait_for_kind(
    events: &EventStream,
    predicate: impl Fn(&CaptureEvent) -> bool,
    timeout: Duration,
) -> CaptureEvent {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        let event = next_event(events, remaining);
        if predicate(&event) {
            return event;
        }
    }
}

fn collect_until_sequence(slot: &LatestSlot, target: u64, timeout: Duration) -> Vec<Frame> {
    let deadline = Instant::now() + timeout;
    let mut frames = Vec::new();
    loop {
        if let Some(frame) = slot.take_latest() {
            let sequence = frame.sequence;
            frames.push(frame);
            if sequence == target {
                return frames;
            }
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for frame sequence {target}");
        }
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn latest_slot_keeps_newest_and_counts_drops() {
    let slot = LatestSlot::new();
    assert_eq!(slot.counters().produced, 0);
    assert!(slot.take_latest().is_none());

    assert!(!slot.publish(test_frame(1)));
    let first = slot.take_latest().expect("frame 1 present");
    assert_eq!(first.sequence, 1);
    assert!(slot.take_latest().is_none());

    for sequence in 2..=6 {
        slot.publish(test_frame(sequence));
    }
    let last = slot.take_latest().expect("frame 6 present");
    assert_eq!(last.sequence, 6);
    assert!(slot.take_latest().is_none());

    let counters = slot.counters();
    assert_eq!(counters.produced, 6);
    assert_eq!(counters.consumed, 2);
    assert_eq!(counters.dropped, 4);
}

#[test]
fn capture_thread_publishes_paced_frames_in_order() {
    let script = Script::new(
        vec![
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
            ReadStep::Frame(rgb_frame(2, 2, [10, 20, 30])),
            ReadStep::Frame(yuyv_frame(2, 2, 235)),
        ],
        Vec::new(),
    );
    let backend = FakeBackend::new(vec![descriptor("pace-order")]).with_script(script);
    let config = CaptureConfig {
        target_fps: 60,
        reconnect_interval: Duration::from_millis(10),
    };
    let service =
        CaptureService::start(&backend, "pace-order", config).expect("capture service starts");
    assert_eq!(service.device(), "pace-order");
    let events = service.events();
    let slot = service.slot();

    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "pace-order".into()
        }
    );
    assert_eq!(service.state(), CaptureState::Streaming);

    let frames = collect_until_sequence(&slot, 2, Duration::from_secs(3));
    let sequences: Vec<u64> = frames.iter().map(|frame| frame.sequence).collect();
    assert_eq!(sequences, vec![0, 1, 2]);

    assert_eq!((frames[0].width, frames[0].height), (2, 2));
    assert_eq!(frames[0].rgb, vec![121; 12]);
    assert_eq!(frames[1].rgb, [10, 20, 30].repeat(4));
    assert_eq!(frames[2].rgb, vec![255; 12]);

    let counters = service.counters();
    assert_eq!(counters.produced, 3);
    assert_eq!(counters.consumed, 3);
    assert_eq!(counters.dropped, 0);

    service.stop();
    assert!(backend.is_closed());
}

#[test]
fn disconnect_emits_event_and_recovers_on_reopen() {
    let script = Script::new(
        vec![
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
            ReadStep::Fail("unplugged".into()),
            ReadStep::Frame(yuyv_frame(2, 2, 200)),
        ],
        vec![false, true],
    );
    let backend = FakeBackend::new(vec![descriptor("disc-recover")]).with_script(script);
    let service = CaptureService::start(&backend, "disc-recover", fast_config(5))
        .expect("capture service starts");
    let events = service.events();
    let slot = service.slot();

    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "disc-recover".into()
        }
    );
    match next_event(&events, Duration::from_secs(2)) {
        CaptureEvent::Disconnected { device, reason } => {
            assert_eq!(device, "disc-recover");
            assert!(reason.contains("unplugged"), "reason was {reason}");
        }
        other => panic!("expected Disconnected, got {other:?}"),
    }
    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "disc-recover".into()
        }
    );

    let frames = collect_until_sequence(&slot, 1, Duration::from_secs(2));
    let last = frames.last().expect("at least one frame");
    assert_eq!(last.sequence, 1);
    assert_eq!(last.width, 2);

    let counters = service.counters();
    assert_eq!(counters.produced, 2);
    assert_eq!(counters.consumed + counters.dropped, 2);
    assert!(counters.consumed >= 1);
    assert!(backend.reopen_attempts() >= 2);

    service.stop();
    let stopped = wait_for_kind(
        &events,
        |event| matches!(event, CaptureEvent::Stopped { .. }),
        Duration::from_secs(2),
    );
    assert_eq!(
        stopped,
        CaptureEvent::Stopped {
            device: "disc-recover".into()
        }
    );
    assert!(backend.is_closed());
}

#[test]
fn reopen_false_retries_after_interval() {
    let script = Script::new(
        vec![
            ReadStep::Fail("gone".into()),
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
        ],
        vec![false, false, true],
    );
    let backend = FakeBackend::new(vec![descriptor("retry-interval")]).with_script(script);
    let service = CaptureService::start(&backend, "retry-interval", fast_config(20))
        .expect("capture service starts");
    let events = service.events();

    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "retry-interval".into()
        }
    );
    match next_event(&events, Duration::from_secs(2)) {
        CaptureEvent::Disconnected { reason, .. } => assert!(reason.contains("gone")),
        other => panic!("expected Disconnected, got {other:?}"),
    }
    let disconnected_at = Instant::now();
    let ready = wait_for_kind(
        &events,
        |event| matches!(event, CaptureEvent::Ready { .. }),
        Duration::from_secs(2),
    );
    let elapsed = disconnected_at.elapsed();
    assert!(matches!(ready, CaptureEvent::Ready { .. }));
    assert!(
        elapsed >= Duration::from_millis(30),
        "reconnect retried too quickly: {elapsed:?}"
    );
    assert_eq!(backend.reopen_attempts(), 3);

    let frames = collect_until_sequence(&service.slot(), 0, Duration::from_secs(2));
    assert_eq!(frames.last().map(|frame| frame.sequence), Some(0));
    service.stop();
}

#[test]
fn second_open_while_streaming_refused_without_panic() {
    let backend = FakeBackend::new(vec![descriptor("dup-open")]);
    let config = fast_config(50);
    let first = CaptureService::start(&backend, "dup-open", config).expect("first open succeeds");
    let events = first.events();
    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "dup-open".into()
        }
    );
    assert_ne!(first.state(), CaptureState::Stopped);

    match CaptureService::start(&backend, "dup-open", config) {
        Err(CameraError::AlreadyOpen { device }) => assert_eq!(device, "dup-open"),
        Err(other) => panic!("expected AlreadyOpen, got {other:?}"),
        Ok(_) => panic!("second open unexpectedly succeeded"),
    }
    assert_eq!(backend.opens(), 1);

    first.stop();
    let reopened = CaptureService::start(&backend, "dup-open", config)
        .expect("device can be opened after stop");
    assert_eq!(backend.opens(), 2);
    reopened.stop();
}

#[test]
fn open_failure_is_typed_and_releases_claim() {
    let backend = FakeBackend::failing(1, "permission denied");
    match CaptureService::start(&backend, "fail-0", fast_config(10)) {
        Err(CameraError::OpenFailed { device, reason }) => {
            assert_eq!(device, "fail-0");
            assert!(reason.contains("permission denied"));
            let message = CameraError::OpenFailed { device, reason }.to_string();
            assert!(message.contains("fail-0"), "message was {message}");
        }
        Err(other) => panic!("expected OpenFailed, got {other:?}"),
        Ok(_) => panic!("open unexpectedly succeeded"),
    }
    assert_eq!(backend.opens(), 0);
    let claim = claim_device("fail-0").expect("failed open releases its claim");
    drop(claim);

    let healthy = FakeBackend::new(vec![descriptor("fail-0")]);
    match CaptureService::start(&healthy, "missing", fast_config(10)) {
        Err(CameraError::OpenFailed { device, .. }) => assert_eq!(device, "missing"),
        Err(other) => panic!("expected OpenFailed for unknown id, got {other:?}"),
        Ok(service) => {
            drop(service);
            panic!("opening an unknown id unexpectedly succeeded");
        }
    }
    claim_device("missing").expect("unknown-device failure releases its claim");
}

#[test]
fn target_fps_paces_frames() {
    let script = Script::new(
        vec![
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
        ],
        Vec::new(),
    );
    let backend = FakeBackend::new(vec![descriptor("pace-30")]).with_script(script);
    let config = CaptureConfig {
        target_fps: 30,
        reconnect_interval: Duration::from_millis(10),
    };
    let service =
        CaptureService::start(&backend, "pace-30", config).expect("capture service starts");
    let events = service.events();
    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "pace-30".into()
        }
    );
    let started = Instant::now();
    let frames = collect_until_sequence(&service.slot(), 2, Duration::from_secs(2));
    let elapsed = started.elapsed();
    assert_eq!(frames.len(), 3);
    assert!(
        elapsed >= Duration::from_millis(50),
        "frames were not paced: {elapsed:?}"
    );
    service.stop();
}

#[test]
fn zero_target_fps_disables_pacing() {
    let script = Script::new(
        vec![
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
            ReadStep::Frame(yuyv_frame(2, 2, 120)),
        ],
        Vec::new(),
    );
    let backend = FakeBackend::new(vec![descriptor("pace-zero")]).with_script(script);
    let service = CaptureService::start(&backend, "pace-zero", fast_config(50))
        .expect("capture service starts");
    let events = service.events();
    assert_eq!(
        next_event(&events, Duration::from_secs(2)),
        CaptureEvent::Ready {
            device: "pace-zero".into()
        }
    );
    let started = Instant::now();
    let frames = collect_until_sequence(&service.slot(), 2, Duration::from_secs(2));
    let elapsed = started.elapsed();
    assert_eq!(frames.last().map(|frame| frame.sequence), Some(2));
    assert!(
        elapsed < Duration::from_millis(500),
        "unpaced frames took too long: {elapsed:?}"
    );
    service.stop();
}

#[test]
fn yuyv_studio_swing_endpoints_convert_correctly() {
    assert_eq!(
        yuyv_to_rgb(&[16, 128, 16, 128]).expect("black"),
        vec![0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        yuyv_to_rgb(&[235, 128, 235, 128]).expect("white"),
        vec![255, 255, 255, 255, 255, 255]
    );
    assert_eq!(
        yuyv_to_rgb(&[126, 128, 126, 128]).expect("gray"),
        vec![128, 128, 128, 128, 128, 128]
    );
    let red = yuyv_to_rgb(&[76, 84, 76, 255]).expect("red chroma");
    assert_eq!(red, vec![255, 0, 0, 255, 0, 0]);
}

#[test]
fn yuyv_buffer_length_must_be_multiple_of_four() {
    for length in [1, 2, 3, 5, 7] {
        let bytes = vec![0u8; length];
        let error = yuyv_to_rgb(&bytes).expect_err("invalid length rejected");
        assert!(matches!(error, CameraError::InvalidBuffer { .. }));
    }
    assert_eq!(
        yuyv_to_rgb(&[]).expect("empty buffer yields empty rgb"),
        Vec::<u8>::new()
    );
}

#[test]
fn convert_raw_validates_dimensions_and_lengths() {
    let zero_width = RawFrame {
        width: 0,
        height: 2,
        format: PixelFormat::Rgb,
        data: vec![0; 6],
        captured_at: Instant::now(),
    };
    assert!(matches!(
        convert_raw(zero_width, 0),
        Err(CameraError::InvalidBuffer { .. })
    ));

    let short_yuyv = RawFrame {
        width: 2,
        height: 2,
        format: PixelFormat::Yuyv,
        data: vec![0; 4],
        captured_at: Instant::now(),
    };
    assert!(matches!(
        convert_raw(short_yuyv, 0),
        Err(CameraError::InvalidBuffer { .. })
    ));

    let short_rgb = RawFrame {
        width: 2,
        height: 2,
        format: PixelFormat::Rgb,
        data: vec![0; 6],
        captured_at: Instant::now(),
    };
    assert!(matches!(
        convert_raw(short_rgb, 0),
        Err(CameraError::InvalidBuffer { .. })
    ));

    let frame = Frame::new(1, 1, vec![1, 2, 3], 7, Instant::now()).expect("valid frame");
    assert_eq!(frame.sequence, 7);
    assert!(matches!(
        Frame::new(1, 1, vec![1, 2], 0, Instant::now()),
        Err(CameraError::InvalidBuffer { .. })
    ));
}
