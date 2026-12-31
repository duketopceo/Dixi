use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_dixi")
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../dixi-vision/tests/fixtures/sessions")
        .join(name)
}

fn temp_dir(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("dixi-cli-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn run(args: &[&str]) -> Output {
    Command::new(binary()).args(args).output().unwrap()
}

#[test]
fn help_lists_commands_and_global_flags() {
    let output = run(&["--help"]);
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    for command in [
        "run",
        "cameras",
        "monitors",
        "calibrate",
        "replay",
        "bench",
        "doctor",
        "logs",
        "models",
    ] {
        assert!(text.contains(command), "missing {command}");
    }
    for flag in [
        "--config",
        "--json",
        "--log-level",
        "--log-format",
        "--log-file",
        "--fps-cap",
    ] {
        assert!(text.contains(flag), "missing {flag}");
    }
}

#[test]
fn unknown_subcommand_and_invalid_fps_exit_two() {
    assert_eq!(run(&["not-a-command"]).status.code(), Some(2));
    assert_eq!(run(&["--fps-cap", "0", "cameras"]).status.code(), Some(2));
    assert_eq!(run(&["--fps-cap", "500", "cameras"]).status.code(), Some(2));
}

#[test]
fn cameras_json_is_well_formed_and_monitors_have_required_fields() {
    let cameras = run(&["cameras", "--json"]);
    assert!(cameras.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&cameras.stdout).unwrap();
    assert!(parsed.is_array());

    let monitors = run(&["monitors", "--json"]);
    assert!(monitors.status.success());
    let parsed: serde_json::Value = serde_json::from_slice(&monitors.stdout).unwrap();
    for monitor in parsed.as_array().unwrap() {
        for key in ["index", "name", "position", "size", "primary"] {
            assert!(monitor.get(key).is_some(), "missing {key}");
        }
    }
}

#[test]
fn doctor_json_reports_each_section_and_exits_zero() {
    let root = temp_dir("doctor");
    let output = run(&[
        "--config",
        root.to_str().unwrap(),
        "--log-file",
        root.join("dixi.log").to_str().unwrap(),
        "doctor",
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], true);
    let names: Vec<&str> = report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    for required in [
        "toolchain",
        "config",
        "cameras",
        "monitors",
        "models",
        "provider",
        "rune_revision",
    ] {
        assert!(names.contains(&required), "missing {required}");
    }
}

#[test]
fn models_verify_lists_models_and_tampered_manifest_exits_one() {
    let output = run(&["models", "verify", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], true);
    assert_eq!(report["models"].as_array().unwrap().len(), 5);

    let manifest_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../dixi-vision/assets/models/MANIFEST.json");
    let mut manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(manifest_path).unwrap()).unwrap();
    manifest["models"][0]["sha256"] = serde_json::Value::String("0".repeat(64));
    let root = temp_dir("tampered");
    let tampered = root.join("MANIFEST.json");
    std::fs::write(&tampered, serde_json::to_string(&manifest).unwrap()).unwrap();
    let output = run(&[
        "models",
        "verify",
        "--json",
        "--manifest",
        tampered.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["ok"], false);
    assert!(
        report["error"]
            .as_str()
            .unwrap()
            .contains("SHA-256 mismatch")
    );
}

#[test]
fn logs_prints_tail_lines_from_temp_log_file() {
    let root = temp_dir("logs");
    let path = root.join("sample.log");
    std::fs::write(&path, "one\ntwo\nthree\nfour\nfive\nsix\n").unwrap();
    let output = run(&["--log-file", path.to_str().unwrap(), "logs", "--lines", "2"]);
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "five\nsix\n");
}

#[test]
fn json_logging_writes_structured_lines() {
    let root = temp_dir("jsonlog");
    let path = root.join("dixi.log");
    let output = run(&[
        "--log-file",
        path.to_str().unwrap(),
        "--log-format",
        "json",
        "cameras",
        "--json",
    ]);
    assert!(output.status.success());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.is_empty());
    for line in text.lines() {
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        for key in ["timestamp", "level", "target", "message"] {
            assert!(value.get(key).is_some(), "missing {key} in {line}");
        }
    }
}

#[test]
fn replay_and_run_replay_report_landmark_bundle_and_bad_bundle_fails() {
    let bundle = fixture("landmark_bundle");
    let replay = run(&["--json", "replay", bundle.to_str().unwrap()]);
    assert_eq!(replay.status.code(), Some(0));
    let summary: serde_json::Value = serde_json::from_slice(&replay.stdout).unwrap();
    assert_eq!(summary["kind"], "landmarks");
    assert_eq!(summary["frames"], 2);
    assert!(summary["elapsed_ms"].is_number());

    let root = temp_dir("runreplay");
    let run_replay = run(&[
        "--log-file",
        root.join("dixi.log").to_str().unwrap(),
        "--json",
        "run",
        "--replay",
        bundle.to_str().unwrap(),
    ]);
    assert_eq!(run_replay.status.code(), Some(0));
    let summary: serde_json::Value = serde_json::from_slice(&run_replay.stdout).unwrap();
    assert_eq!(summary["frames"], 2);

    let missing = root.join("missing-bundle");
    let failed = run(&["replay", missing.to_str().unwrap()]);
    assert_eq!(failed.status.code(), Some(1));
}
