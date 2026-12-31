# Dixi Roadmap

Version 1 scope covers the touchless canvas: Draw and Shapes, hand and face tracking, calibration wizard, debug console, CLI, replay, benchmark harness, and packaged bundles. Shipping requires real macOS hardware validation and release bundles under 40 MB.

| Phase | Units | Outcome |
|---|---|---|
| 0 | U1-U3 | Workspace, pure core, settings, calibration persistence |
| 1 | U4-U7 | Capture, embedded models, hand and face tracking |
| 2 | U8-U11 | Native windows, calibration, scenes, launcher, debug console |
| 3 | U12-U14 | CLI, replay and bench, packaging, docs, release CI |

## Deferred after v1

- **Local AI ask path**: optional on-demand requests through Ollama or another local runtime. No cloud fallback and no background model process.
- **Auto-calibration and drift correction**: infer corner geometry and correct gradual projector or camera movement during a session. Keep manual calibration as the fallback.
- **Occlusion and shadow masking**: reject tracked points hidden by hands, objects, or projector shadows. Avoid false pinches and lost landmarks.
- **Gesture record and playback**: capture gesture timelines and replay them on recorded frames. Build on the replay bundle format.
- **Additional scenes, scene SDK, and showcase**: add interactive scenes, a documented SDK, and a gallery that demonstrates the scene contract. Keep Draw and Shapes as the baseline.
- **More canned gestures**: extend recognition beyond pinch, open palm, closed fist, and point. Define confidence and false-trigger gates for each gesture.
- **Windows packaging and a web build**: add a Windows bundle and a browser target only after native macOS and Linux behavior is stable. Preserve local-only tracking.
- **Live remote control over a local socket**: expose debug, scene, and calibration controls on a local-only socket. Require explicit opt-in and keep the default off.

Deferred items stay out of v1 until shipped scenes pass calibration and performance gates on both platforms.
