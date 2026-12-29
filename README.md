# Dixi

Dixi turns a webcam and a projector into a touchless canvas. One native binary captures the camera, tracks hands and faces on ONNX Runtime, maps them onto the projection through a four-point calibration, and draws interactive scenes on a GPU canvas.

Dixi is a Rust workspace. The legacy TypeScript, Node, and Python stack lives on the `legacy` branch.

## Status

The native rewrite is in progress. See `docs/plans/2026-12-29-1344-feat-dixi-rewrite-plan.md` for the product contract, units, and verification gates.

## Build

```sh
cargo build --workspace
cargo test --workspace
```

## Layout

| Crate | Holds |
|---|---|
| `dixi-core` | Pure math, gesture rules, homography, calibration state, scene reducers, store |
| `dixi-vision` | Camera capture, ONNX Runtime sessions, model decoding, replay |
| `dixi-app` | Native windows, views, and overlays |
| `dixi-cli` | The `dixi` binary: commands, logging, doctor |

## License

MIT. See `LICENSE`.
