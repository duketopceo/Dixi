use std::path::{Path, PathBuf};
use std::process::Command;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_dixi")
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../dixi-vision/tests/fixtures/sessions")
        .join(name)
}

#[test]
fn bench_json_exposes_documented_fields_and_gates() {
    let bundle = fixture("landmark_bundle");
    let output = Command::new(binary())
        .args([
            "--json",
            "bench",
            "--replay",
            bundle.to_str().unwrap(),
            "--smoke",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    for key in [
        "bundle",
        "kind",
        "frames",
        "latency_p50_ms",
        "latency_p95_ms",
        "fps",
        "startup_ms",
        "peak_rss_mb",
        "bundle_bytes",
        "empty_frame_cpu_percent",
        "provider",
        "gates",
        "passed",
    ] {
        assert!(report.get(key).is_some(), "missing {key}");
    }
    assert_eq!(report["kind"], "landmarks");
    assert!(
        report["gates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|gate| gate["name"] == "latency_p95")
    );
}

#[test]
fn slow_synthetic_stage_fails_latency_p95_gate() {
    let gates = dixi_cli::bench_cmd::build_gates(80.0, 75.0, 30.0, 100.0, 80.0, 1024, 1.0);
    let failed: Vec<&str> = gates
        .iter()
        .filter(|gate| !gate.passed)
        .map(|gate| gate.name.as_str())
        .collect();
    assert_eq!(failed, vec!["latency_p95"]);
}

#[test]
fn non_smoke_failing_gate_exits_one() {
    let bundle = fixture("landmark_bundle");
    let output = Command::new(binary())
        .args(["--json", "bench", bundle.to_str().unwrap()])
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected = if report["passed"] == true { 0 } else { 1 };
    assert_eq!(output.status.code(), Some(expected));
}
