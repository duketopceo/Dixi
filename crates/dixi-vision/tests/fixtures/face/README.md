# Face fixtures

Generated for the U7 face tracker parity tests.

- `fixtures.json` stores expected landmarks, bounding box, key points, head pose,
  presence score, all 52 blendshape scores, and the filtered top expressions.
- `images/` contains the source JPEGs copied from Wikimedia Commons 500 px
  thumbnails unless noted below.
- Expected values come from the embedded ONNX models in
  `crates/dixi-vision/assets/models/` run with ONNX Runtime CPU and OpenCV.
  The pipeline follows the documented MediaPipe Face Landmarker geometry:
  a 128 px letterboxed detector, largest-face selection, a 256 px rotated face
  crop, 478 landmarks normalized to image space, and blendshape scoring on
  full-image pixel coordinates. The reference generator is intentionally not
  committed.
- Blendshape inputs use `[landmark.x * frame_width, landmark.y * frame_height]`
  in the 146-index order required by the upstream model. The ONNX contract is
  documented at
  `https://huggingface.co/t9749/mediapipe-face-landmarker-onnx/raw/main/README.md`.
  The embedded ONNX assets are Apache-2.0.

## Head pose contract

- `tilt_degrees` is
  `atan2(right_eye.y - left_eye.y, right_eye.x - left_eye.x)` in degrees.
  Positive tilt slopes down toward image right.
- `turn_degrees` is `(nose_tip.x - eye_midpoint.x) * 30`. Positive turn places
  the nose tip right of the eye-line midpoint.
- Left eye is landmark 33, right eye is landmark 263, nose tip is landmark 4,
  and mouth center is landmark 13.
- `expressions` lists scores above 0.5 in descending order and excludes
  `_neutral`. `expression_scores` keeps all 52 scores in model order.

## Image provenance

All source pages and licenses were verified on Wikimedia Commons. Attribution
below is mandatory for the CC BY fixture.

| Fixture | Source | Author / credit | License | Notes |
| --- | --- | --- | --- | --- |
| `frontal_neutral.jpg` | [NASA Astronaut Christopher Williams (jsc2024e013691 alt).jpg](https://commons.wikimedia.org/wiki/File:NASA_Astronaut_Christopher_Williams_(jsc2024e013691_alt).jpg) | NASA Johnson Space Center / Josh Valcarcel, NASA Photo ID `jsc2024e013691_alt` | Public domain | 500x666 thumbnail, copied unchanged. Expected: one face, presence near 1, no top expressions. |
| `yaw_positive.jpg` | [Young woman laughing in a blue scarf, Quebec City.jpg](https://commons.wikimedia.org/wiki/File:Young_woman_laughing_in_a_blue_scarf,_Quebec_City.jpg) | Wilfredo Rodríguez (`Wilfredor`), own work | [CC0 1.0](http://creativecommons.org/publicdomain/zero/1.0/deed.en) | 500x333 thumbnail, copied unchanged. Expected: one face, positive turn, negative tilt. |
| `tilt_positive.jpg` | Derived from [Alan Bean NASA portrait (S69-38859).jpg](https://commons.wikimedia.org/wiki/File:Alan_Bean_NASA_portrait_(S69-38859).jpg) | NASA / Johnson Space Center | Public domain | Cropped from the 500x625 thumbnail to 220x220; see crop note. Expected: one face, positive tilt. |
| `mouth_open.jpg` | [The Yawn - Embera Village (8252019975).jpg](https://commons.wikimedia.org/wiki/File:The_Yawn_-_Embera_Village_(8252019975).jpg) | Alex Proimos, Sydney, Australia. Credit: The Yawn - Embera Village, Panama, 2012-12-07 | [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/) | 500x333 thumbnail supplied by Wikimedia Commons, copied unchanged. Expected: one face, `jawOpen` is the top expression above 0.5. |
| `two_faces.jpg` | [Barack Obama jokes with Joe Biden in the Oval Office, Feb. 9, 2015.jpg](https://commons.wikimedia.org/wiki/File:Barack_Obama_jokes_with_Joe_Biden_in_the_Oval_Office,_Feb._9,_2015.jpg) | Official White House photo by Pete Souza, `P020915PS-0148` | Public domain | 500x522 thumbnail, copied unchanged. Expected: two detected faces; the larger viewer-right face is reported. |
| `empty.jpg` | [MediaPipe cats_and_dogs.jpg](https://storage.googleapis.com/mediapipe-assets/cats_and_dogs.jpg) | MediaPipe assets | Apache-2.0 with MediaPipe assets | Copied unchanged from the hand fixtures. Expected: no face, `expected: null`. |

### Attribution for `mouth_open.jpg`

"The Yawn - Embera Village" by Alex Proimos is licensed under
[CC BY 2.0](https://creativecommons.org/licenses/by/2.0/). The source is the
[Wikimedia Commons file page](https://commons.wikimedia.org/wiki/File:The_Yawn_-_Embera_Village_(8252019975).jpg).
Wikimedia Commons supplied the 500 px thumbnail, which is copied unchanged here.
This test asset is used only for automated face-expression verification.

### Crop note for `tilt_positive.jpg`

The source is the 500x625 Wikimedia Commons thumbnail of the public-domain NASA
portrait of Alan Bean. It was cropped to a 220x220 square with PIL box
`(59, 18, 279, 238)`, then saved as JPEG quality 95. The crop isolates the face
and produces a positive eye-line tilt fixture.

## Parity gate

- All 478 normalized landmarks must stay within 2% of frame width in pixels.
- Bounding box components and key points use the same 2% frame-width gate.
- Head tilt and turn must stay within 5 degrees of the reference.
- Presence and all 52 blendshape scores must stay within 0.05 of the reference.
- An empty frame must return no face and no error.
