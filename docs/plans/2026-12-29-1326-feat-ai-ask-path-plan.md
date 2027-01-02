---
title: AI Ask Path for Browser Tracking
type: feat
date: 2026-12-29
artifact_contract: ce-unified-plan/v1
product_contract_source: ce-plan-bootstrap
execution: code
---

# AI Ask Path for Browser Tracking - Plan

## Goal Capsule

- **Objective:** Ship the v0.4 AI ask-path: pinch-hold on empty space opens the ask bar, a spoken or typed question captures the live browser camera frame, and the rate-limited backend vision endpoint answers on demand.
- **Authority:** ROADMAP v0.4 "AI ask-path"; public repo rules in `AGENTS.md` (validate input, never call AI from the tracking loop, rate-limit AI calls, tests with feature).
- **Execution profile:** Sequential units U1 through U6: backend contract first, frontend primitives, state, gesture detector, ask UI, then docs.
- **Assumptions:** Captured below in `## Assumptions`; headless pipeline mode, no interactive product questions.
- **Stop conditions:** Backend build/tests fail; frontend type-check/build/tests fail; the vision endpoint accepts unvalidated image input; or the ask flow cannot work end-to-end in browser mode.
- **Who finishes:** The LFG pipeline completes execution, review fixes, browser verification where the environment allows, commit, PR, and merge once checks are green.

---

## Product Contract

### Summary

Dixi already tracks hands in the browser at 30 FPS and renders working Shapes and Draw scenes. Its AI bar exists but only answers generic text queries, and its vision button fails in the default browser tracking mode because the backend captures frames only from the legacy Python vision service. This plan adds the v0.4 ask-path: a deliberate pinch-hold on empty space opens a scene-aware ask bar, voice or keyboard supplies the question, and the frontend sends the current camera frame with the question to the existing rate-limited vision endpoint. The backend validates the supplied image and answers through its existing vision model path.

### Problem Frame

Users interacting with projected scenes have no low-friction way to ask about what the camera sees. The AI input bar is keyboard-only (Space) and its vision action depends on a Python service that is not running in the default browser tracking mode, so vision analysis fails for the main configuration. There is also no shared notion of "empty space": a pinch is already the manipulation gesture for shapes and the drawing gesture in Draw, so an ask trigger must not fire while a pinch belongs to a scene interaction.

### Requirements

#### Ask trigger

- R1. Pinch-holding either hand on empty space in an active scene for 700 ms opens the ask bar. No AI request is made until a question is submitted.
- R2. A pinch that grabs a shape in Shapes or draws in Draw never opens the ask bar. Releasing and pinching again on empty space arms a fresh hold.
- R3. The trigger is suppressed while the launcher is open, calibration is active, the ask bar is already open, or focus is in an editable field.
- R4. Space still opens the ask bar for text-only questions. Escape closes it, stops dictation, and clears pending input. Existing keyboard text queries keep their current behavior.

#### Voice and typed input

- R5. When the ask bar opens from a pinch-hold and the browser supports the Web Speech API, dictation starts automatically. Interim words fill the input, a final transcript submits the question, and a mic button toggles dictation. Unsupported browsers show a typed fallback message and typing still works.
- R6. The ask bar opens from a pinch-hold with a visible prompt that makes both speaking and typing discoverable, and it displays an inline notice for listening, unsupported voice, or speech errors.

#### Scene question flow

- R7. A question submitted from a gesture-opened bar, spoken or typed, captures the current browser camera frame as a downscaled JPEG data URL and sends it with the prompt to the vision endpoint. The response is shown as the latest AI response with the question attached.
- R8. If the camera frame is not ready, the bar shows a clear message and sends no request. Request failures show an inline error notice, restore the draft text, and keep focus in the bar.
- R9. The vision button works in browser mode by sending a freshly captured frame with a default description prompt. In legacy server mode it keeps the no-image behavior.

#### Backend vision endpoint

- R10. `POST /api/ai/vision/analyze` accepts an optional `image` data URL (`jpeg`, `png`, or `webp`; base64; full data URL at most 4,000,000 characters), an optional `prompt` string up to 1,000 characters, and an optional boolean `includeContext`. Invalid shapes return 400 with validation details.
- R11. When a valid image is supplied, the route strips the data-URL prefix and uses the existing image analysis service with the prompt and validated MIME type. It skips the legacy vision-service capture and context lookup. Without an image, the route preserves the existing frame-capture path.
- R12. The endpoint keeps the existing 10-per-minute vision rate limiter, returns 503 when the vision model is unavailable, broadcasts the existing `ai_response` WebSocket message, and returns JSON errors without stack traces. Image payloads are never logged.

#### Verification and documentation

- R13. Backend route/validation tests and frontend unit/component tests cover the new behavior and the failure paths listed in the Implementation Units.
- R14. README, API documentation, and ROADMAP describe the shipped ask-path and the expanded vision request contract truthfully.

### Key Decisions

- The ask bar has one shared open/source state: `askSource` distinguishes `keyboard` from `gesture`, so only gesture-opened questions capture a frame and auto-start dictation.
- Scenes remain the authority on whether a pinch is occupying an object. They publish per-hand occupancy; the ask detector only arms on empty space.
- Browser frames use the existing vision endpoint and model service. No new backend dependency or second AI endpoint is introduced.
- Voice uses the browser Web Speech API and is progressive enhancement. Typing is always available; no audio is uploaded to the backend.

### Scope Boundaries

- **In scope:** ask trigger, voice/typing UI, browser frame capture, backend image validation and routing, vision button browser fix, tests, docs.
- **Deferred to follow-up work:** auto-calibration, occlusion handling, gesture recording/playback, WebSocket input validation, the placeholder gesture replay endpoint, legacy emoji cleanup in the AI bar, second-hand simultaneous asks, server-side speech transcription, and camera frame annotations or visual grounding markers.
- **Outside this product's identity:** cloud-hosted vision services, account systems, persistent conversation storage, and always-on scene commentary (auto-analysis remains off by default).

---

## Assumptions

- The ask path applies only to the active scene (menu closed, calibration inactive); the launcher and calibration flows own their own gestures.
- Either hand may open the ask bar. A hand pinching on a shape or drawing is occupied; the other hand pinching on empty space may still ask.
- A 700 ms hold with movement tolerance of 0.06 normalized tracking units (positions in `[-1, 1]`, about 3% of the viewport width; 0.12 would be 6%) is a deliberate hold, distinct from a pinch drag.
- Browser tracking mode captures the frame client-side from the tracker video element. Legacy server mode continues to rely on the Python vision service for frame capture.
- Chrome, Edge, and Safari expose a Web Speech implementation; Firefox without it receives the typed fallback.
- The 4,000,000-character full image data URL cap fits comfortably inside the backend's existing 10 MB JSON limit while covering a 640 px JPEG with a large margin.
- The public repo stays free of credentials and internal references; no new environment variables are required.

---

## Planning Contract

### Key Technical Decisions

- KTD1. **Per-hand scene occupancy contract.** A small interaction store holds `left` and `right` pinch occupancy. Shapes publishes occupancy when a hand holds a grabbed shape; Draw publishes occupancy while a hand is pinching to draw. Scenes update it during their existing tracking handler, and clear it on hand release, hand loss, scene change, and unmount. Claims are kept per scene, because scenes can be mounted together (the server-mode 3D scene sits under Shapes or Draw): a hand stays occupied while any scene claims it, and a scene releases only its own claim. The 3D scene claims the hand whose pinch drags a selected object. The hold detector consults it at pinch start and at every evaluation; once occupied during a pinch, that pinch stays suppressed until release.
- KTD2. **Pure hold detector with a thin timer hook.** A framework-free detector models each hand as idle, holding on empty space, or suppressed/fired using gesture, position, time, and occupancy. A hook wires it to the tracking store and schedules one timer for the remaining hold time so the trigger does not depend on a tracking frame landing at exactly 700 ms. Release, drift beyond tolerance, and occupancy suppress the current pinch. While the menu is open, calibration is active, ask is already open, or focus is editable, the hook suppresses active pinches without resetting them, so a pinch held across a blocked state stays suppressed until release. Unmount clears timers and resets the detector.
- KTD3. **Capture at submit only.** Frame capture is a standalone helper that accepts the tracker video element, checks readiness and dimensions, scales to at most 640 px wide, encodes JPEG at quality 0.8, and returns null on any failure. It runs only when submitting a question or pressing the vision button, never inside a tracking update or animation loop.
- KTD4. **Typed Web Speech adapter.** A small speech module declares only the recognition surface it uses, feature-detects `SpeechRecognition` or `webkitSpeechRecognition`, maps common errors to human-readable messages, and returns a session handle for stop/toggle. It always returns null when unsupported so callers fall back to typing.
- KTD5. **Validate at the route boundary and branch once.** Express-validator middleware validates type, allowlisted image MIME, base64 characters, the full data-URL length cap, and prompt length before the handler runs. The handler has one branch: valid image means analyze the supplied base64, prompt, and MIME type through the existing image analysis service; no image means the existing capture path. The vision rate limiter stays mounted on the route.
- KTD6. **Store owns the request lifecycle.** The AI store gains a scene-question action that sets processing, calls the API service with prompt and optional image, records either a vision response or a friendly error response, clears processing, and returns success or failure. The component decides whether to keep or restore the draft and never surfaces stack traces or raw server details.
- KTD7. **No new dependencies.** Use React, Zustand, axios, express-validator, and browser APIs already present. Canvas capture and speech detection are implemented in-repo with tests.

### High-Level Technical Design

The ask path spans the tracking loop, scene occupancy, ask state, input UI, capture helper, API client, and backend vision route. Only the submit edge touches the AI service.

```mermaid
flowchart TB
  Tracking[Tracking store at 30 FPS] --> Scenes[Active scene updates pinch occupancy]
  Tracking --> Detector[Pinch-hold detector hook]
  Occupancy[Interaction occupancy store] --> Detector
  AppState[App ask state] --> Detector
  Detector -->|700 ms empty-space hold| AppState
  AppState --> Bar[AI input bar]
  Bar --> Speech[Web Speech adapter]
  Bar --> Capture[Frame capture helper]
  Capture --> Video[Tracker video element]
  Bar --> Api[API service analyzeVision prompt + image]
  Api --> Route[Backend vision route with validator and limiter]
  Route -->|image present| AnalyzeImage[Image analysis service]
  Route -->|no image| CapturePath[Legacy capture path]
  AnalyzeImage --> Model[Gemini or Ollama vision model]
  CapturePath --> Model
  Model --> Store[AI store latest response]
  Store --> Bar
  Route --> WS[Existing ai_response broadcast]
```

```mermaid
sequenceDiagram
  participant T as Tracking store
  participant S as Scene
  participant H as Hold detector
  participant A as App ask state
  participant B as AI input bar
  participant C as Capture helper
  participant R as Backend vision route
  participant M as Vision model

  T->>S: hand frame
  S->>S: update occupancy for pinching hand
  T->>H: hand frame
  H->>H: timer elapses and occupancy is empty
  H->>A: open ask with gesture source
  A->>B: render ask bar
  B->>B: start dictation if supported
  B->>B: final transcript or typed Enter
  B->>C: capture tracker video frame
  C-->>B: JPEG data URL or null
  B->>R: POST prompt and image
  R->>R: validate, rate limit, check model
  R->>M: analyze supplied frame
  M-->>R: text response
  R-->>B: response plus metadata
  B->>B: show response, clear processing
```

Per-hand hold states:

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Holding: pinch starts on empty space
  Idle --> Suppressed: pinch starts while occupied
  Holding --> Suppressed: occupancy becomes true or drift exceeds tolerance
  Holding --> Fired: 700 ms elapsed on empty space
  Holding --> Idle: pinch released or hand lost
  Suppressed --> Idle: pinch released or hand lost
  Fired --> Idle: pinch released or hand lost
  Idle --> Suppressed: pinch already held while menu, calibration, bar, editable focus, or stopped tracking blocks it
  Holding --> Suppressed: menu, calibration, bar, editable focus, or stopped tracking blocks it
```

Mode and source behavior:

| Surface | Keyboard source | Gesture source | Vision button |
|---|---|---|---|
| Browser tracking mode | Text query via existing inference endpoint | Captures tracker frame, asks vision endpoint with prompt | Captures tracker frame, asks vision endpoint with default prompt |
| Legacy server mode | Text query via existing inference endpoint | No tracker video; asks vision endpoint without image so backend captures frame | Asks vision endpoint without image |

---

## Implementation Units

### U1. Backend vision request validation and image branch

- **Goal:** Let the vision endpoint accept a validated browser frame and answer from it while preserving the existing no-image behavior and rate limiting.
- **Files:** `packages/backend/src/middleware/validation.ts`, `packages/backend/src/routes/ai.ts`, `packages/backend/src/routes/__tests__/ai.vision.test.ts` (new).
- **Patterns:** Follow the existing express-validator arrays and `validate` middleware in `validation.ts`; follow the router style in `routes/ai.ts`; assemble the test app the way `projection.mapping.test.ts` mounts a router with supertest and mocks the WebSocket service registry.
- **Approach:** Add a vision analysis validator requiring an optional strict data-URL pattern of `jpeg`, `png`, or `webp`, a full data-URL length cap of 4,000,000 characters (including the prefix), an optional trimmed prompt of 1 to 1,000 characters, and an optional boolean `includeContext`. Reject arrays, objects, and unrecognized image MIME types. In the route handler, read the validated fields; when an image is present, strip the data-URL prefix and call the existing public image analysis method with that base64, prompt, and validated MIME type, skipping the legacy service context fetches. When no image is present, keep the current `analyzeCurrentFrame` flow and context handling unchanged. Preserve the `visionLimiter` middleware, availability check, response shape, WebSocket broadcast, and generic JSON error handling. Do not log image data.
- **Test Scenarios:**
  - Valid JPEG data URL and prompt: returns 200, calls image analysis once with the exact base64 payload, prompt, and validated MIME type, and does not call the frame-capture path or legacy HTTP service.
  - Valid prompt with no image: calls the frame-capture analysis path with the provided prompt and preserves context behavior.
  - Optional `includeContext` omitted or boolean: accepted; non-boolean, array, or object: 400 with validation details and no analysis call.
  - Malformed image values (plain text, missing base64 marker, unsupported MIME such as SVG, invalid base64 characters, full data URL over 4,000,000 characters): 400 and no analysis call.
  - Prompt empty, whitespace only, non-string, or over 1,000 characters: 400 and no analysis call.
  - Vision model unavailable: 503 and neither analysis method called.
  - Image analysis rejects: 500 JSON error; response contains no stack trace and never logs the image string.
  - WebSocket service available: broadcasts an `ai_response` message with the model response on success; null service does not fail the request.
- **Verification:** Backend build passes; the new route test file passes; the existing backend suite remains green.

### U2. Frame capture and speech adapters

- **Goal:** Provide deterministic browser capabilities for capturing the tracker frame and dictating a question, with null-safe fallbacks.
- **Files:** `packages/frontend/src/vision/captureFrame.ts` (new), `packages/frontend/src/services/speech.ts` (new), `packages/frontend/src/vision/__tests__/captureFrame.test.ts` (new), `packages/frontend/src/services/__tests__/speech.test.ts` (new).
- **Patterns:** Keep helpers framework-free; declare minimal TypeScript interfaces instead of `any`; stub browser canvas and SpeechRecognition globals in tests using the existing Vitest jsdom setup.
- **Approach:** Capture helper accepts the tracker video element (typed as the browser video element or null), returns null when the element is missing, not ready, or has zero dimensions, scales proportionally to a 640 px maximum width, draws into an offscreen-created canvas, encodes JPEG at 0.8, and returns null on any exception or empty result. Speech adapter feature-detects the constructor on the window, configures single-utterance recognition with interim results and browser language, forwards interim and final transcript text, maps permission, no-speech, network, and unsupported errors to concise human-readable messages, calls an end callback on session end, and exposes stop. It returns null when unsupported.
- **Test Scenarios:**
  - Capture with null video, readyState below 2, or zero dimensions: returns null and never calls canvas encoding.
  - Capture of a 1280x720 ready video: draws scaled 640x360 region and returns the canvas JPEG data URL; portrait 720x1280 scales to 640x1138; a video narrower than 640 is not upscaled.
  - Capture when canvas context, draw, or encoding throws: returns null.
  - Speech unsupported: feature detection returns false and the start helper returns null.
  - Speech supported: start configures interim results and language, an interim event calls the interim callback, a final event calls the transcript callback with trimmed text, and stop delegates to recognition stop.
  - Speech error events: permission, no-speech, and network map to distinct non-empty messages; end event invokes the end callback exactly once.
- **Verification:** Targeted frontend tests pass; type-check passes.

### U3. Ask state, occupancy store, and scene-question data flow

- **Goal:** Give the app a single source of truth for ask visibility/source, per-hand occupancy, and the scene-question API call with response and error handling.
- **Files:** `packages/frontend/src/app/appStore.ts`, `packages/frontend/src/store/interactionStore.ts` (new), `packages/frontend/src/store/aiStore.ts`, `packages/frontend/src/services/api.ts`, `packages/frontend/src/store/__tests__/askState.test.ts` (new), `packages/frontend/src/store/__tests__/aiStore.askScene.test.ts` (new).
- **Patterns:** Follow existing Zustand create patterns; keep API methods on the singleton service; test stores by resetting state before each test and mocking the API service module.
- **Approach:** Extend the app store with `askOpen`, `askSource` (`keyboard` or `gesture`, null when closed), open, and close actions; opening replaces source, closing resets to null. Add an interaction store with `pinchOccupied` per hand and an update action plus reset. Extend the API service vision method to accept an optional second image argument and send it only when present, keeping the 60-second timeout. Add an AI store scene-question action that sets processing, calls the vision endpoint with prompt and optional image, records a vision response with the prompt on success, or records a concise error response on failure using only the server's top-level error string when safe and a generic connection message otherwise; it always clears processing and returns a boolean.
- **Test Scenarios:**
  - App store: open with keyboard sets open/source; reopening with gesture updates source; close resets open false and source null.
  - Occupancy store: setting left true leaves right false; clearing one hand preserves the other; reset clears both.
  - API service: analyzeVision with prompt only posts prompt without an image field; with image posts prompt and image; timeout remains 60 seconds.
  - AI store scene question success: processing is true during the call, latest response has the prompt, returned text, metadata, and vision type, processing clears, and the action resolves true.
  - AI store scene question failure: processing clears, latest response carries a user-facing error without stack trace, action resolves false; a server error string is included but raw details are not.
  - Empty or whitespace prompt: action sends nothing, resolves false, and leaves processing false.
- **Verification:** Targeted store/API tests pass; existing frontend tests pass.

### U4. Pinch-hold detector, hook, and scene occupancy wiring

- **Goal:** Open the ask bar only for a deliberate pinch-hold on empty space, with suppression for scene interactions and blocking UI states.
- **Files:** `packages/frontend/src/vision/askPath.ts` (new), `packages/frontend/src/hooks/usePinchHoldAsk.ts` (new), `packages/frontend/src/components/GestureShapes.tsx`, `packages/frontend/src/scenes/DrawScene.tsx`, `packages/frontend/src/vision/__tests__/askPath.test.ts` (new), `packages/frontend/src/hooks/__tests__/usePinchHoldAsk.test.tsx` (new).
- **Patterns:** Keep detection pure and clock-injected for tests; use the existing tracking store `HandData` shape (`detected`, `gesture`, `position.x/y`); update occupancy inside the scenes' existing tracking effects, not in new polling loops.
- **Approach:** Implement a per-hand state machine with a 700 ms hold threshold and 0.06 drift tolerance in normalized tracking coordinates (`[-1, 1]`, about 3% of the viewport width). A pinch starts holding only when not occupied; occupancy or drift at any later evaluation suppresses the rest of that pinch; firing happens once and stays fired until release. The hook subscribes to tracking frames and ask/menu/calibration state, schedules one timeout per active hold to evaluate at the 700 ms mark against the latest hand snapshot and occupancy, and calls open with gesture source only when all guards allow it. When the bar opens, the menu opens, calibration starts, or focus becomes editable, the hook suppresses active pinches without resetting them so a held pinch cannot re-arm after the block clears; release resets that hand, and unmount clears all timers. Shapes publishes per-hand occupancy when that hand is holding a grabbed shape; Draw publishes occupancy while a hand is pinching to draw; both clear occupancy on release, hand loss, and unmount.
- **Test Scenarios:**
  - Empty-space pinch held for 699 ms: no trigger; at 700 ms exactly one trigger for that hand; holding longer stays fired and does not retrigger.
  - Pinch released before 700 ms then re-pinched: timer restarts and triggers at 700 ms from the new pinch.
  - Pinch starts while occupied: no trigger regardless of duration; releasing and pinching empty space triggers normally.
  - Pinch starts on empty space, occupancy becomes true before 700 ms: suppressed for the rest of that pinch even if occupancy clears while still pinching.
  - Drift beyond 0.06 tracking units before 700 ms: suppressed for that pinch; drift below tolerance still triggers.
  - Hand disappears mid-hold: no trigger.
  - Hook with menu open, calibration active, bar already open, or an input focused: opening with gesture source is never called.
  - Hook with tracking updates and fake timers: a valid empty-space hold triggers open with gesture source once.
  - Shapes pinch on a shape and Draw pinch mark their hand occupied during tracking; releasing clears occupancy; unmount resets both hands.
- **Verification:** New detector, hook, and scene tests pass; existing GestureShapes tests remain green; tracking loop adds no blocking work or AI calls.

### U5. Ask bar UI with voice, typing, capture, and error states

- **Goal:** Make the ask bar usable end-to-end from gesture open or keyboard, with clear voice, capture, and error feedback and a fixed browser-mode vision button.
- **Files:** `packages/frontend/src/components/HUD/AIInputBar.tsx`, `packages/frontend/src/components/HUD/AIInputBar.css`, `packages/frontend/src/components/HUD/__tests__/AIInputBar.test.tsx` (new).
- **Patterns:** Use the shared app store instead of local visibility state; use the existing AI store, tracking store, browser tracking source video element, and API service; render the existing response area for errors; keep new copy plain and concise without emojis.
- **Approach:** Mount the pinch-hold hook, derive visibility and source from the app store, and keep the Space and Escape handlers but route them through open/close. On gesture open, start dictation when supported; on final transcript, place text in the input and submit it; show an inline notice when unsupported or on speech error. Provide a mic toggle button only when speech is supported, and stop any session on close or unmount. Submitting from a gesture source or activating the vision button builds the scene request: in browser mode capture the tracker frame, show a clear camera-not-ready notice and send nothing when capture returns null, otherwise call the scene-question action; in server mode call it without an image. On failure restore the submitted draft, show the error notice, and refocus the input; on success clear the draft and show the response. Space-opened text submissions keep calling the existing text workflow.
- **Test Scenarios:**
  - Space opens the bar with keyboard source; typing and Enter calls the existing text query action and does not call the vision endpoint.
  - Gesture source with supported speech auto-starts dictation; interim text appears in the input; final transcript triggers vision analysis with prompt and captured frame in browser mode.
  - Gesture source with unsupported speech shows the typed fallback hint, keeps typing usable, and does not render a mic button.
  - Gesture source with speech error shows the mapped message and still allows typed submission.
  - Browser mode submit when frame capture returns null: shows camera-not-ready notice, calls no API method, keeps the bar open.
  - Browser mode successful submit: calls scene-question action with trimmed prompt and frame, renders response and clears input; failure restores draft, shows error notice, and focuses the input.
  - Vision button in browser mode captures frame and asks with the default prompt; in server mode calls the scene-question action without an image.
  - Escape closes the bar, stops active dictation, and clears the input and notice.
  - Mic button toggles start and stop and reflects listening state.
- **Verification:** Component tests pass; type-check and production build pass; no AI call occurs on open or while waiting for a hold.

### U6. Documentation and roadmap alignment

- **Goal:** Document the expanded vision request contract and mark the ask-path item shipped without overstating remaining v0.4 work.
- **Files:** `README.md`, `docs/API.md`, `ROADMAP.md`.
- **Patterns:** Match existing README feature bullets, API endpoint section formatting, and roadmap structure; describe only behavior implemented in U1 through U5.
- **Approach:** Add an API section for the vision analyze endpoint covering request fields, image format and length limit, browser-frame versus legacy capture behavior, rate limit, and error statuses. Add a short README feature note for pinch-hold ask with typed or spoken questions. Update the v0.4 roadmap entry to mark the AI ask-path delivered while leaving auto-calibration, occlusion handling, and gesture recording/playback pending.
- **Test Scenarios:** Test expectation: none -- documentation only.
- **Verification:** Documentation matches the implemented request fields and defaults; roadmap does not claim deferred items are done.

---

## Verification Contract

| Check | Command | Applies to | Done signal |
|---|---|---|---|
| Backend type-check build | `cd packages/backend && npm run build` | U1 | Exit 0, no TypeScript errors |
| Backend full tests | `cd packages/backend && npm test -- --runInBand` | U1 | All suites pass, including new vision route tests |
| Frontend type-check and build | `cd packages/frontend && npm run build:check` | U2-U5 | Exit 0 with no type errors; existing Vite warnings only |
| Frontend full tests | `cd packages/frontend && npx vitest run` | U2-U5 | All suites pass, including capture, speech, store, detector, hook, scene, and bar tests |
| Frontend lint | `cd packages/frontend && npm run lint` | U2-U5 | Known blocker: the repository has no ESLint configuration, so this command cannot run. Once one exists: exit 0 with zero warnings on changed files; pre-existing violations reported separately |
| Browser smoke | Run app locally and drive the ask bar in a browser or headless Playwright | U4-U5 | App loads without new console errors; Space opens keyboard ask; gesture-sourced open shows hint and typed fallback when speech is unavailable; browser-mode submit without camera shows the clear notice; with a stubbed vision POST it sends a JPEG data URL and renders the response; Escape closes and stops listening |
| Security and rate-limit review | Route tests plus code review | U1-U5 | Invalid or oversized images rejected; no image content logged; vision limiter unchanged; no AI calls in tracking updates or timers before submit |

---

## Definition of Done

- All requirements R1 through R14 are implemented and traced to passing tests or documentation.
- Backend vision tests cover valid browser frames, prompt-only requests, validation failures, unavailable model, error handling, and WebSocket broadcast.
- Frontend tests cover capture, speech, ask state, occupancy, hold detection and suppression, hook guards, ask bar submit/error/voice/vision flows, and existing text query behavior.
- Backend build, backend tests, frontend type-check/build, and frontend tests pass. Known blocker: lint cannot run because the repository has no ESLint configuration; adding one is outside this work, and any lint backlog is named once it can run.
- Browser-mode vision request works end-to-end at the API boundary, and legacy server-mode path is preserved by tests.
- README, API docs, and ROADMAP reflect only shipped behavior.
- No new dependencies, no `any` without a guard, no placeholders, no secrets, and no changes outside the Dixi repository.
