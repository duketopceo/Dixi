---
title: "Dixi Native Rust Renewal - Plan"
type: feat
date: 2026-12-29
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
deepened: 2026-12-29
---

# Dixi Native Rust Renewal - Plan

## Goal Capsule

**Objective.** A person with a webcam and a projector launches one binary and has a calibrated touchless surface in under five minutes. Hand and face tracking run in-process, at interactive frame rates, within measured latency and resource budgets.

**Means.** One Rust workspace, one `dixi` binary: a pure core, an ONNX Runtime vision crate, a native GPU-rendered Rune UI, and a first-class CLI for debugging and logs (KTD1, KTD3, KTD4, KTD9). The legacy TypeScript, Node, and Python tree is archived to a `legacy` branch and removed from `main`.

**Authority.** This document is the implementation contract. Product behavior is owned by the Requirements (R-IDs) and the product Key Decisions that govern them. Mechanism is owned by the Key Technical Decisions (KTD-IDs) and, where a KTD labels itself `session-settled`, by that annotated decision. Implementation Units and the Verification Contract must not contradict either.

**Stop condition.** Every R is satisfied in the final `main` tree, and every gate in the Verification Contract passes on its named environment. No open question blocks execution.

**Execution and handoff.** `ce-work` executes the plan in phase order, one unit at a time. The rewrite ships when the Definition of Done is met and the release artifacts build.

---

## Product Contract

### Summary

Dixi becomes a single native desktop application. One process captures the camera, runs hand and face landmark inference on ONNX Runtime, turns results into gestures and expressions, maps them onto the projection through a four-point calibration, and draws interactive scenes on a GPU canvas. The browser app, Node backend, Python vision service, Firebase, Docker, and monitoring stack are deleted. A CLI in the same binary exposes cameras, monitors, calibration, replay, benchmarks, doctor checks, and logs.

### Problem Frame

The current repository runs three services to draw on a wall. A React browser app renders the canvas. A Node/Express server proxies tracking, AI, prompts, and metrics. A Python Flask service runs MediaPipe inference. Its own ROADMAP says the core is the touchless canvas and the rest is garnish ([ROADMAP.md](https://github.com/duketopceo/Dixi/blob/main/ROADMAP.md)).

Each frame pays network hops, a browser, and a WASM inference path. Calibration lives in browser localStorage ([visionStore.ts](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/vision/visionStore.ts)). Face tracking is served by a separate backend route. The repository carries roughly 22k lines and 100k of docs for a local tool.

The rewrite keeps the proven math and interaction rules. It replaces everything around them. The vision pipeline moves in-process. The UI becomes a native window. The CLI becomes a supported product surface, not an afterthought.

### Key Decisions

- **Full gut-and-rewrite replaces incremental repair.** `(session-settled: user-directed — chosen over patching the existing TS/Node/Python tree: user asked for a full gut and rewrite)` Governs R1, R2.
- **Native desktop GUI replaces the browser app.** `(session-settled: user-approved — chosen over a browser-tab app: user accepted a GUI on the condition it is lightweight and highly optimized)` Governs R2, R10.
- **Rust is the core language; Blood is excluded from the critical path.** `(session-settled: user-approved — chosen over Blood: pre-alpha, unaudited TLS and crypto, no camera or CV packages; see [anomalyco/blood](https://github.com/anomalyco/blood) and [blood-lang.org](https://blood-lang.org/))` Governs R1.
- **Face tracking ships in v1.** `(session-settled: user-directed — chosen over hands-only: user said "face tracking back")` Governs R7.
- **"100x" means measured gates, not adjectives.** `(session-settled: user-approved — chosen over qualitative speed claims: speed is claimed only where R19 measures it)` Governs R19.
- **Only the touchless canvas is in the product identity.** `(session-settled: user-approved — chosen over keeping the platform surface: AI, accounts, cloud, and monitoring were cut in the scoping synthesis)` Governs R1, R3.

### Success Criteria

| Criterion | Target | Source |
|---|---|---|
| First calibration | Under 60 seconds, first attempt | ROADMAP north star |
| Pinch-to-pixel latency | Under 50 ms p95, camera frame to rendered pixel | ROADMAP |
| Sustained frame rate | 24+ fps at 720p on a 2021 laptop-class reference machine | ROADMAP |
| Cold start | Under 2 s to usable control window | New gate, R19 |
| Steady-state memory | Under 300 MB RSS with both trackers active | New gate, R19 |
| Empty-frame CPU | Under 10% of one core with camera streaming and no hands or face in view | New gate, R19 |
| Release size | Under 40 MB per platform bundle, models included | New gate, R19 |
| New scene cost | Under 200 lines, no vision or core edits | ROADMAP |
| Required processes | Zero besides the `dixi` binary | R1 |
| Legacy parity | Every ported test file green; landmark parity within 2% frame width | R4, R7, R11, R12 |

The gap between legacy and target is the measured delta. No multiplier is claimed that R19 does not print.

### Requirements

#### Delivery shape

- R1. The product ships as one native binary named `dixi`. Core scenes run with no auxiliary process, server, or browser.
- R2. The operator-facing app is a native desktop GUI on macOS and Linux. It opens a control window and a projection window.
- R3. Runtime is local-only. Models are bundled; no network call occurs at runtime. Settings and calibration live in the platform config directory.

#### Tracking

- R4. Hand tracking detects up to two hands per frame, with 21 landmarks, a handedness label, and a gesture of `pinch`, `open_palm`, `closed_fist`, `point`, or `none`. The pinch state uses hysteresis; finger-extension states separate open palm, point, and fist.
- R5. Pinch strength is normalized by hand size, so it holds across distances. Enter and exit thresholds match legacy: 0.82 on, 0.70 off.
- R6. The hand cursor is the index fingertip, or the thumb-index midpoint while pinching. It is smoothed with outlier rejection, and state resets when the hand is lost.
- R7. Face tracking handles one face: 478 landmarks, bounding box, eye and mouth key points, head tilt and turn, and named blendshape expression scores. It performs no identification. A missing face is a normal state, not an error.
- R8. Camera handling covers listing, selecting, and remembering a camera. An unplugged camera surfaces an error and recovers on reconnect without restarting. A vanished saved camera falls back to the first available camera.

#### Calibration and projection

- R9. Calibration is a four-corner dwell wizard. It computes a camera-to-projector homography, persists it, and reapplies it on next launch. Cancel restores the prior calibration. Degenerate corner sets are rejected without damaging saved state.
- R10. The projection window renders fullscreen, borderless, on the selected monitor. It shows the calibrated cursor overlay and the active scene. Launcher and dock are hidden while calibrating.

#### Scenes and interface

- R11. The Shapes scene parity-matches the legacy implementation: three shapes, pinch-grab within radius, second-hand pinch to scale, release to drop, hit pulse decay.
- R12. The Draw scene parity-matches the legacy implementation: pinch is pen down, open hand lifts the pen, closed fist clears all strokes, each hand has its own color, micro-jitter is suppressed, and single points render as dots.
- R13. A scene is a pure reducer plus a view. Every tracking frame carries hand data and the latest face state, so a scene can react to expressions. Scenes are registered in a static list. Adding a scene stays under 200 lines and touches no vision or core math code.
- R14. The control window holds the launcher, dock, HUD, camera picker, calibration controls, and scene status. The HUD shows tracker status, fps, and inference time, and warns when inference exceeds 25 ms. A face overlay toggle draws the face mesh, bounding box, and key points on the projection window and lists the top expressions in the HUD.

#### Diagnostics and control

- R15. A debug console shows live metrics, tracking overlays, and a filtered log tail. Overlays cover hand landmarks, face mesh, and calibration corners with reprojection residuals.
- R16. The same binary exposes CLI subcommands: `run`, `cameras`, `monitors`, `calibrate`, `replay`, `bench`, `doctor`, `logs`, and `models verify`. Machine-readable commands accept `--json`. Exit codes are stable: 0 success, 1 runtime failure, 2 usage error.
- R17. Logging is structured and leveled. It writes human or JSON lines to stderr and to a rotating file. An in-memory ring buffer feeds the debug console.
- R18. A live session can be recorded and replayed through the same pipeline. Replay is deterministic and drives tests and benchmarks.

#### Performance and resources

- R19. The app meets the Success Criteria budgets through one reproducible benchmark harness. Adaptive degradation reduces face inference rate before hand inference when a frame misses budget. Empty-frame CPU is measured with the camera streaming and nobody in view.

### Actors

- Operator: the person in front of the camera and projector. Sees the projection window and the control window. Grants camera permission once.
- Scene author: adds a scene as a reducer plus a view, under the 200-line budget (R13).
- Debugging engineer or agent: drives the CLI, reads logs, replays bundles, reads benchmark JSON. The CLI is designed for this actor to use without the GUI.

### Key Flows

- F1 First run. Launch `dixi`, camera opens, status reaches ready, operator starts calibration, dwells on four projected corners, homography saves, launcher unlocks scenes. Target: under 60 seconds.
- F2 Draw. Operator pinches to start a stroke, moves the fingertip, opens the hand to lift, pinches again for a new stroke, and makes a fist to clear.
- F3 Recalibrate or cancel. From the HUD or `dixi calibrate`, start calibration. Cancel at any point restores the prior homography and returns to the active scene.
- F4 Debug session. Run `dixi run --log-format json --log-level debug`, or `dixi replay <bundle>`, or `dixi bench --replay <bundle> --json`. Open the debug console to see the same metrics and overlays.

### Acceptance Examples

- AE1. Pinch hysteresis. Strength rises to 0.75: not pinching. It reaches 0.85: pinching. It falls to 0.75: still pinching. It falls to 0.68: released.
- AE2. Degenerate calibration. The operator dwells on the same corner twice, or on three collinear corners. The set is rejected, the wizard restarts at corner one, and the previously saved calibration stays intact.
- AE3. Camera unplug mid-draw. The stroke ends, the HUD shows a camera error, and the state returns to starting. Replug recovers without a restart. No panic, no stuck cursor.
- AE4. Face absent. With no face in frame, `FaceState` is absent. Scenes continue, and no error counter moves.
- AE5. Corrupt calibration file. The file is quarantined, the app starts uncalibrated with mirrored-x cursor fallback, and the HUD prompts for calibration.
- AE6. Calibration cancel. Esc on the last corner restores the prior homography exactly and resumes the active scene.
- AE7. Budget miss. On a slow machine, inference above 25 ms raises the HUD warning, and face inference moves to every second frame while hand inference stays every frame.

### Scope Boundaries

#### Deferred to Follow-Up Work

- AI ask-path through Ollama or another local model, on-demand only.
- Auto-calibration and drift correction; occlusion and shadow masking.
- Gesture record and playback built on the R18 recording format.
- Additional scenes and a showcase scene.
- Canned gestures beyond pinch, open palm, closed fist, and point.
- Windows packaging and a web build.
- Live remote control of a running instance over a local socket.

#### Outside this product's identity

- User accounts, cloud storage, multi-user sessions, SSO.
- Kubernetes, gRPC, Redis, hosted monitoring dashboards.
- Prompt CRUD, prompt templates, AI chat surfaces.
- Face identification, recognition, or identity tracking.
- Mobile applications.

#### Considered and not built

- **In-repo MediaPipe C++ bindings.** The FFI surface and build system cost outweigh the benefit. Evidence to revisit: ONNX parity misses the 2% gate. See [naklitechie/face-landmarks-onnx](https://huggingface.co/naklitechie/face-landmarks-onnx) and [opencv_zoo](https://github.com/opencv/opencv_zoo).
- **InsightFace models.** Their license is non-commercial research use only, incompatible with an MIT project. Evidence to revisit: none short of a commercial license. See [license note on a derived model](https://huggingface.co/jitendra25/maya-models).
- **Browser or webview shell.** Reintroduces a browser engine and its resource cost, against R2 and R19. Evidence to revisit: a platform with no native window backend.
- **Dynamic scene plugins.** A static registry covers the 200-line scene goal without an ABI. Evidence to revisit: third-party scenes outside the repo.

### Dependencies

- Rust stable toolchain with edition 2024, on macOS arm64 and Linux x86_64.
- Rune pinned to a dev revision; `ort` with its runtime binaries fetched at build time and pinned; `nokhwa`; `clap`; `serde`; `tracing`; `proptest`.
- Apache-2.0 ONNX weights: OpenCV Zoo hand palm and landmark models; MediaPipe-derived face detector, landmarker, and blendshape models (KTD4). Hashes recorded in a manifest.
- A named 2021 laptop-class reference machine for the R19 performance gates. Manual camera and projector gates run on hardware, not CI.

### Sources

- Dixi repo and roadmap: [duketopceo/Dixi](https://github.com/duketopceo/Dixi), [ROADMAP.md](https://github.com/duketopceo/Dixi/blob/main/ROADMAP.md).
- Legacy behavior to port: [homography.ts](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/vision/homography.ts), [gestures.ts](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/vision/gestures.ts), [visionStore.ts](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/vision/visionStore.ts), [browserTrackingSource.ts](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/vision/browserTrackingSource.ts), [CalibrationOverlay.tsx](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/components/CalibrationOverlay.tsx), [DrawScene.tsx](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/scenes/DrawScene.tsx), [GestureShapes.tsx](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/components/GestureShapes.tsx), [VisionHUD.tsx](https://github.com/duketopceo/Dixi/blob/main/packages/frontend/src/components/VisionHUD.tsx).
- Rune: [repo](https://github.com/anomalyco/rune), [README](https://raw.githubusercontent.com/anomalyco/rune/dev/README.md), [crate README](https://raw.githubusercontent.com/anomalyco/rune/dev/crates/rune/README.md), [PLAN.md](https://github.com/anomalyco/rune/blob/dev/PLAN.md). Third-party performance claim for the OpenCode rewrite: [aibacon](https://aibacon.net/posts/opencode-drops-electron-rune-rust-ui-dec-18.html); counterpoint on memory use: [botmonster](https://botmonster.com/coding/opencode-dumped-electron-for-rust-but-a-memory-hog-stayed/). Both are unverified by us.
- ONNX models: [opencv_zoo](https://github.com/opencv/opencv_zoo), [yakhyo/mediapipe-face-mesh-onnx](https://github.com/yakhyo/mediapipe-face-mesh-onnx), [naklitechie/face-landmarks-onnx](https://huggingface.co/naklitechie/face-landmarks-onnx), [MediaMolder face-expression-model-v1](https://github.com/MediaMolder/mediamolder/releases/tag/face-expression-model-v1).
- Crates: [pykeio/ort](https://github.com/pykeio/ort), [nokhwa](https://github.com/nokhwa/nokhwa).
- Prior art for tracking and projection: [touchless-mac](https://github.com/qualixar/touchless-mac), [air-mouse](https://github.com/deadhearth01/air-mouse), [HandDive](https://github.com/ankit1063/HandDive), [penumbra](https://github.com/alexanderalber/penumbra), [Zmaper](https://github.com/zenith600/Zmaper), [mapmap](https://github.com/mapmapteam/mapmap), [splash](https://github.com/paperManu/splash).
- Blood status: [anomalyco/blood](https://github.com/anomalyco/blood), [blood-lang.org](https://blood-lang.org/).

---

## Planning Contract

### Key Technical Decisions

KTD1. Four crates, one binary. `dixi-core` holds the pure math and state machines (gesture rules, homography, calibration, scene reducers) plus a small file store that takes explicit paths. `dixi-vision` holds camera capture, ONNX Runtime sessions, model decoding, and replay. `dixi-app` holds the Rune windows and views. `dixi-cli` builds the `dixi` binary: commands, logging, doctor. Rationale: ported tests run on any machine because core has no hardware (R1, R4–R6, R9, R13).

KTD2. Rust stable, single native process. `(session-settled: user-approved — chosen over Blood and Python: Blood is pre-alpha with unaudited TLS and no CV packages; Python adds an interpreter hop with no unique capability once the models run in-process)` Per R1, R2: every shipped capability compiles into one binary.

KTD3. Rune is the UI layer, pinned and thin. `(session-settled: user-approved — chosen over egui or an in-house toolkit: Rune is GPU-rendered with headless snapshot and element-tree verification; approved as a pinned shell with egui as the fallback)` Rune supplies multi-window rendering, its own layout and springs, a `Live<T>` binding for per-frame values that skips view rebuilds, and a custom GPU pass hook (`Compositor`). Decisive for this project: every app renders headless to PNG and exposes an element tree, so UI states are testable without a display. Pin the dev revision current at planning (`daaca0bcd83a`) and run Rune's pin checker in CI. A bake-off was not warranted: the candidates are concrete enough to compare on capability. Rationale and fallback: app views call Rune, scene reducers live in `dixi-core`, so a renderer swap touches view modules only. Revisit trigger: two weeks blocked on a missing Rune capability, or a render budget miss that Rune cannot fix (R2, R10, R14).

KTD4. Inference stack: `ort` plus `nokhwa`, with Apache-2.0 ONNX weights. Hand: OpenCV Zoo palm detector at 192 px, then landmark model at 224 px for 21 points. Face: BlazeFace-style short-range detector, then a 478-point landmarker at 256 px, then a blendshape model. `ort` selects CoreML on macOS and falls back to CPU; `--ep` can force either. Rejected: browser WASM (dropped with the browser), MediaPipe C++ bindings (build cost), InsightFace (license), canned-gesture classifier model (not needed by any scene; gestures derive geometrically). Rationale: published latency figures put palm detection near 1.4 ms and landmarks near 1.6 ms on a GPU delegate, keeping the vision budget inside R19 (R3, R4, R7).

KTD5. Pipeline threading. One capture thread produces frames with monotonic timestamps. One inference worker owns both trackers. It hands the UI the latest `TrackingFrame` and drops stale ones. Inference never runs on the UI thread. Hand inference runs every frame; face inference drops to every other frame when the previous frame exceeded 25 ms. Rationale: one worker removes contention over the GPU delegate, latest-wins keeps latency bounded when the display stalls, and the degradation order protects the cursor (R8, R19).

KTD6. Legacy parity constants and rules are ported verbatim, then tested before any tuning. Pinch strength is `clamp(1 - ((tipDist / handSize) - 0.25) / 0.75, 0, 1)`, where `handSize` is wrist to index MCP; enter above 0.82, exit below 0.70. A finger is extended when its tip is more than 1.15 times its MCP distance from the wrist. Pinch comes from the hysteresis state; open palm is four extended fingers, point is index only, closed fist is none extended, and none covers everything else. The cursor is the index tip, or the thumb-index midpoint when pinching. Smoothing is an exponential filter with alpha 0.35; samples moving more than 0.25 away are rejected; losing a hand resets the filter and pinch state. Homography is normalized DLT with corners at least 0.01 apart, no three collinear (cross below 1e-4), and a near-zero w term rejected below 1e-10. Calibration dwells 800 ms within 0.02 of a target, polls at 50 ms, and requires a 0.04 move away before the next corner; the right hand wins over the left. Projector targets sit at 5% insets. Draw uses stroke width 6, jitter cutoff 0.002, per-hand color, fist to clear. Shapes uses three shapes of radius 0.07, a grab threshold of 0.1, second-hand pinch scaling, and a decaying hit pulse. Rationale: the legacy test files become the acceptance oracle, and UX does not regress during a rewrite (R4–R6, R9, R11, R12).

KTD7. Calibration file and lifecycle. Calibration persists as versioned JSON: four camera and projector point pairs, the homography, reprojection error, camera id, monitor id, model hashes, and timestamp. Validation runs on load. Invalid, non-finite, or wrong-arity data is quarantined by rename and treated as absent. Writes go through temp file plus rename. Without calibration, the cursor falls back to mirrored camera x, as legacy did. Rationale: one file is easy to inspect and to test, and quarantine preserves evidence instead of deleting it (R3, R9).

KTD8. Scenes are pure reducers plus Rune views. Each scene receives a tracking frame and cursor list and returns a render model. Draw and Shapes reducers live in `dixi-core::scenes`, so tests run without a window. `dixi-app` maps render models to Rune elements; cursors and other per-frame values use `Live<T>` so frames do not rebuild the view tree. A custom `Compositor` pass is used only if path rendering misses the frame budget. The registry is a static list. Rationale: scene logic stays headless-testable and the 200-line scene budget stays reachable (R11–R13).

KTD9. CLI and diagnostics are one surface. `clap` derives the commands in KTD-level terms: `run`, `cameras`, `monitors`, `calibrate`, `replay`, `bench`, `doctor`, `logs`, `models verify`. `--json` gives stable machine output. Global flags and run options cover config path, camera, monitor, execution provider, replay input, record output, log level, log format, log file, and fps cap. `tracing` feeds stderr, a rotating file, and an in-memory ring buffer read by the debug console. `dixi logs` reads the file, with `--follow` and `--lines`. Rationale: the same data path feeds GUI, CLI, and tests (R15–R17).

KTD10. Replay and benchmark are the verification substrate. Recording writes a session bundle: a manifest with version, settings, model hashes, and Rune revision, plus either a landmark stream or compressed frames. Landmark bundles replay through core and scenes with a virtual clock; frame bundles run the real vision models. `dixi bench --replay` prints latency p50 and p95, fps, startup, peak RSS, and bundle size as JSON and exits nonzero when a budget gate fails. Rationale: every performance claim in this plan becomes a reproducible command (R18, R19).

KTD11. Repository transition. Branch `legacy` points at `188c5c6`, the last pre-rewrite `main`. The rewrite lands on `main` as a new tree: old packages, workflows, and docs removed, `docs/plans/` kept. Old deployment and work-log docs stay readable on `legacy`. Rationale: nothing is lost, and nobody can accidentally run two stacks (R1).

KTD12. Packaging and model bundling. Model bytes are embedded at compile time from a manifest that records file, SHA-256, license, upstream URL, and input shape. Tests re-verify hashes. The release profile uses LTO and stripping. macOS ships as an app bundle via `rune bundle`, with a camera usage string in its Info.plist. CI runs the Rune pin checker. Rationale: zero-setup first run, no runtime download, auditable licenses (R1, R3, R19).

KTD13. Platform order: macOS arm64 first, Linux x86_64 second, Windows deferred. Linux needs its Wayland and X11 runtime libraries; both platforms are covered by CI builds. Rationale: the primary machine is macOS, and the Linux laptop is the second target (R2).

### High-Level Technical Design

The plan is non-prescriptive about internal names. The diagrams fix component boundaries, frame flow, and calibration states; units refine them.

```mermaid
flowchart LR
  cam[Camera] --> vision[dixi-vision<br/>capture, ORT hand + face]
  bundle[Session bundle] --> vision
  vision --> core[dixi-core<br/>gestures, homography, calibration, scene reducers]
  core --> app[dixi-app<br/>Rune windows, views, overlays]
  core --> metrics[metrics ring buffer]
  metrics --> app
  cli[dixi-cli<br/>run, cameras, monitors, calibrate, replay, bench, doctor, logs, models] --> vision
  cli --> core
  cli --> app
  app --> proj[Projection window]
  app --> ctrl[Control window]
```

```mermaid
sequenceDiagram
  participant Cap as Capture thread
  participant Inf as Inference worker
  participant Core as Core reducers
  participant UI as Rune UI thread
  participant Met as Metrics
  Cap->>Inf: latest frame plus capture timestamp
  Inf->>Inf: hand model then face model
  Inf->>Core: tracking frame (landmarks, bboxes, scores, inference ms)
  Core->>Core: gesture states, smoothing, homography, scene reducers
  Core->>UI: scene model and cursors (latest wins)
  UI->>UI: render next frame
  UI->>Met: end-to-end latency, fps, drops
```

```mermaid
stateDiagram-v2
  [*] --> Armed
  Armed --> Dwelling: hand within 0.02 of target
  Dwelling --> Armed: leaves before 800 ms
  Dwelling --> Captured: held 800 ms
  Captured --> Advance: corner accepted
  Advance --> Armed: next target, wait for 0.04 move
  Advance --> Complete: fourth corner accepted
  Complete --> [*]
  Captured --> Armed: degenerate set restarts at corner one
  Dwelling --> Cancelled: Esc or cancel
  Armed --> Cancelled: Esc or cancel
  Cancelled --> [*]: prior homography restored
```

### Output Structure

```text
dixi/
├── Cargo.toml                  workspace, lints, release profile
├── rust-toolchain.toml
├── README.md
├── ROADMAP.md
├── crates/
│   ├── dixi-core/              pure math, state machines, reducers, store
│   │   ├── src/
│   │   └── tests/
│   ├── dixi-vision/            camera, ORT runtime, decode, replay
│   │   ├── assets/models/      ONNX weights, MANIFEST.json, LICENSES.md
│   │   ├── src/
│   │   └── tests/
│   ├── dixi-app/               Rune windows, views, chrome, overlays
│   │   ├── src/
│   │   └── tests/              headless snapshots and element-tree checks
│   └── dixi-cli/               `dixi` binary
│       ├── src/
│       └── tests/
├── scripts/                    check-rune-pins.py and helpers
├── docs/                       ARCHITECTURE.md, MODELS.md, SCENES.md, plans/
└── .github/workflows/          ci.yml, release.yml
```

### Implementation-Time Unknowns

These are resolved inside their units and do not block the plan.

- Whether Draw strokes need a Rune `Compositor` pass or stay on Rune paths; decided by measured frame time in U10.
- The default execution provider choice; decided by the U13 benchmark on the reference machine, with CPU as the reproducible fallback.
- The exact face detector weights file and its manifest entry; chosen in U5 from the cited Apache-2.0 sources, pinned by SHA-256.
- The reference machine identity for R19 gates; named before U13 verification runs.
- The exact Rune dev revision bump policy; decided in U14 and enforced by Rune's pin checker.

### Risks & Dependencies

| Risk | Effect | Mitigation | Revisit trigger |
|---|---|---|---|
| Rune is pre-1.0 and moving | API churn blocks app work | Pin dev revision; thin views; pin checker in CI | Missing capability blocks two weeks; render misses budget |
| CoreML and CPU execution differ | Latency or accuracy variance | `--ep` switch; `doctor` reports provider; bench both | Budget miss on reference machine |
| ONNX decode diverges from MediaPipe | Landmark or gesture drift | Fixture parity gate at 2% frame width | Parity test fails |
| Handedness is derived, not model output | Colors and calibration hand preference flip | Geometric handedness with mirrored-camera convention; left and right fixtures | Fixture mislabels a hand |
| macOS camera permission on dev builds | Prompt suppressed, capture fails | Ship as app bundle from U4; document TCC reset | Capture denied outside bundle |
| Linux fullscreen and multi-monitor vary by compositor | Projection window misplaced | Test on the Linux laptop; X11 fallback documented | Second target machine cannot fullscreen |
| Embedded models and wgpu grow the bundle | Size budget miss | LTO, strip; measure in CI; trim model set | Release exceeds 40 MB with no recoverable bytes |
| Blendshape model opset compatibility | Expressions fail to load | Verify in U5; pin an ORT version that loads it | Model fails to load on either EP |
| Scope creep from deferred items | v1 slips | Scope Boundaries list; deferred items need their own plan | A deferred item enters a unit |

### Alternatives Considered

- Incremental refactor of the TypeScript and Python tree. Rejected by the user's gut-and-rewrite direction; it would preserve three processes and the browser dependency.
- Rust core with a browser canvas. Rejected with the native-GUI decision; keeps browser resource cost.
- Blood for the core. Rejected: pre-alpha, unaudited crypto and TLS, no camera or CV ecosystem, known ownership-checker gaps.
- egui or eframe. Not chosen. Mature, but weaker headless snapshot verification and custom GPU pass story; retained as the fallback renderer.
- Python with MediaPipe directly. Rejected: interpreter hop and packaging cost; the ONNX models cover the same landmarks under Apache-2.0.
- InsightFace face models. Rejected: non-commercial license.

### Phased Delivery and Roadmap

| Phase | Units | Outcome | Exit gate |
|---|---|---|---|
| 0. Foundations | U1–U3 | New workspace, pure core with ported tests, persistence | `cargo test -p dixi-core` green; CI green |
| 1. Live vision | U4–U7 | Camera, models, hand and face trackers | Fixture parity gates green |
| 2. Native surface | U8–U11 | Windows, calibration wizard, scenes, debug console | Headless snapshots green; manual end-to-end run on hardware |
| 3. Operability | U12–U14 | CLI, replay, bench, packaging, docs | Verification Contract gates pass |

After v1, the deferred list is the roadmap input: auto-calibration, occlusion masking, gesture record and playback (reuses U13 bundles), scene SDK and showcase, AI ask-path, Windows packaging. Details live in `ROADMAP.md`, which U14 rewrites.

### System-Wide Impact

- The repository becomes a Rust workspace. `packages/` and old root docs disappear from `main` and remain on `legacy`.
- CI and release workflows are replaced. Old deployment scripts and Docker files are removed.
- Calibration format is new. Existing browser localStorage calibrations are not imported; first run recalibrates, which matches the under-60-second criterion.
- macOS users see a camera permission prompt tied to the app bundle. Linux users need `libxkbcommon` and Wayland client libraries.
- No server, database, or hosted surface remains, so no production data or tenant concerns exist.

### Documentation Plan

- `README.md`: what Dixi is, build and install, five-minute quickstart, CLI reference, link to the plan and legacy branch.
- `docs/ARCHITECTURE.md`: crates, pipeline, threading, calibration, scene contract.
- `docs/MODELS.md`: each model, license, SHA-256, upstream, input shape.
- `docs/SCENES.md`: the reducer plus view contract and one complete example scene under 200 lines.
- `ROADMAP.md`: v1.x items from the deferred list. Delete `DEPLOYMENT.md`, `WORK_LOG.md`, and `CONTRIBUTING.md` bloat; legacy copies remain on `legacy`.

---

## Implementation Units

### Unit Index

| Unit | Name | Phase | Depends on | Requirements |
|---|---|---|---|---|
| U1 | Repo reset, workspace scaffold, CI | 0 | — | R1, R2 |
| U2 | Pure core: math, gestures, homography, calibration FSM, scene model | 0 | U1 | R4, R5, R6, R9, R13 |
| U3 | Settings and calibration persistence | 0 | U2 | R3, R9 |
| U4 | Camera capture service | 1 | U1 | R3, R8 |
| U5 | Model bundle and runtime | 1 | U1 | R1, R3, R19 |
| U6 | Hand tracker | 1 | U2, U4, U5 | R4, R5, R6 |
| U7 | Face tracker | 1 | U2, U5 | R7 |
| U8 | App shell and pipeline wiring | 2 | U3–U7 | R2, R10, R19 |
| U9 | Calibration wizard UI | 2 | U2, U3, U8 | R9, R10 |
| U10 | Chrome, scenes, and rendering | 2 | U2, U8, U9 | R10, R11, R12, R13, R14 |
| U11 | Debug console, overlays, and metrics | 2 | U8, U10 | R15, R17, R19 |
| U12 | CLI commands, doctor, logs | 3 | U3, U5, U8, U11 | R14, R16, R17 |
| U13 | Replay, recording, and bench harness | 3 | U6–U8, U12 | R17, R18, R19 |
| U14 | Packaging, release CI, documentation | 3 | All | R1, R2, R3, R16, R19 |

### U1. Repo reset, workspace scaffold, CI

**Goal.** Archive the legacy tree and stand up a compiling Rust workspace with CI.

**Requirements.** R1, R2.

**Dependencies.** None.

**Files.** `Cargo.toml`, `rust-toolchain.toml`, `.gitignore`, `LICENSE`, `README.md`, `crates/dixi-core/Cargo.toml`, `crates/dixi-core/src/lib.rs`, `crates/dixi-vision/Cargo.toml`, `crates/dixi-vision/src/lib.rs`, `crates/dixi-app/Cargo.toml`, `crates/dixi-app/src/lib.rs`, `crates/dixi-cli/Cargo.toml`, `crates/dixi-cli/src/main.rs`, `.github/workflows/ci.yml`.

**Approach.** Create `legacy` at `188c5c6` (KTD11). Replace `main` contents with a four-crate workspace at resolver 3, edition 2024, shared lints, release profile stub (KTD1, KTD2, KTD12). Delete `packages/`, old workflows, and old root docs; keep `docs/plans/`. `dixi-cli` parses a version flag only. CI matrix: macos-arm64 and ubuntu-x86_64 for fmt, clippy with warnings denied, test, build.

**Patterns to follow.** Workspace layout from the Rune repo's own crates; Rune's `docs/rust-best-practices.md` for crate hygiene; Rune `check_rune_pins.py` into `scripts/` (KTD3).

**Test scenarios.** `Test expectation: none -- scaffolding; verified by CI build and a version flag smoke check.`

**Verification.** CI green on both runners. `dixi --version` prints the crate version. `git show legacy:packages/frontend/src/vision/gestures.ts` exists while `main` has no `packages/`.

### U2. Pure core: math, gestures, homography, calibration FSM, scene model

**Goal.** Port every legacy tracking rule and state machine into `dixi-core` with no hardware dependencies.

**Requirements.** R4, R5, R6, R9, R13.

**Dependencies.** U1.

**Files.** `crates/dixi-core/src/lib.rs`, `landmarks.rs`, `gesture.rs`, `smooth.rs`, `homography.rs`, `calibration.rs`, `scene.rs`; tests `crates/dixi-core/tests/homography.rs`, `tests/gesture.rs`, `tests/smoother.rs`, `tests/calibration_fsm.rs`.

**Approach.** Port constants and rules from KTD6 verbatim. Landmark table with the legacy indices: wrist 0, thumb tip 4, index tip 8, middle tip 12, ring tip 16, pinky tip 20, index MCP 5, middle MCP 9, ring MCP 13, pinky MCP 17. Pinch strength and 0.82/0.70 hysteresis. Finger extension by the 1.15 ratio; pinch, open palm, closed fist, and point derived geometrically. Cursor selection and the exponential smoother with outlier rejection. Normalized DLT homography with corner validation and inversion. Calibration capture state machine with right-hand preference, dwell, leave distance, cancel snapshot, and degenerate restart. Scene trait as tracking frame in, render model out. All floating point in f64. Add `proptest` invariants for homography.

**Patterns to follow.** Legacy `homography.ts`, `gestures.ts`, and `visionStore.ts` test cases as the first ported tests. Read the legacy test files under `packages/frontend/src/vision/__tests__/` on `legacy` for exact fixture values.

**Test scenarios.**

- Homography of four camera corners maps each to its configured projector corner within 1e-6; identity pairs yield the identity matrix.
- Collinear corners, duplicate corners closer than 0.01, and a near-zero w term are rejected; a random non-degenerate set passes round-trip inversion within 1e-6.
- Pinch strength equals 1.0 at 0.25 times hand size, 0 at 1.0 times, clamps at both ends, and yields 0 when hand size is zero.
- Hysteresis: strength 0.75 is not pinching, 0.85 is pinching, 0.75 stays pinching, 0.68 releases (AE1).
- Finger extension boundary: 1.2 times MCP distance is extended, 1.1 is not.
- Cursor: non-pinch returns index tip; pinch returns thumb-index midpoint.
- Smoother: a target 0.2 away moves 35% closer in one step; a 0.5 jump is rejected; reset clears state; a lost hand resets filter and pinch state.
- Calibration FSM: 800 ms within 0.02 captures; leaving early resets dwell; leaving by 0.04 arms the next corner; right hand wins over left; cancel restores the prior point snapshot.
- Degenerate fourth corner restarts at corner one without touching the previously saved calibration (AE2).
- In-memory calibration validation rejects NaN, wrong arity, and out-of-range coordinates.

**Verification.** `cargo test -p dixi-core` green; clippy clean; no crate dependency outside `serde`, `proptest`, and `thiserror`-class error crates.

### U3. Settings and calibration persistence

**Goal.** Persist settings and calibration to the platform config directory with atomic writes and quarantine.

**Requirements.** R3, R9.

**Dependencies.** U2.

**Files.** `crates/dixi-core/src/store.rs`, `crates/dixi-core/src/settings.rs`, `crates/dixi-cli/src/paths.rs`, `crates/dixi-core/tests/store.rs`.

**Approach.** Config directory resolved by `dixi-cli` paths and injected into core as a path. Settings are TOML with defaults. Calibration is versioned JSON per KTD7. Writes use temp file plus rename. Invalid calibration is renamed to a `.corrupt-<timestamp>` sibling with a warning event (AE5). An environment override redirects the config root for tests.

**Patterns to follow.** Legacy `visionStore.ts` validation rules and its `dixi-calibration-v1` and `dixi-camera-v1` keys, mapped to files.

**Test scenarios.**

- Empty directory: defaults load, nothing crashes; saving settings then reloading returns identical values.
- Calibration round-trip preserves points, homography, and camera id.
- Corrupt JSON is quarantined and load reports absent calibration.
- NaN in a stored coordinate is rejected and quarantined.
- A future schema version is refused with a clear warning; unknown extra fields are ignored.
- A failed write leaves the previous file byte-identical.
- `--config` or the environment override changes the root; camera id survives reload.

**Verification.** `cargo test -p dixi-core --test store` green.

### U4. Camera capture service

**Goal.** Enumerate, open, and stream camera frames on a background thread with unplug recovery.

**Requirements.** R3, R8.

**Dependencies.** U1.

**Files.** `crates/dixi-vision/src/camera.rs`, `crates/dixi-vision/src/frame.rs`, `crates/dixi-vision/src/error.rs`, `crates/dixi-vision/tests/capture_logic.rs`, `crates/dixi-vision/tests/camera_list.rs`.

**Approach.** `nokhwa` backend behind a small trait so tests inject a fake device (KTD4). Capture thread grabs at the highest supported rate up to 30 fps, converts to RGB, stamps monotonic time. A latest-wins slot delivers frames; counters track produced, consumed, and dropped. Device errors move state to disconnected; a 1-second poll reopens the device on return (AE3). Requested unsupported formats fall back to the nearest supported one with one log line.

**Patterns to follow.** Legacy `browserTrackingSource.ts` hand-loss reset semantics; `nokhwa` examples for format negotiation.

**Test scenarios.**

- A consumer that stalls for five frames receives only the sixth and reports four drops.
- Open failure returns a typed error naming the device.
- A known YUYV pattern converts to the expected RGB values.
- Disconnect emits an event; reconnect after the fake reports present emits a ready event.
- No camera present: `cameras` returns an empty list with success.
- A second open of the same device while streaming is refused without panicking.

**Verification.** `cargo test -p dixi-vision` camera tests green; `dixi cameras --json` exits 0 on a device-less runner.

### U5. Model bundle and runtime

**Goal.** Embed the five ONNX models, verify their hashes, and configure ONNX Runtime sessions with provider fallback.

**Requirements.** R1, R3, R19.

**Dependencies.** U1.

**Files.** `crates/dixi-vision/src/models.rs`, `crates/dixi-vision/src/runtime.rs`, `crates/dixi-vision/assets/models/MANIFEST.json`, `.../LICENSES.md`, five `.onnx` assets, `crates/dixi-vision/tests/models_manifest.rs`, `crates/dixi-vision/tests/runtime_smoke.rs`.

**Approach.** Assets and provenance from KTD4: OpenCV Zoo palm and hand landmark, MediaPipe-derived face detector, landmarker, and blendshape. Manifest entries carry file, SHA-256, license, upstream URL, and input shape. Bytes are embedded with compile-time inclusion (KTD12). Runtime builds one environment, creates sessions lazily with a warmup inference, picks CoreML on macOS then CPU, and logs the provider. Provider init failure falls back to CPU with a warning.

**Patterns to follow.** `ort` session builder examples; MediaMolder's published SHA-256 values for the blendshape pair (`face_landmarks_detector.onnx` 3e824fb9…, `face_blendshapes.onnx` f6bd15b9…).

**Test scenarios.**

- Every manifest entry's hash matches embedded bytes; a tampered copy in a temp manifest fails verification.
- Manifest lists exactly the five expected models with license fields populated.
- CPU runtime creates all five sessions and reports expected input and output names.
- Zero-tensor warmup completes and logs elapsed time without a hard threshold.
- `--ep cpu` records CPU as the provider; an unknown provider string is a usage error.
- A missing asset file fails the manifest test with the file name.

**Verification.** `cargo test -p dixi-vision --test models_manifest --test runtime_smoke` green.

### U6. Hand tracker

**Goal.** Detect up to two hands, decode 21 landmarks, label handedness, and emit core-ready hand data.

**Requirements.** R4, R5, R6.

**Dependencies.** U2, U4, U5.

**Files.** `crates/dixi-vision/src/hand/mod.rs`, `palm.rs`, `landmark.rs`, `decode.rs`, `tracker.rs`, `crates/dixi-vision/tests/hand_decode.rs`, `crates/dixi-vision/tests/hand_parity.rs`, `crates/dixi-vision/tests/fixtures/hand/` (landmark fixtures and expected outputs).

**Approach.** Palm detector at 192 px with anchor decode and non-max suppression. Per hand, crop and rotate to the palm, run the landmark model at 224 px, map back to image space. Handedness derived geometrically from thumb side relative to the wrist-to-pinky axis, adjusted for mirrored capture (risk table). Cross-frame association by nearest wrist within 0.15 keeps a stable left/right identity; unmatched hands start fresh. Gesture classification stays in core (KTD6). Parity fixtures are generated once from a MediaPipe reference pipeline against the same images.

**Patterns to follow.** OpenCV Zoo MediaPipe hand pipeline; [air-mouse](https://github.com/deadhearth01/air-mouse) rotated crops and SSD decode; [touchless-mac](https://github.com/qualixar/touchless-mac) filtering.

**Test scenarios.**

- Fixture frame decodes palm box within 1 px of expected; overlapping duplicate boxes collapse to one.
- Landmark fixture yields 21 points within 2% of frame width of reference; handedness matches fixture for left and right hands.
- Frame with no hand returns empty results and no error; a palm below threshold is not emitted.
- Two-hand frame returns two results with distinct labels.
- Crossing hands across three frames keep their identities by nearest wrist association.
- Gesture frames: pinch fixture yields pinch, open hand yields open palm, fist yields closed fist, pointing hand yields point.
- Hand disappears for one frame: output is absent and next appearance starts a fresh state after smoothing reset.

**Verification.** `cargo test -p dixi-vision hand` green; parity report prints maximum deviation.

### U7. Face tracker

**Goal.** Detect one face, decode 478 landmarks, derive head pose and key points, and score blendshape expressions.

**Requirements.** R7.

**Dependencies.** U2, U5.

**Files.** `crates/dixi-vision/src/face/mod.rs`, `detect.rs`, `landmark.rs`, `blendshape.rs`, `pose.rs`, `crates/dixi-vision/tests/face_decode.rs`, `crates/dixi-vision/tests/face_parity.rs`, `crates/dixi-vision/tests/fixtures/face/`.

**Approach.** Face detector at 128 px selects the largest face. Landmarker at 256 px outputs 478 points with presence scores. Blendshape model runs on the aligned face crop and returns named scores. Key points (eyes, nose tip, mouth center) and bounding box map to legacy field meanings. Head tilt and turn derive from eye corners, nose tip, and eye line with a documented sign convention. Expressions expose the full score map plus a top-list above 0.5. No face yields none, never an error (AE4).

**Patterns to follow.** [yakhyo/mediapipe-face-mesh-onnx](https://github.com/yakhyo/mediapipe-face-mesh-onnx) pre/post processing; MediaMolder's converted blendshape pair.

**Test scenarios.**

- Frontal fixture: 478 landmarks, bounding box within 2% frame width, key points at expected indices.
- Yaw fixture: turn sign and magnitude match reference within 5 degrees; tilt fixture matches likewise.
- Open-mouth fixture: `jawOpen` is the top expression above 0.5; neutral fixture has no expression above 0.9.
- Two faces in frame: only the larger face is reported.
- Empty frame: none returned, no error event.
- Blendshape output count matches the model's category list.

**Verification.** `cargo test -p dixi-vision face` green; parity report within the 2% gate.

### U8. App shell and pipeline wiring

**Goal.** Launch the Rune app with control and projection windows, wire capture to inference to core to UI, and own window and monitor selection.

**Requirements.** R2, R10, R19.

**Dependencies.** U3, U4, U5, U6, U7.

**Files.** `crates/dixi-app/src/lib.rs`, `app.rs`, `state.rs`, `pipeline.rs`, `windows.rs`, `monitor.rs`, `crates/dixi-app/tests/pipeline_state.rs`, `crates/dixi-app/rune.toml` bundle settings.

**Approach.** Rune app with two windows: a fixed-width control window and a projection window placed fullscreen and borderless on the chosen monitor (KTD3). App status machine: idle, starting, ready, running, error. Pipeline threads per KTD5 with a source trait so fake sources drive tests. Scene host owned by app state. Keyboard shortcuts for Esc, scene switch, and overlay toggles registered here. App bundle camera usage string added early so developer builds get permission. First task: prove two-window placement and borderless fullscreen on a second monitor with a minimal Rune app before wiring the pipeline.

**Patterns to follow.** Rune multi-window and `Live<T>` examples from the Rune repo; legacy `Launcher.tsx` / `Dock.tsx` state gating of scenes until vision is ready.

**Test scenarios.**

- Status machine: idle to starting to ready to running with a fake source; camera error moves to error with message; reconnect returns to starting.
- Latest-wins: ten produced frames with a stalled consumer result in one consumed frame and nine dropped.
- Frames carry monotonic timestamps into scene reducers.
- Monitor selection maps a chosen monitor index to projection window bounds for primary and secondary fake monitors.
- Shutdown joins the capture and inference threads within one second.
- Esc during calibration routes to cancel; Esc outside calibration does nothing.
- Scenes stay disabled until status is running.
- Adaptive degradation: after a frame over 25 ms, the next frame requests hand inference only; after a frame under 25 ms, face inference resumes.

**Verification.** `cargo test -p dixi-app --test pipeline_state` green; app launches on macOS with a live camera.

### U9. Calibration wizard UI

**Goal.** Present the four-corner calibration wizard and drive the core FSM end to end.

**Requirements.** R9, R10.

**Dependencies.** U2, U3, U8.

**Files.** `crates/dixi-app/src/calibration_ui.rs`, `crates/dixi-app/src/views/wizard.rs`, `crates/dixi-app/tests/calibration_wizard.rs`, `crates/dixi-app/tests/snapshots/calibration_*.png`.

**Approach.** Projection window draws targets at 5% insets and a corner progress view; control window shows a camera preview and instructions. The view renders only FSM state. Success shows reprojection error and flashes for 1200 ms. Cancel and Esc restore the snapshot (AE6). Headless tests feed synthetic cursor streams and assert element-tree text and snapshots.

**Patterns to follow.** Legacy `CalibrationOverlay.tsx` dwell and release rules (KTD6); VisionHUD calibrate controls.

**Test scenarios.**

- Wizard start shows corner one of four active on its projected target.
- A synthetic dwell of 800 ms advances the counter; early exit resets dwell progress.
- Holding for 800 ms then moving 0.04 arms the next target.
- Degenerate capture shows the retry message and restarts at corner one while the saved calibration is unchanged (AE2).
- Cancel before completion restores the previous homography and closes the wizard.
- Success state displays the reprojection error and completes after the flash.
- Recalibrate from the HUD opens the wizard with the current calibration as the restore snapshot.
- Headless snapshot of step one and step four renders without overlap or clipping at 1280x720.

**Verification.** `cargo test -p dixi-app --test calibration_wizard` green; snapshots reviewed.

### U10. Chrome, scenes, and rendering

**Goal.** Deliver launcher, dock, HUD, cursors, and the Draw and Shapes scenes with parity behavior.

**Requirements.** R10, R11, R12, R13, R14.

**Dependencies.** U2, U8, U9.

**Files.** `crates/dixi-core/src/scenes/mod.rs`, `draw.rs`, `shapes.rs`, `crates/dixi-core/tests/scenes.rs`, `crates/dixi-app/src/scenes/mod.rs`, `draw_view.rs`, `shapes_view.rs`, `crates/dixi-app/src/chrome/mod.rs`, `launcher.rs`, `dock.rs`, `hud.rs`, `cursor.rs`, `crates/dixi-app/tests/scene_snapshots.rs`, `crates/dixi-app/tests/chrome_state.rs`.

**Approach.** Reducers in core per KTD8, rendering in Rune. Draw reducer ports stroke width 6, 0.002 jitter cutoff, per-hand colors, dot for single point, open hand lift, fist clear. Shapes reducer ports three shapes with radius 0.07, grab threshold 0.1, second-hand pinch scaling by distance ratio, pulse decay. Scene state lives for the session; switching scenes keeps Draw strokes. Launcher cards enable only when status is running; dock hides while calibrating; HUD shows status, fps, inference ms, and a warning above 25 ms. The face overlay toggle draws mesh, box, and key points on the projection window and lists top expressions in the HUD. Control window controls are keyboard-focusable, and projection overlays never take focus. Cursors render with `Live<T>`; missing hand hides its cursor. If stroke path rendering misses the frame budget, move stroke rendering to a Rune `Compositor` pass (Implementation-Time Unknowns).

**Patterns to follow.** Legacy `DrawScene.tsx` and `GestureShapes.tsx`; `VisionHUD.tsx` warning threshold.

**Test scenarios.**

- Draw: pinch-down starts a stroke at the mapped point; successive pinching points append; points under 0.002 from the previous are dropped.
- Draw: single point renders a dot; open hand ends the stroke; the next pinch starts a second stroke.
- Draw: fist clears all strokes for both hands.
- Draw: two hands produce two strokes with distinct colors.
- Draw: calibrated input uses homography; uncalibrated input mirrors x.
- Shapes: pinch within 0.1 grabs the nearest shape; dragging moves it with the offset preserved; release drops it.
- Shapes: while held, a second-hand pinch doubles the hand distance and doubles the scale; pulse decays to zero over its duration.
- Shapes: a pinch outside any grab radius grabs nothing.
- Session: switching Draw to Shapes to Draw retains strokes; switching resets cursors when hands are lost.
- Chrome: launcher cards disabled before ready, enabled when running; dock hidden while calibrating.
- HUD: warning visible at 30 ms inference, absent at 20 ms; fps text updates from synthetic ticks.
- Face overlay on: a face frame draws mesh, box, and key points; no face draws nothing; HUD lists top expression names above 0.5.
- Launcher and HUD empty and error states render clear text when no camera or no second monitor exists.
- Snapshot: launcher, HUD, Draw with two strokes, and Shapes with a grabbed shape render at 1280x720 with no clipping.

**Verification.** `cargo test -p dixi-core --test scenes` and `cargo test -p dixi-app --test scene_snapshots --test chrome_state` green.

### U11. Debug console, overlays, and metrics

**Goal.** Make live metrics, overlays, and logs visible in the app.

**Requirements.** R15, R17, R19.

**Dependencies.** U8, U10.

**Files.** `crates/dixi-core/src/metrics.rs`, `crates/dixi-app/src/debug.rs`, `crates/dixi-app/src/overlays.rs`, `crates/dixi-core/tests/metrics.rs`, `crates/dixi-app/tests/debug_console.rs`, `crates/dixi-app/tests/snapshots/debug_console.png`.

**Approach.** Metrics ring buffer of 600 frames: sequence, capture time, inference ms, pipeline ms, end-to-end ms, fps over a one-second window, dropped count, provider. Percentiles computed on demand. Log tail from a tracing layer ring buffer of 500 lines with a level filter. Overlays drawn in the projection window: hand landmarks and connections, face mesh points, bounding box and key points, calibration corner markers with residuals, and a homography grid. Toggles come from keyboard shortcuts in U8. Console shows an empty state when no source is active.

**Patterns to follow.** Rune perf monitor panel patterns; legacy `DebugLog.tsx` tail behavior.

**Test scenarios.**

- Ring buffer evicts oldest at 601 samples; p95 of 1 to 100 matches the expected value.
- 30 ticks in one second yield fps 30; a second with 12 ticks yields 12.
- Dropped count increments only when a frame is overwritten unconsumed.
- Log layer captures events at or above filter level and ignores lower ones; clearing logs does not drop later events.
- Overlay toggle keys change overlay state and nothing else.
- Face absent: face overlay draws nothing and no error is recorded (AE4).
- Debug console empty state renders when the source is absent.
- Snapshot of debug console with sample metrics renders without clipping.

**Verification.** `cargo test -p dixi-core --test metrics` and `cargo test -p dixi-app --test debug_console` green.

### U12. CLI commands, doctor, logs

**Goal.** Deliver the full CLI surface, doctor checks, and machine output.

**Requirements.** R14, R16, R17.

**Dependencies.** U3, U5, U8, U11.

**Files.** `crates/dixi-cli/src/main.rs`, `cli.rs`, `output.rs`, `logging.rs`, `commands/mod.rs`, `commands/run.rs`, `cameras.rs`, `monitors.rs`, `calibrate.rs`, `doctor.rs`, `logs.rs`, `models.rs`, `crates/dixi-cli/tests/cli_contract.rs`.

**Approach.** `clap` commands and global flags per KTD9, R16. Default command is `run`. JSON output uses stable snake_case fields. Exit codes: 0 success, 1 runtime failure, 2 usage. `doctor` checks toolchain, config path, camera list, monitor list, model hashes, execution provider, Rune revision. On a device-less runner, missing camera or monitor is reported as unavailable, not failure. Logging setup per KTD9: stderr plus rotating file plus console ring layer. `calibrate` opens the app directly into the wizard. `logs` reads the file with `--follow` and `--lines`.

**Patterns to follow.** Rune CLI patterns (`rune doctor`, `rune check`) for command tone and doctor output.

**Test scenarios.**

- Help lists every subcommand and global flag; unknown subcommand exits 2.
- `cameras --json` on a device-less runner prints an empty array and exits 0.
- `monitors --json` prints objects with index, name, size, and primary flag.
- `doctor --json` reports each section, exits 0, and marks missing camera as unavailable.
- `doctor` exits 1 when a model hash mismatches.
- `models verify --json` lists each model with ok status; a tampered manifest yields exit 1.
- `logs --lines 5` prints the last five lines of a temp log file; `--follow` streams appended lines then stops on signal.
- `--log-format json` writes one JSON object per line with level, target, message, timestamp.
- `--fps-cap 5` overrides config; invalid values exit 2.
- `run --replay <bundle>` hands off to replay and exits with its status.
- `calibrate` without a camera exits 1 with a clear message.

**Verification.** `cargo test -p dixi-cli --test cli_contract` green.

### U13. Replay, recording, and bench harness

**Goal.** Record sessions, replay deterministically, and enforce the R19 budgets through one benchmark command.

**Requirements.** R17, R18, R19.

**Dependencies.** U6, U7, U8, U12.

**Files.** `crates/dixi-core/src/clock.rs`, `crates/dixi-vision/src/source.rs`, `replay.rs`, `record.rs`, `crates/dixi-cli/src/commands/replay.rs`, `bench.rs`, `crates/dixi-vision/tests/replay.rs`, `crates/dixi-cli/tests/bench_contract.rs`, `crates/dixi-vision/tests/fixtures/sessions/` (landmark bundle and short frame bundle).

**Approach.** Source trait unifies live camera and bundle. Record mode writes manifest plus landmark stream or compressed frames (KTD10). Landmark replay uses a virtual clock and runs core reducers; frame replay runs real models. Bench reports latency p50 and p95, fps, startup ms, peak RSS, and bundle bytes, with a gate per budget. Exit code 1 when a gate fails. The reference machine is named before strict gates run; CI runs smoke mode only.

**Patterns to follow.** No legacy counterpart; model on the Rune perf-monitor and Rune headless snapshot harness ideas.

**Test scenarios.**

- Recording ten landmark frames writes a manifest listing ten entries with hashes.
- Replaying a landmark bundle twice yields identical tracking and scene outputs.
- Frame bundle replay reports all bench keys with numeric values.
- Bench with a deliberately slow synthetic stage exits 1 and names the failed gate `latency_p95`.
- Replay timestamps come from the manifest, not wall clock.
- A bundle missing a frame file returns a typed error naming the file.
- Recording over an existing bundle path refuses unless overwrite is explicit.
- Bench JSON matches the documented schema fields.

**Verification.** `cargo test -p dixi-vision --test replay` and `cargo test -p dixi-cli --test bench_contract` green; `dixi bench --replay <ref bundle> --json` runs on the reference machine.

### U14. Packaging, release CI, documentation

**Goal.** Ship signed-ready bundles on both platforms with docs that match the product.

**Requirements.** R1, R2, R3, R16, R19.

**Dependencies.** All.

**Files.** `.github/workflows/ci.yml`, `release.yml`, `scripts/check-rune-pins.py`, `Cargo.toml` release profile, `crates/dixi-app/rune.toml`, `README.md`, `ROADMAP.md`, `docs/ARCHITECTURE.md`, `docs/MODELS.md`, `docs/SCENES.md`, `scripts/test_check_rune_pins.py`.

**Approach.** Release profile with LTO and strip (KTD12). macOS bundle via `rune bundle` with camera usage text; Linux tarball with desktop entry. CI adds Rune pin check, model manifest test, UI snapshots, CLI contract, and a bench smoke that records numbers without failing shared runners. Release workflow builds both bundles and fails if size exceeds 40 MB. Docs per Documentation Plan; example scene in `docs/SCENES.md` kept under 200 lines with a line-count check in CI.

**Patterns to follow.** Rune `scripts/check_rune_pins.py` and bundling docs from the Rune repo.

**Test scenarios.**

- Pin-check script fails on a mismatched revision fixture and passes on a consistent fixture.
- Docs example scene line count is at most 200.
- README quickstart commands match the real CLI help.
- `Test expectation: none -- packaging and documentation; the pin-check and example-scene checks cover the scripted behavior.`

**Verification.** Release workflow produces a macOS bundle and a Linux tarball under budget; CI green; `docs/MODELS.md` lists hashes matching the manifest.

---

## Verification Contract

| Gate | Command or check | Passes when | Environment |
|---|---|---|---|
| Format | `cargo fmt --all -- --check` | No diff | CI, both platforms |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` | Zero warnings | CI, both platforms |
| Workspace tests | `cargo test --workspace` | All green | CI, both platforms |
| Core parity | `cargo test -p dixi-core --test homography --test gesture --test smoother --test calibration_fsm --test scenes --test store --test metrics` | All ported scenarios pass | CI |
| Vision parity | `cargo test -p dixi-vision --test hand_parity --test face_parity --test hand_decode --test face_decode --test models_manifest` | Landmarks within 2% frame width; hashes match | CI |
| Replay determinism | `cargo test -p dixi-vision --test replay` | Identical outputs across runs | CI |
| CLI contract | `cargo test -p dixi-cli --test cli_contract --test bench_contract` | Exit codes and JSON shapes hold | CI |
| Device-less doctor | `dixi doctor --json` | Exit 0; missing camera reported unavailable | CI |
| UI snapshots | `cargo test -p dixi-cli --features devtools --test scene_snapshots` | Snapshots generated and compared; tree assertions pass | CI headless; PNGs reviewed |
| Rune pin | `python3 scripts/check-rune-pins.py` | Pinned revision consistent | CI |
| Latency | `dixi bench --replay <ref-720p> --json` | `latency_p95` under 50 ms; fps 24 or higher | Reference machine |
| Startup | Same bench | `startup_ms` under 2000 | Reference machine |
| Memory | Same bench | `peak_rss_mb` under 300 | Reference machine |
| Empty-frame CPU | Sit in view of no hands or face, sample 30 s after warmup | Average under 10% of one core | Reference machine |
| Bundle size | Release artifact size | Under 40 MB per bundle | Release workflow |
| Offline | Dependency tree contains no HTTP or TLS client; runtime smoke passes with networking disabled | No runtime network | CI |
| Hardware end-to-end | Manual: launch, Calibrate, Draw, Shapes, face overlay | All scenes behave; no crash on unplug or replug | macOS with camera and projector |
| Release build | `release.yml` | macOS bundle and Linux tarball produced | Release workflow |

## Definition of Done

1. Every R in the Product Contract is implemented and traced to at least one unit.
2. Every gate in the Verification Contract passes on its named environment, with output recorded.
3. `legacy` holds `188c5c6`; `main` contains only the workspace, scripts, docs, and workflows listed in Output Structure.
4. The app launches from a release bundle on macOS, opens both windows, and completes calibration, Draw, Shapes, and face overlay on real hardware.
5. `dixi bench` on the reference machine meets the latency, fps, startup, memory, and size budgets.
6. `dixi doctor --json`, `dixi cameras --json`, `dixi logs`, and `dixi replay` behave per the CLI contract.
7. Model licenses and hashes are documented and verified by test.
8. README, ARCHITECTURE, MODELS, SCENES, and ROADMAP describe the shipped product, with the example scene under 200 lines.
9. No deferred item is half-built in `main`; each deferred item appears in `ROADMAP.md`.
10. Shared UI snapshots were inspected for clipping, overlap, and contrast.
