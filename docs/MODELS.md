# Models

Five ONNX models are compiled into the binary and verified against `crates/dixi-vision/assets/models/MANIFEST.json`.

| Model | Role |
|---|---|
| `palm_detection.onnx` | Locate hands before landmark regression |
| `hand_landmarks.onnx` | Twenty-one hand landmarks per detected hand |
| `face_detector.onnx` | Locate faces |
| `face_landmarks_detector.onnx` | Face mesh landmarks |
| `face_blendshapes.onnx` | Expression scores and head pose inputs |

Model files are gzip-compressed at build time. Runtime decompression reproduces the exact manifest bytes. Buffers are dropped after verification or session creation.

Each manifest entry records a SHA-256 digest. `verify_embedded_models()` checks every asset at startup and in `dixi doctor`. `dixi models verify` prints each model result; a mismatch exits 1. `--manifest FILE` verifies another manifest for tamper testing. Licensing files live beside the assets.

ONNX Runtime selects CPU or CoreML according to the configured or resolved provider. Replay runs the same sessions and decoders on recorded image frames. Landmark bundles skip inference and exercise downstream geometry only.
