# Dixi

Dixi turns a webcam and a projector into a touchless canvas. It captures frames, tracks hands and faces with ONNX Runtime, maps hands onto the projection through four-point calibration, and paints interactive scenes. The native runtime is Rust with Rune windows.

## Commands

```sh
dixi run --preview                 # live control and projection windows
dixi calibrate                     # four-corner calibration wizard
dixi replay path/to/bundle         # deterministic replay summary
dixi bench --replay path/to/bundle --smoke
dixi doctor --json
dixi logs --lines 100
dixi models verify
```

Global flags include `--config DIR`, `--json`, `--fps-cap N`, `--log-level`, `--log-format json`, and `--log-file PATH`. Unknown commands and invalid FPS exit 2. Runtime or verification failures exit 1.

## Build and test

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p dixi-app --features lean --test scene_snapshots
python3 scripts/test_check_rune_pins.py
```

Headless snapshots use `dixi-ui --snap out.png --window projection --scene draw --size 1280x720`.

## Docs

- [Architecture](docs/ARCHITECTURE.md)
- [Models](docs/MODELS.md)
- [Scenes](docs/SCENES.md)
- [Roadmap](ROADMAP.md)

The legacy TypeScript, Node, and Python stack lives on the `legacy` branch.

## License

MIT. See `LICENSE`.
