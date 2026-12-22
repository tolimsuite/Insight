# Recording and Vision Rules

These rules apply to live-room recording, frame sampling, person and face detection, and
streamer recognition.

## Recording

- Monitor every configured room for live/offline status. The first confirmed live transition
  starts recording immediately; do not wait for a manual command or a schedule.
- Record every live session continuously for as long as the room is live. Cover all 24 hours;
  there must be no schedule gap that leaves a live session unrecorded.
- Use FFmpeg as an external subprocess through `tokio::process`; do not link FFmpeg via FFI.
- Split output into configurable-length segments. Record the live session, segment paths,
  start/end times, size, status and failures.
- If the recorder fails or the process restarts while the room is still live, record the
  failure and resume recording; never silently skip a live period.
- Recording settings (object-storage bucket/prefix, segment length, retention) are
  configuration. FFmpeg writes to a local temp/spool directory; finalized segments are
  uploaded to object storage through the storage adapter. Apply retention only to finalized
  recordings, never to an active file.

## Vision

- Use the approved Rust ONNX path: `ort` 2.0.0-rc.15 (pinned) with `image` 0.25.10,
  `imageproc` 0.27.0 and `ndarray` 0.17.2. Do not add a Python sidecar or C++ OpenCV bindings
  without a recorded decision.
- Person detection uses a YOLO-family ONNX model (COCO person class or a fine-tuned host model).
- Face detection uses an SCRFD-family ONNX model. Face identity uses an ArcFace/AdaFace-family
  embedding model compared with the room host's reference embedding at a configurable threshold.
- Sampling rate, confidence thresholds and similarity thresholds are configuration; do not
  hard-code them and do not run inference on every frame by default.
- Run inference on dedicated blocking threads or `spawn_blocking`; never block the Tokio async
  worker pool. Bound the frame queue and drop stale frames when inference falls behind.
- Persist detection results with session id, timestamp, box/confidence, model name and model
  version. Do not store raw face crops unless the product requirement justifies it.
- Face embeddings and crops are sensitive biometric data. Do not log them or expose them without
  an approved need; restrict access and apply a retention policy.
- Pin every model artifact by name, version and hash; verify its license before use. Do not
  download executable model artifacts from untrusted or runtime-supplied URLs.
