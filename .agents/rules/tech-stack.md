# Technology Stack Rules

These are the approved technology choices for Insight. Update this file and `AGENTS.md` before
code depends on a new or replacement choice. Versions were checked against crates.io on
2026-12-22.

## Language and build

- Rust edition 2024, MSRV 1.95, workspace version 0.1.0. These values live once in the root
  `Cargo.toml` (`[workspace.package]`) and are inherited by member crates.
- Stable toolchain via `rust-toolchain.toml`; rustfmt and clippy are required.
- Declare external dependencies once in `[workspace.dependencies]`; member crates use
  `dep.workspace = true`.
- Add a dependency to a crate only when that crate uses it. Remove the temporary
  `unused_dependencies` allow once real code uses the declared skeleton dependencies.

## Runtime, HTTP and scheduling

- Async runtime: Tokio 1.55.0.
- HTTP and WebSocket server: Axum 0.8.9, using Axum's WebSocket support for WebSocket endpoints.
- HTTP middleware: tower-http 0.7.1 for tracing, request IDs, CORS and response compression.
- Outbound HTTP: reqwest 0.13.5 with rustls, cookies and JSON support; do not use native-tls.
- Outbound WebSocket: tokio-tungstenite 0.30.0 with futures-util 0.3.34 for platform streams
  such as danmaku. The Douyin adapter implements native MD5/RC4 handshake signing with md-5
  0.11.0 and gzip payload decoding with flate2 1.1.11. Because sqlx and reqwest enable both
  rustls providers, the danmaku connector installs the aws-lc-rs process provider once (rustls
  0.23.49) before opening its WebSocket.
- Platform support: Douyin only in v0. Keep platform-specific requests, signatures and parsing in
  a Douyin adapter under `insight-communal`; do not add other platforms without a recorded
  decision.
- Scheduling: Tokio time plus JoinSet and CancellationToken, in `insight-scheduler`. Each
  monitored room has its own configurable polling interval. Do not add a cron scheduler.
  When `redis.url` is configured, monitoring scheduler instances compete for a renewable
  Redis leader lease (`SET NX PX` plus token-checked Lua renew/release); only the leader runs
  room polling, startup pending-segment recovery, and active recording/danmaku tasks. Losing the
  lease cancels and awaits those tasks before releasing the token. Without Redis the scheduler
  stays a single-process loop in `insight-apps`.
- Platform rate limiting: governor 0.10.4. Apply a separate limiter per platform and keep
  concurrency bounded with a Tokio Semaphore. Cancellation uses tokio-util 0.7.20.
- Recording: run FFmpeg as an external subprocess through `tokio::process`; do not embed FFmpeg
  via FFI. Start recording as soon as a monitored room goes live and record continuously for the
  whole live session (24/7 coverage). Split output into configurable-length segments, write to a
  local temp directory, upload finalized segments to object storage, and keep metadata in
  PostgreSQL. Segment SHA-256 hashes use sha2 0.11.3. Storage is selected by `storage.provider`:
  filesystem (default), Alibaba OSS (`services-oss`), Tencent COS (`services-cos`), or an
  S3-compatible endpoint such as Qiniu Kodo (`services-s3`). Remote providers use only configured
  endpoint/region/credentials; OpenDAL default credential loading is disabled, request signing
  uses the `reqsign-rustcrypto` provider, and the reqwest transport and Tokio executor are
  installed explicitly before building operators. Segment files
  stay in the spool until upload succeeds so they can be retried; metadata records failures
  and restart recovery interrupts stale running runs. Startup rescans pending/failed segment
  rows, retries their deterministic spool paths with bounded attempts and exponential backoff,
  and leaves still-failing files in place. The admin retry endpoint reuses that retry helper.
  Recording run/segment listings, single-range MPEG-TS playback via the storage reader, and
  room/session-filtered danmaku history are admin read APIs.
- Reliable delivery: marking a segment `Ready` inserts one `insight.recording.segment_ready`
  envelope into `insight_outbox` in the same PostgreSQL transaction. The standalone
  `insight-worker` claims due rows with `FOR UPDATE SKIP LOCKED`, publishes to the durable topic
  exchange `insight.events` with mandatory publisher confirms, and marks rows published only
  after confirmation. Its analytics queue (`insight.worker.analytics`) uses manual ack and
  bounded prefetch. Handler failures retry through a durable per-message-TTL retry queue with
  exponential backoff capped by worker settings; invalid or exhausted messages go to
  `insight.worker.analytics.dead` via a dead-letter exchange. `insight_consumer_inbox` claims
  by `(consumer_name, message_id)` make handler execution idempotent; an unexpired unfinished
  claim is deferred for a delayed recheck without consuming retry budget instead of being treated
  as a completed duplicate. Analytics-disabled workers
  acknowledge segment events without claiming or doing work.

## API surface

- The fixed business API prefix is `/apis/insight.tolim.cn/v1`. Every HTTP and WebSocket
  business route is mounted under it, for example `/apis/insight.tolim.cn/v1/rooms`.
- Define the prefix once as a shared constant; do not repeat the literal in handlers.
- Do not expose an unprefixed business alias. Health checks, metrics and API docs may stay
  outside the prefix with an explicit allowlist.
- The prefix is independent of the workspace package version.

## OpenAPI contract

- Generation: utoipa 6.0.0 and utoipa-axum 0.3.0 from Rust DTOs, route metadata and handlers.
- A dedicated `crates/insight-api-docs` crate owns generation and validation; it is the Rust
  equivalent of BrainID's `api-docs` module and contains no business logic.
- The committed contract is `api-docs/openapi/v3_0/apis_api_<version>.json` at OpenAPI 3.0.1,
  with `info.title = Insight` and every path under the fixed API prefix.
- Validation: openapi-spec-validator-rs 0.2.4; regenerate in tests and fail on drift from the
  committed file. Do not hand-edit the generated JSON. See `.agents/rules/api-docs.md`.
- utoipa 6 serializes OpenAPI 3.1.0 and nullable type arrays. `insight-api-docs` normalizes
  those arrays to OpenAPI 3.0 `nullable: true` and writes the contract as 3.0.1 before
  validation; keep that conversion in the docs crate.

## Video analytics

- Inference: `ort` 2.0.0-rc.15 (pinned, ONNX Runtime). Do not add a Python sidecar or OpenCV
  C++ bindings without a recorded decision.
- Image decode and preprocessing: image 0.25.10, imageproc 0.27.0, ndarray 0.17.2.
- Person detection: YOLO-family ONNX model. Face detection: SCRFD-family ONNX model. Face
  recognition: ArcFace/AdaFace-family embedding compared with the host reference embedding.
- Sampling rate and thresholds are configuration. Run inference on blocking threads, never on
  the Tokio worker pool.
- Model artifacts are pinned by name, version and hash and license-checked. See
  `.agents/rules/vision.md` for the recording and biometric-data rules.
- First offline analytics slice: opt-in and admin-triggered for ready stored segments only.
  FFmpeg samples at a configured interval up to a configured frame cap. The adapter targets
  YOLOX-nano (416 square, class-0 person), SCRFD-2.5g-bnkps (640, score/bbox/kps outputs),
  and MobileFaceNet (112, `img1`/`img2` inputs, 128-d output). Face alignment uses the five
  SCRFD landmarks. `image` 0.25.10 is used directly for decoding/resizing; `imageproc`
  0.27.0 and `ndarray` 0.17.2 remain approved for later preprocessing. Model files are local
  config entries hash-verified at startup, never fetched at runtime or committed to the repo.
  Runs and detections live in the 0.4.0 tables; embeddings are stored only for the host
  reference and are never returned by APIs or logs.

## Data and migrations

- Database: PostgreSQL.
- Queries and pooling: SQLx 0.9.1 with the Tokio runtime, rustls, PostgreSQL and compile-time
  checked query support. Do not add an ORM (no SeaORM or Diesel).
- Schema source: Liquibase XML changelogs in `migrations/`.
  - Master: `migrations/insight-changelog-master.xml`.
  - Versioned files: `<version>-changelog.xml`, included from the master.
  - Runtime: Liquibase CLI (Docker or local Java), outside the Rust process.
  - Do not use `sqlx::migrate!` or SQLx's migrate feature; do not add a second migration tool.
  - Liquibase metadata tables: `insight_changelog_table` and `insight_changelog_lock_table`.
  - Table prefix: `insight_`.
  - Migration 0.2.0 adds `insight_recording_run`, `insight_recording_segment` and
    `insight_danmaku_message`; run records are keyed by the live session and segment rows carry
    object key, checksum, status and upload attempts. Migration 0.3.0 adds indexes for
    pending/failed segment recovery scans and session-filtered danmaku history. Migration
    0.4.0 adds `insight_analysis_run`, `insight_analysis_detection` (session id, timestamp,
    normalized box, confidence, model name/version, optional host similarity/match) and
    `insight_host_face_profile` (per-room reference embedding bytes, model identity, image
    hash and update time). Migration 0.5.0 adds `insight_outbox` (unique `message_id` and
    `dedup_key`, payload/envelope, attempts, claim lease and publish state) and
    `insight_consumer_inbox` (composite `(consumer_name, message_id)` primary key with
    claimed/completed timestamps).

## Supporting infrastructure

- Redis: `redis` 1.8.5 with Tokio support (`tokio-comp`, `connection-manager`, `script`) for
  caches, counters, short-lived locks and live-state pub/sub. `RedisLeaderLease` stores one
  random owner token with `SET key token NX PX ttl`; renew/release use Lua scripts that compare
  the token, and the scheduler renews periodically before the TTL. Redis is not durable storage
  and not a message broker. See `.agents/rules/redis.md`.
- Message queue: RabbitMQ (AMQP 0-9-1) with lapin 4.13.0. Durable topic exchange
  `insight.events`, queue `insight.worker.analytics`, retry exchange/queue `insight.retry` /
  `insight.worker.analytics.retry`, and dead exchange/queue `insight.dead` /
  `insight.worker.analytics.dead` are declared together. Publishing is mandatory and waits for
  publisher confirms; consumers use manual acknowledgements and bounded prefetch. Events come
  from the transactional outbox; the worker claims due rows with `SKIP LOCKED` and reschedules
  failures with capped exponential backoff. See `.agents/rules/messaging.md`.
- Object storage: Apache OpenDAL 0.60.0 (`services-fs`, `services-oss`, `services-cos`,
  `services-s3`, `reqsign-rustcrypto`, reqwest HTTP transport, Tokio executor) for recording
  segments and large blobs. Approved providers: Alibaba Cloud OSS, Tencent Cloud COS, and Qiniu
  Cloud Kodo through its S3-compatible endpoint; filesystem is the default and MinIO or another
  S3-compatible endpoint is used for local verification. `storage.provider` selects the operator
  and remote settings supply endpoint, region (S3/Kodo) and credentials; never log credentials.
  Metadata stays in PostgreSQL. See `.agents/rules/object-storage.md`.

## Authentication and authorization

- Both the user side and the admin console sign in through BrainID OIDC using the
  `openidconnect` 4.1.0 crate and Authorization Code flow with PKCE. Its bundled reqwest 0.12
  client is used for OIDC discovery and token requests; the Douyin adapter uses reqwest
  0.13.5.
- Register two BrainID OIDC clients: `insight-user` and `insight-admin`. Each has an explicit
  redirect URI; never accept a dynamic redirect target.
- Server-side session: tower-sessions 0.15.0 with tower-sessions-sqlx-store 0.16.0
  (PostgreSQL). The browser gets only an HttpOnly, Secure, SameSite=Lax session cookie.
- Role source: the `user_type` claim in the validated ID token. Valid values are `user` and
  `admin`. Missing or unknown values grant no admin access.
- Verify signature (BrainID JWKS), issuer, audience, expiry and nonce before reading claims.
  Never trust roles from query strings, headers, request bodies, cookies or local storage.
- Admin endpoints require an explicit server-side `user_type == "admin"` check in shared
  `insight-control` middleware, not per-handler checks or frontend hiding.
- There is no local password login, registration, password reset, or fallback role mechanism.

## Shared libraries

- Serialization: serde 1.0.230, serde_json 1.0.157.
- Errors: thiserror 2.0.21 in library crates; anyhow 1.0.105 only at app entry points.
- Async object-safe ports use async-trait 0.1.92.
- Time: chrono 0.4.46. Store and transmit UTC timestamps.
- IDs: uuid 1.29.3, preferring v7 time-ordered IDs for new public identifiers.
- Configuration: config 0.15.27 plus dotenvy 0.15.7; settings load through
  `insight-shared::config`. Use the `INSIGHT_` environment prefix and `__` for nested keys.
- Logging: tracing 0.1.45 with tracing-subscriber 0.3.24, initialized in
  `insight-shared::telemetry`; use RUST_LOG for the local filter.
- Request validation: use serde and domain newtypes first. Do not add a validation-framework
  crate without a decision.

## Testing

- Built-in `cargo test` harness plus `tokio::test`.
- `tower` 0.5.3 with the `util` feature is approved as a dev dependency for `ServiceExt::oneshot`
  in router tests.
- Parameterized tests: rstest 0.29.1.
- HTTP client tests: wiremock 0.6.5.
- PostgreSQL integration tests: SQLx integration tests against a real Postgres; do not fake
  database semantics. Run ignored repository tests with `INSIGHT_TEST_DATABASE_URL` pointing
  at a Liquibase-migrated database.
- Redis / RabbitMQ / object storage integration tests use the real local service or an
  in-memory/filesystem store only where that store's semantics match.
- Never call live platform APIs in tests.

## Deferred (do not add yet)

- Metrics exporters / OpenTelemetry, an input-validation library, headless browser automation,
  OpenCV C++ bindings, and GPU inference.
- Do not add another cache, broker, object-store SDK, or OpenAPI generator without a recorded
  decision.
- `insight-apps` and `insight-worker` run as separate processes. Monitoring scheduler replicas
  are coordinated by the Redis leader lease when configured; worker replicas are coordinated by
  outbox claims, manual-ack queue delivery and the inbox. There is no deployment stack yet.

## Change record

- Once a dependency is added, its exact version is pinned in `[workspace.dependencies]` and is
  the source of truth. Update this file in the same change as the manifest.
- Do not silently pick an alternative library in a module.
