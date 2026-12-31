# Architecture

Dixi is a four-crate Rust workspace. Pure state and math stay in `dixi-core`. Camera capture and ONNX Runtime stay in `dixi-vision`. Windows and views live in `dixi-app`. The `dixi` binary lives in `dixi-cli`.

## Crates

| Crate | Responsibility |
|---|---|
| `dixi-core` | Gesture classification, homography, calibration state, scene reducers, clock, metrics ring, log buffer, settings |
| `dixi-vision` | Camera backends, five embedded models, ONNX sessions and decoding, recording, bundles, deterministic replay |
| `dixi-app` | Engine state machine, background worker, monitor selection, Rune windows and overlays, snapshots |
| `dixi-cli` | The `dixi` binary: CLI commands, native launch, and headless snapshots |

## Pipeline

The control window owns an `Engine`. A worker thread reads camera frames or replay bundles, runs tracking, and publishes the newest `WorkerFrame` into a single latest-wins slot. Overwritten frames increment the dropped counter. The UI polls on a timer and advances clock, metrics, calibration, and scene state. The worker never blocks on rendering.

Rune renders two windows. The control window is fixed at 380x720 and owns keyboard focus. The projection window is borderless and fullscreen on the selected monitor. Projection overlays are never focusable. Status moves through idle, starting, ready, running, and error. Error reconnects through the same state machine. Shutdown signals the worker and joins it within one second.

## Calibration

The wizard advertises four targets inset five percent from each projection corner. A corner completes after 800 ms dwell or a 0.04 normalized release. Degenerate geometry retries that corner and keeps earlier corners. Escape cancels and restores the saved calibration. Success saves through the calibration store and flashes the corrected projection for 1200 ms.

## Scenes

A scene is a pure `Scene` reducer from `SceneFrame` to a render model. Views map the model to Rune elements; scenes never touch vision, camera, or window code. Both shipped scenes, Draw and Shapes, implement this contract.

## Feature flags

`dixi-app` defaults to `devtools` for workspace tests. `dixi-cli` defaults to `lean`, which enables the Rune runtime, Metal backend, X11, text, PNG, and accessibility support. The optional `devtools` feature enables Rune headless snapshots for development. Lean release builds exclude devtools and reject snapshot flags.

## Packaging

`crates/dixi-app/rune.toml` drives `rune bundle` for the `dixi-cli` package and its `dixi` binary. It disables default features, enables `lean`, and adds camera usage text. The bundled executable contains the GUI and every CLI subcommand. Release profiles use size optimization, fat LTO, one codegen unit, abort-on-panic, and symbol stripping. The macOS build links the compiler runtime explicitly for CoreML symbols.
