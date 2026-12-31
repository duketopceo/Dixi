# Dixi

Dixi turns a webcam and a projector into a touchless canvas. One native binary captures frames, tracks hands and faces with ONNX Runtime, maps hands through four-point calibration, and paints interactive scenes in two Rune windows.

The shipped `dixi` binary owns the GUI and the CLI. There is no server, browser tab, or Python process.

## Build and install

Dixi uses Rust 1.100.1 and edition 2024. The repository pins the toolchain in `rust-toolchain.toml`.

- macOS 13.4 or newer: install Xcode command line tools. Release bundles are unsigned and not notarized.
- Linux: build on Ubuntu 24.04 with `build-essential`, `clang`, `pkg-config`, `libxkbcommon-dev`, `libwayland-dev`, `libvulkan1`, and `mesa-vulkan-drivers`. Debian 12's older `libstdc++` lacks symbols required by ONNX Runtime.
- Install `dixi` from the checkout:

```sh
cargo install --locked --path crates/dixi-cli
dixi --help
```

`cargo install` builds the `lean` feature set with the release size profile.

### Build release bundles

Install the pinned Rune CLI, then bundle the `dixi` executable:

```sh
cargo install --locked --git https://github.com/anomalyco/rune \
  --rev daaca0bcd83a32459fc5d83eef8cb32fd5b8331c rune-cli
rune bundle --manifest-path crates/dixi-app/Cargo.toml \
  --format app --camera --out-dir target/release-bundles
```

Use `--format tar-gz` on Linux. The output includes the `dixi` GUI and every CLI subcommand.

## Five-minute quickstart

1. Connect the webcam and projector. On macOS, grant camera permission when prompted.
2. Find the devices: `dixi cameras` and `dixi monitors`.
3. Check the install: `dixi doctor --json`. A missing camera reports `unavailable`.
4. Launch with `dixi` or `dixi run`. Use `--camera ID` and `--monitor ID` to select devices.
5. In the control window, press `C` to calibrate. Dwell on each projected corner for 800 ms, or pinch and release there. Press `Esc` to cancel and restore the prior calibration.
6. Hold a pinch over Draw or Shapes in the projected launcher. Click the control cards or press `2` and `1`.
7. Draw by pinching to put the pen down and opening the hand to lift it. A closed fist clears the strokes.
8. In Shapes, pinch to grab a shape and release to drop it. Pinch with the second hand to scale.

The control window keys cover the common actions: `C` calibrate, `M` launcher, `D` debug console, `F` face overlay, `G` homography grid, `L` landmarks, `B` face box, `K` face keypoints, and `V` face mesh. `Esc` closes the active panel or cancels calibration.

## CLI reference

`dixi` with no subcommand is the same as `dixi run`.

| Command | Purpose |
|---|---|
| `dixi run` | Open the control and projection windows. Accepts `--camera ID`, `--monitor ID`, `--replay BUNDLE`, and `--record BUNDLE`. |
| `dixi cameras` | List cameras. `--json` returns an array. |
| `dixi monitors` | List displays. `--json` returns indexed monitor records. |
| `dixi calibrate` | Start the calibration wizard. Accepts `--camera ID`. |
| `dixi replay BUNDLE` | Replay a landmark or frame bundle. Accepts `--scene draw\|shapes`. |
| `dixi bench BUNDLE` | Measure latency, fps, startup, memory, and bundle size. Accepts `--smoke` and `--json`. |
| `dixi doctor` | Check toolchain, config path, devices, models, provider, and Rune revision. |
| `dixi logs` | Read the log file. Accepts `--lines N`, `--follow`, and `--level`. |
| `dixi models verify` | Verify every embedded model hash. Accepts `--manifest FILE`. |

Global options work before or after a subcommand: `--config DIR`, `--json`, `--fps-cap N`, `--log-level LEVEL`, `--log-format text\|json`, and `--log-file PATH`. `--fps-cap` accepts 1 through 120.

Exit codes are stable: `0` success, `1` runtime or verification failure, and `2` invalid usage. Examples:

```sh
dixi doctor --json
dixi cameras --json
dixi logs --lines 100 --level debug
dixi bench --replay crates/dixi-vision/tests/fixtures/sessions/landmark_bundle --smoke
dixi run --log-format json --log-level debug
```

## Configuration and files

The config root resolves from `--config DIR`, then `DIXI_CONFIG_DIR`, then the platform directory:

- macOS: `~/Library/Application Support/dixi`
- Linux: `$XDG_CONFIG_HOME/dixi`, or `~/.config/dixi`

The root holds `settings.toml`, `calibration.json`, and `dixi.log` by default. Missing settings fall back to defaults; invalid calibration files are quarantined and the app starts uncalibrated.

```toml
camera_id = "camera-id"
monitor_id = "monitor-id"
fps_cap = 30
execution_provider = "auto"
log_level = "info"
log_format = "text"
face_tracking = true
face_overlay = false
```

`execution_provider` accepts `auto`, `cpu`, or `coreml`. Runtime is local-only: models are embedded, and the app makes no network calls.

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
python3 scripts/test_check_rune_pins.py
cargo test -p dixi-cli --features devtools --test scene_snapshots
```

The scene snapshot test renders PNGs headlessly and is gated to macOS in CI. Snapshots require the development-only `devtools` feature, which release bundles exclude. The snapshot command is also available directly:

```sh
cargo run -p dixi-cli --features devtools -- --snap out.png --window projection --scene draw --size 1280x720
```

## Docs

- [Rewrite plan](docs/plans/2026-12-29-1344-feat-dixi-rewrite-plan.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Models](docs/MODELS.md)
- [Scenes](docs/SCENES.md)
- [Roadmap](ROADMAP.md)

The legacy TypeScript, Node, and Python stack lives on the `legacy` branch.

## License

MIT. See `LICENSE`.
