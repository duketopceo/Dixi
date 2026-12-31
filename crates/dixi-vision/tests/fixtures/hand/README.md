# Hand fixtures

Generated once for the U6 hand tracker parity tests.

- `fixtures.json` stores normalized landmarks, palm boxes, confidence, geometric
  handedness, expected gesture, and expected track labels per image.
- `images/` contains the source JPEGs copied unchanged.
- `onnx_hands` is the MediaPipe palm and hand ONNX models run through the
  OpenCV Zoo post-processing that the Rust implementation follows. Tests
  compare Rust landmarks against these values within 2% of frame width.
- `mediapipe_hands` is the Python MediaPipe Tasks `HandLandmarker` 1.5.0 output
  on the same images, retained as an independent cross-check. Small pixel
  differences come from crop and resampling differences between the two
  pipelines.
- Handedness is geometric: positive cross product of wrist-to-pinky and
  wrist-to-thumb-MCP is `left`; negative is `right`. When two hands collide on
  one label, the leftmost wrist keeps its preferred label and the other takes
  the opposite label. Mirrored capture swaps both labels in the tracker.
- MediaPipe assets come from
  `https://storage.googleapis.com/mediapipe-assets/<name>`. `ok_hand.jpg` is
  CC0 by faceofwiki from Wikimedia Commons
  `https://commons.wikimedia.org/wiki/File:A-OK.JPG`.
- `thumb_up.jpg` supplies the closed-fist gesture fixture. Core gesture rules
  treat the thumb separately, so a closed hand with an extended thumb is
  `ClosedFist`.
