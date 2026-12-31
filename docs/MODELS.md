# Models

Five ONNX models are embedded in the `dixi` binary and verified against `crates/dixi-vision/assets/models/MANIFEST.json`.

| File | Role | Input shape | License | Upstream | SHA-256 |
|---|---|---|---|---|---|
| `palm_detection.onnx` | Locate hands before landmark regression | `[1, 192, 192, 3]` | Apache-2.0 | [OpenCV Zoo palm detection](https://github.com/opencv/opencv_zoo/tree/main/models/palm_detection_mediapipe) | `78ff51c38496b7fc8b8ebdb6cc8c1abb02fa6c38427c6848254cdaba57fcce7c` |
| `hand_landmarks.onnx` | Twenty-one hand landmarks per detected hand | `[1, 224, 224, 3]` | Apache-2.0 | [OpenCV Zoo hand pose](https://github.com/opencv/opencv_zoo/tree/main/models/handpose_estimation_mediapipe) | `db0898ae717b76b075d9bf563af315b29562e11f8df5027a1ef07b02bef6d81c` |
| `face_detector.onnx` | Locate faces | `[1, 128, 128, 3]` | Apache-2.0 | [MediaPipe face landmarker ONNX](https://huggingface.co/t9749/mediapipe-face-landmarker-onnx) | `c0a93c2f5bbe0fafeb24c0ae3443f9f941f0e3e9019e0ac69453a2e638cb3242` |
| `face_landmarks_detector.onnx` | Face mesh landmarks | `[1, 256, 256, 3]` | Apache-2.0 | [MediaPipe face landmarker ONNX](https://huggingface.co/t9749/mediapipe-face-landmarker-onnx) | `3cdfb2d9d9b3cfea1420e399e4a580b020083f91440ca68d3682bd0f2626a2e3` |
| `face_blendshapes.onnx` | Expression scores and head pose inputs | `[1, 146, 2]` | Apache-2.0 | [MediaPipe face landmarker ONNX](https://huggingface.co/t9749/mediapipe-face-landmarker-onnx) | `3f2e7be8748d33766f8078f7165ab1da72aad0c90956ad56b0046eca96134715` |

The four image inputs use NHWC layout. `face_blendshapes.onnx` consumes 146 normalized landmark coordinate pairs.

Model files are gzip-compressed at build time. Runtime decompression reproduces the exact manifest bytes. Buffers are dropped after verification or session creation.

Each manifest entry records a SHA-256 digest. `verify_embedded_models()` checks every asset at startup and in `dixi doctor`. `dixi models verify` prints each model result; a mismatch exits 1. `--manifest FILE` verifies another manifest for tamper testing. The full Apache-2.0 notice and upstream attributions live in `crates/dixi-vision/assets/models/LICENSES.md`.

ONNX Runtime selects CPU or CoreML according to the configured or resolved provider. Replay runs the same sessions and decoders on recorded image frames. Landmark bundles skip inference and exercise downstream geometry only.
