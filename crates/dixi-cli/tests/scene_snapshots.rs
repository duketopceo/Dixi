#![cfg(feature = "devtools")]

use std::process::Command;

#[test]
fn projection_scenes_render_pngs_at_1280x720() {
    let binary = env!("CARGO_BIN_EXE_dixi");
    let root = std::env::temp_dir().join(format!("dixi-snapshot-test-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for scene in [
        "launcher",
        "hud",
        "draw",
        "shapes",
        "debug",
        "calibration_1",
        "calibration_2",
        "calibration_3",
        "calibration_4",
    ] {
        let output = root.join(format!("{scene}.png"));
        let status = Command::new(binary)
            .args([
                "--snap",
                output.to_str().unwrap(),
                "--window",
                "projection",
                "--scene",
                scene,
                "--size",
                "1280x720",
            ])
            .status()
            .unwrap();
        assert!(status.success(), "snapshot failed for {scene}");
        let bytes = std::fs::read(&output).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "not a PNG for {scene}");
        assert!(bytes.len() > 5_000, "snapshot too small for {scene}");
    }
    let _ = std::fs::remove_dir_all(root);
}
