use std::process::Command;

use dixi_cli::cameras::{render_cameras, run_cameras};
use dixi_vision::{CameraBackend, CameraDescriptor, CameraError, CameraSource, CaptureConfig};

struct ListBackend {
    result: Result<Vec<CameraDescriptor>, String>,
}

impl CameraBackend for ListBackend {
    fn list(&self) -> Result<Vec<CameraDescriptor>, CameraError> {
        self.result
            .clone()
            .map_err(|reason| CameraError::EnumerateFailed { reason })
    }

    fn open(
        &self,
        _id: &str,
        _config: &CaptureConfig,
    ) -> Result<Box<dyn CameraSource>, CameraError> {
        Err(CameraError::OpenFailed {
            device: "unused".into(),
            reason: "list-only fake".into(),
        })
    }
}

fn sample() -> Vec<CameraDescriptor> {
    vec![
        CameraDescriptor {
            id: "0".into(),
            name: "FaceTime HD Camera".into(),
        },
        CameraDescriptor {
            id: "2".into(),
            name: "USB Capture".into(),
        },
    ]
}

#[test]
fn renders_json_array() {
    let rendered = render_cameras(&sample(), true).expect("json renders");
    assert_eq!(
        rendered,
        r#"[{"id":"0","name":"FaceTime HD Camera"},{"id":"2","name":"USB Capture"}]"#
    );
}

#[test]
fn renders_text_lines() {
    let rendered = render_cameras(&sample(), false).expect("text renders");
    assert_eq!(rendered, "0\tFaceTime HD Camera\n2\tUSB Capture");
}

#[test]
fn device_less_list_succeeds_with_empty_json() {
    let backend = ListBackend {
        result: Ok(Vec::new()),
    };
    let rendered = run_cameras(&backend, true).expect("empty list succeeds");
    assert_eq!(rendered, "[]");
    let text = run_cameras(&backend, false).expect("empty text succeeds");
    assert_eq!(text, "");
}

#[test]
fn enumeration_failure_is_propagated() {
    let backend = ListBackend {
        result: Err("backend unavailable".into()),
    };
    match run_cameras(&backend, true) {
        Err(CameraError::EnumerateFailed { reason }) => {
            assert_eq!(reason, "backend unavailable");
        }
        other => panic!("expected EnumerateFailed, got {other:?}"),
    }
}

#[test]
fn unknown_cameras_flag_exits_with_usage_code() {
    let output = Command::new(env!("CARGO_BIN_EXE_dixi"))
        .args(["cameras", "--bogus"])
        .output()
        .expect("binary runs");
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).expect("utf8 stderr");
    assert!(
        stderr.contains("unexpected argument '--bogus'"),
        "stderr: {stderr}"
    );
}
