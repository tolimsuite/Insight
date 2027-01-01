# Recording and Vision Rules

These rules apply to live-room recording, frame sampling, person and face detection, and
streamer recognition.

## Recording

- Monitor every configured room for live/offline status. The first confirmed live transition
  starts recording immediately; do not wait for a manual command or a schedule.
- Record every live session continuously for as long as the room is live. Cover all 24 hours;
  there must be no schedule gap that leaves a live session unrecorded.
- Use the safe `ffmpeg-next` wrapper with embedded, statically built FFmpeg libraries;
  do not call an `ffmpeg` executable and do not write raw FFmpeg FFI.
- Split output into configurable-length segments. Record the live session, segment paths,
  start/end times, size, status and failures.
- If the recorder fails or the process restarts while the room is still live, record the
  failure and resume recording; never silently skip a live period.
- Recording settings (object-storage bucket/prefix, segment length, retention) are
  configuration. The recorder writes to a local temp/spool directory; finalized segments are
  uploaded to object storage through the storage adapter. Apply retention only to finalized
  recordings, never to an active file.

## Vision

- Use the approved Rust ONNX path for offline video analysis: `ort` 2.0.0-rc.15 (pinned)
  with `image` 0.25.10, `imageproc` 0.27.0 and `ndarray` 0.17.2. Do not add a Python sidecar.
- Realtime host presence uses the built-in `ort` ONNX Runtime environment with the official
  OpenCV Zoo YuNet 2023mar detector `face_detection_yunet_2023mar.onnx` bundled under
  `crates/insight-communal/assets/` with its MIT license and a pinned SHA-256 test. No
  system OpenCV or pkg-config dependency is required.
- Offline person detection uses a YOLO-family ONNX model (COCO person class or a fine-tuned host
  model). Offline face detection uses an SCRFD-family ONNX model; face identity uses an
  ArcFace/AdaFace-family embedding model compared with the room host's reference embedding at
  a configurable threshold.
- Offline video analysis uses person detections plus matches against that room's enrolled host
  face as host-presence evidence; arbitrary faces or person counts are not host-presence
  confirmation in that offline path. Real-time presence is the separate, face-box-only path
  below.
- Backfill retries only segments whose latest analysis failed (plus never-analyzed segments)
  and never replaces old runs; time-range summaries must count `hostPresent*` only from the
  latest completed analysis with at least one match to that room's host face. A failed or
  running analysis is not host-present evidence.
- Real-time host presence is face-box-only via bundled YuNet through the built-in ONNX
  Runtime `YuNetFaceDetector`. Take the largest confidence-qualified face box as the primary host face;
  do not load or compare the host-face reference, compute embeddings, or require host-face
  enrollment or any user-supplied model config/hash. Consecutive face-detected samples confirm
  `host_present`; consecutive samples with no face box confirm `host_absent`.
  Sampler/inference errors set `last_error` and do not count as absence or emit alerts. A
  live-session end is confirmed absence (ended alert only if present); process shutdown or
  leader loss stops tasks without emitting `host_live_ended`. Webhooks carry only ids,
  timestamps, reason, and aggregate counts. The latest normalized boxes are stored in
  `insight_host_live_state.last_face_boxes` (migration 0.8.0) and returned as `faceBoxes` for
  the visual overlay; they are display-only, never identity evidence.
- Sampling interval and confirmation counts are configuration; do not hard-code them and do not
  run inference on every frame by default. The bundled YuNet model, confidence threshold, and
  built-in ONNX Runtime YuNet adapter live in the realtime detector adapter.
- Run inference on dedicated blocking threads or `spawn_blocking`; never block the Tokio async
  worker pool. Bound the frame queue and drop stale frames when inference falls behind.
- Persist detection results with session id, timestamp, box/confidence, model name and model
  version. Do not store raw face crops unless the product requirement justifies it.
- Face embeddings and crops are sensitive biometric data. Do not log them or expose them without
  an approved need; restrict access and apply a retention policy.
- Pin every model artifact by name, version and hash; verify its license before use. Do not
  download executable model artifacts from untrusted or runtime-supplied URLs.
