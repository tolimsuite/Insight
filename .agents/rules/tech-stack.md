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
- Recording: use `ffmpeg-next` 9.1.0 with `ffmpeg-sys-next` 9.1.1 and the `build` feature to
  statically compile FFmpeg 9.1 (`default-features = false`; `codec`, `format`,
  `software-scaling`, `software-resampling`, `build`). The `build` feature fetches FFmpeg 9.1
  source and statically compiles it with the host C toolchain; no system FFmpeg package or
  executable is required. Do not add FFmpeg FFI outside the safe `ffmpeg-next` API. Start
  recording as soon as a monitored room goes live and record continuously for the whole live
  session (24/7 coverage). Demux and stream-copy into configurable-length MPEG-TS segments,
  write to a local temp directory, upload finalized segments to object storage, and keep
  metadata in PostgreSQL. Segment SHA-256 hashes use sha2 0.11.3. Storage is selected by
  `storage.provider`:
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
  Global `recording.retention_days` (zero keeps forever) drives a leader-scoped periodic
  cleanup. Expired ready segments are marked `deleting`, their object and deterministic spool
  file are deleted idempotently (missing objects succeed), and metadata becomes `deleted`.
  Failures record `deletion_failure` and stay due for retry; segments with a running analysis
  are not claimed; playback of deleting/deleted segments is `410 RECORDING_SEGMENT_EXPIRED`.
- Object-storage settings: the admin console saves immutable profiles through
  `/settings/object-storage`; `insight_storage_settings` selects the active profile and
  `insight_recording_segment.storage_profile_id` pins the profile used by each segment. The
  startup `storage` values remain the fallback until the first save; the first save binds any
  legacy unbound segment to a profile built from those environment values. New uploads use the
  active profile while playback, retry, retention, and analysis use the segment's profile.
  Storage credentials are write-only through the API and encrypted at rest by
  `insight-shared::crypto::CredentialCipher`; `credentials.master_key`
  (`INSIGHT_CREDENTIALS__MASTER_KEY`, 64 hex characters) is required to save and to decrypt
  saved profiles. Without it the pre-save environment fallback remains readable but saves
  return `503 SETTINGS_ENCRYPTION_KEY_NOT_CONFIGURED`; existing encrypted profiles fail closed.
  `POST /settings/object-storage/test` runs a write-read-delete probe without persisting it.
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
- Employee and endpoint management routes are `/employees` and `/endpoint-devices` under the
  prefix and require the admin session. `GET /employees` is read-only and proxies the BrainID
  Open API directory (`POST {origin}/apis/brainid.tolim.cn/v1/auth/access_token` then
  `GET {origin}/apis/brainid.tolim.cn/v1/user/list` with `x-brainid-access-token`), upserting
  returned users into `insight_employee` by `brainid_user_id`; local employee CRUD routes are
  removed. Missing configuration returns `503 BRAINID_DIRECTORY_NOT_CONFIGURED` and provider
  failures return `502 BRAINID_DIRECTORY_UNAVAILABLE`. Agent ingestion routes are
  `/agent/register` (public, enrollment-token protected) and the device-authenticated
  `/agent/heartbeat`, `/agent/control`, `/agent/commands/{id}/result`, `/agent/events`, and
  `/agent/screenshots` using `Authorization: Bearer <deviceToken>`. Device tokens are 64
  lowercase hex characters generated from two UUIDv4 values; only the SHA-256 hex hash is
  stored. Device auth is enforced centrally in `insight-control` middleware and documented
  with the `deviceToken` HTTP bearer security scheme, separate from the admin `sessionCookie`
  scheme. Admin-created commands allow `message`, `start_recording`, and `stop_recording`;
  `capture_snapshot` creation returns 400 `INVALID_COMMAND`, while legacy stored rows still
  parse. Agent screenshot uploads require `kind = recording_frame` and a non-empty
  `recordingId` (400 `INVALID_AGENT_SCREENSHOT` otherwise); legacy `snapshot` rows remain
  readable and filterable.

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

## Web API client

- `web/` is a Bun 1.5.0 workspace; `web/packages/api-client` is the private
  `@insight/api-client` package. It is not a frontend UI.
- Generation: `@openapitools/openapi-generator-cli` 2.44.1 pinned to generator 7.28.0 in
  `openapitools.json`, using `typescript-axios`. Configuration is `supportsES6`,
  `useSingleRequestParameter`, `withSeparateModelsAndApi`, `apiPackage: api`,
  `modelPackage: models`, `--type-mappings=set=Array`, and no API/model docs.
- Input is the committed `api-docs/openapi/v3_0/apis_api_<workspace-version>.json`; the
  script reads the root `VERSIONS` file and rejects a value that differs from
  `[workspace.package].version` in `Cargo.toml`. Normalize path-level parameters and all-`$ref`
  `oneOf` request bodies before generating.
- Generated `src/` and `entry/api-client.ts` are committed; never edit them by hand. Change a
  generator script or the contract and run `bun run openapi:generate` from `web/`. The generated
  entry derives `apiBasePath` from the contract paths, creates one API class per tag, and
  exports `apiClient`, `createApiClient`, `createInsightAxiosInstance`, and `apiBasePath`.
  The Axios instance uses a 30 second timeout, `withCredentials` true by default, and `qs`
  repeat-array query serialization. Insight uses the HttpOnly `insight_session` cookie; no
  browser token or CSRF header is part of this client.
- Runtime dependencies: axios 1.23.0 and qs 6.17.2. Tooling: TypeScript 7.1.2,
  @openapitools/openapi-generator-cli 2.44.1 (OpenAPI Generator 7.28.0), Vitest 5.1.2,
  rimraf 6.1.6, @types/qs 6.15.1. The manifest ranges live in
  `web/packages/api-client/package.json`; exact resolutions are locked in `web/bun.lock`.
- From `web/`: `bun install --frozen-lockfile`, `bun run typecheck`, `bun run test`,
  `bun run build:api-client`, `bun run openapi:generate`. `dist/` is build output and is
  ignored.
- The generated client covers the HTTP contract only. The `/rooms/{id}/danmaku` WebSocket
  must be connected with the browser WebSocket API; the binary recording content response has
  no response schema in the contract and remains untyped at the generated method boundary.

## Web site authentication

- `web/packages/site-authentication` (`@insight/site-authentication`) is the source-only
  browser authentication package; it exports core helpers from `.` and React bindings from
  `./react`. It is not a frontend UI application.
- It adapts Insight's BrainID OIDC flow only: login URLs are
  `${apiBasePath}/auth/login/{audience}` for the `user` or `admin` audience. Session state is
  the server-side HttpOnly `insight_session` cookie. There is no local password, public-secret
  or encrypted-password login path.
- `AuthService` reads `/auth/me`, builds login URLs and posts `/auth/logout` for the BrainID
  end-session URL (a 401 logout is treated as an already-ended session). `AuthProvider` passes
  that URL to `onLogout` for browser navigation; if none is returned it clears the session
  state locally. `installUnauthorizedHandler` calls the configured 401/403 handlers and
  ignores `/auth/*` URLs by default.
- `AuthProvider` bootstraps the session, exposes `currentUser`, `isAuthenticated`, `isAdmin`,
  `loading`, `sessionError`, `refresh`, `logout`, and `loginUrl`, checks the session every 25
  seconds by default while visible and when window focus/visibility returns, and calls
  `onSessionExpired` after an unauthorized periodic check. `isAdmin` is only a UI convenience
  from the server-provided `userType`; authorization stays server-side. Unauthenticated route
  guards immediately replace the location with the BrainID login URL; they never render a
  click-to-login screen.
- React 19.3.1 / react-dom 19.3.1 are dev dependencies and React is a `^19.0.0` peer.
  Testing uses @testing-library/react 16.3.3, jsdom 31.3.0, @types/react 19.3.4,
  @types/react-dom 19.3.0, and Vitest. The package depends on the workspace
  `@insight/api-client` and axios; exact resolutions are locked in `web/bun.lock`.

## Web frontends

- `web/apps/visual` (dev port 4200) and `web/apps/mgt` (dev port 4300, served under `/mgt`)
  use @umijs/max 4.7.49,
  React 19.3.1 / react-dom 19.3.1, antd 6.7.4, @ant-design/pro-components 3.1.16-2, and
  @ant-design/icons 6.3.4. Do not add another router, UI library, or state library without a
  decision. Umi `mfsu` is disabled because workspace packages are consumed as source.
  `visual` additionally uses mpegts.js 1.8.2 to play the FLV URL from
  `GET /rooms/{id}/live-stream` and ready MPEG-TS recording segments (`video/mp2t`) from the
  recording segment content endpoint.
- `web/packages/site-ui` (`@insight/site-ui`) is the source-only shared design system that
  mirrors BrainID's visual language: warm neutral surfaces, orange accent, the light/dark token
  palettes, Ant Design 6 theme configuration, `SiteThemeProvider`, `ThemeToggle`, `SiteLayout`,
  `PageContainer`, and CSS-based motion primitives (`AmbientGlow`, `PageTransition`, `Reveal`,
  `Cascade`). It adds no third-party runtime dependencies beyond the existing React, Ant Design,
  Pro Components, and Ant Design Icons stack. Both apps start in the system theme, persist the
  chosen `light`/`dark`/`system` mode under the `insight-theme` localStorage key, and share the
  side-layout shell with a 240px sider and rounded workspace surface.
- Dev commands from `web`: `bun run --filter @insight/visual dev` and
  `bun run --filter @insight/mgt dev`. Visual is served at `http://localhost:4200/` and mgt
  at `http://localhost:4300/mgt` (Umi `base: '/mgt'`, `publicPath: '/mgt/'`). The Umi dev
  servers proxy `/apis` to `INSIGHT_API_PROXY_TARGET` (default `http://127.0.0.1:8080`).
- Apps use Umi file config (`config/config.ts`, `config/routes.tsx`) and wrap the router in
  `SiteThemeProvider` from `@insight/site-ui`; use `theme.useToken()` and the shared CSS
  variables for component styling, and `SiteLayout` for the application shell. Features live
  under `src/modules/<feature>`, with shared layout and guard code under `src/layouts` and
  `src/components`. `src/.umi` and `dist` are generated and git-ignored.
- Both apps wrap the router with `AuthProvider` and a route guard. `/auth/callback/:audience`
  is the only unguarded page: it calls `apiClient.auth.completeLogin` and redirects to the
  stored return path. The dev OIDC redirect URIs are `http://localhost:4200/auth/callback/user`
  and `http://localhost:4300/mgt/auth/callback/admin`; both belong to the same BrainID
  application and client. Visual starts the `user` flow and mgt the `admin` flow; the `user_type` claim
  still decides access. Every
  monitoring endpoint is admin-only, so an authenticated non-admin user sees a forbidden
  state. Do not add another client-side permission mechanism beyond the provider's `isAdmin`
  hint.
- Current page slices: visual has one live console at `/` and `/rooms/:id` (sidebar room
  tabs, fixed-left 9:16 live FLV stage with a separately scrolling multi-column info pane,
  history drawer, and a date-scoped recording timeline that plays ready recording
  segments); mgt is served under `/mgt` and provides the dashboard (`/mgt/dashboard`), room
  list (`/mgt/rooms`), room detail (`/mgt/rooms/:id`), operations (`/mgt/operations`), and
  object-storage system settings (`/mgt/settings`). Analysis controls, host-face management,
  danmaku display, and other admin screens are not implemented yet.
- `web/packages/site-utils` (`@insight/site-utils`) is a source-only shared helper package:
  date/duration/viewer formatting, Axios problem-details helpers, and room overview loaders.
  It depends on `@insight/api-client`; its tests use Vitest.
- `web/scripts/check.sh` (`bun run check`) also runs `build:apps` (both Umi builds) after the
  API-client build.

## Web end-to-end tests

- `web/e2e` is the private `@insight/e2e` package. It uses @playwright/test 1.66.1,
  @types/node 26.6.12, and TypeScript 7.1.2. It depends on the workspace
  `@insight/api-client` for `apiBasePath`.
- `playwright.config.ts` defines an `api` project (base URL from
  `INSIGHT_E2E_API_URL`, default `http://127.0.0.1:8080`) plus browser projects for the
  login-protected `visual` (default `http://localhost:4200`) and `mgt` (default
  `http://localhost:4300/mgt`) apps. `INSIGHT_E2E_BROWSER_CHANNEL` selects an installed browser
  channel. Browser projects read Playwright storage state from
  `web/e2e/tests/.auth/{visual,mgt}.json`; those files are git-ignored.
- Baseline tests in `tests/api.spec.ts` check `/health`, anonymous 401 responses for
  `/auth/me` and `/rooms`, and the invalid-audience login rejection. They require a running
  API process. App/login flows need the real apps and BrainID OIDC accounts, so they are not
  part of `bun run check`; run `bun run test:e2e` only when those services are available.
- `web/scripts/sync-version.mjs` implements `bun run version:sync` (write root `VERSIONS`
  from `Cargo.toml`) and `bun run version:check` (fail on mismatch or missing contract).
  `web/scripts/check.sh` implements `bun run check`: frozen install, version check,
  workspace typecheck, unit tests, API-client build, and a snapshot diff after
  `bun run openapi:generate` to detect generated-client drift.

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
- Offline video analysis may use person detection and host-face matching as host-presence
  evidence; do not treat arbitrary person/face counts as host presence in that path. Real-time
  host presence is the separate face-box-only path below, with no identity matching.
- First offline analytics slice: opt-in and admin-triggered for ready stored segments only.
  Embedded `ffmpeg-next` decodes samples at a configured interval up to a configured frame
  cap. The adapter targets
  YOLOX-nano (416 square, class-0 person), SCRFD-2.5g-bnkps (640, score/bbox/kps outputs),
  and MobileFaceNet (112, `img1`/`img2` inputs, 128-d output). Face alignment uses the five
  SCRFD landmarks. `image` 0.25.10 is used directly for decoding/resizing; `imageproc`
  0.27.0 and `ndarray` 0.17.2 remain approved for later preprocessing. Model files are local
  config entries hash-verified at startup, never fetched at runtime or committed to the repo.
  Runs and detections live in the 0.4.0 tables; embeddings are stored only for the host
  reference and are never returned by APIs or logs.
- Analysis backfill is admin-only and synchronous per bounded call: `POST
  /rooms/{id}/analysis-backfills` takes `from`, `to`, optional `retryFailed` and a limit
  defaulting to 20 (1..=100). Candidates are ready segments overlapping the range with no
  completed or running latest analysis: unanalyzed segments are always eligible, latest-failed
  only when `retryFailed` is true; each successful call adds a new analysis run, and failures
  are reported with segment id for a later retry. `GET /rooms/{id}/analysis-summary` takes
  required RFC 3339 `from`/`to` and optional `bucketSecs` (default 3600, at most 1000 buckets),
  groups the latest run per ready segment by clipped start time, and reports counts plus
  `hostPresentSegments`/`hostPresentSeconds` only for completed runs with host-face matches.
- Real-time host-live detection is mandatory (always enabled, no `realtime.enabled` opt-out) and face-box-only. Startup fails if the bundled detector cannot initialize. It uses the
  built-in `ort` ONNX Runtime environment and the official OpenCV Zoo YuNet 2023mar model
  `face_detection_yunet_2023mar.onnx` (MIT) bundled at `crates/insight-communal/assets/` with
  a pinned SHA-256 test. It requires no system OpenCV or pkg-config, no user-supplied model
  path/hash, face confidence threshold, `analytics.enabled`, YOLOX person model, embedding
  model, or host-face enrollment. `YuNetFaceDetector` feeds the padded RGB frame into the
  ONNX Runtime session on a blocking thread, decodes stride 8/16/32 boxes and scores, applies
  NMS, and returns normalized face boxes without embedding or alignment. The scheduler leader starts one task per live
  session, resolves the stream URL and decodes frames with `ffmpeg-next` every
  `sample_interval_secs`. `host_present` requires `present_confirmations` consecutive samples
  with at least one face box; `host_absent` requires `absent_confirmations` consecutive
  samples with no face box. Inference errors never count as absence. Initial absence emits no
  alert, and live session end emits `host_live_ended` only when the state was present. The
  legacy `lastMatchedFaces` and `matchedFaces` fields carry the detected face-box count;
  legacy person counts are empty/0. State and alerts are in `insight_host_live_state` /
  `insight_host_live_alert`; admin reads are `GET /rooms/{id}/host-live` and
  `/rooms/{id}/host-live-alerts`. Generic JSON webhooks POST to `realtime.webhook_url`
  (bounded attempts/timeout, no redirects, URL never logged); without a URL alerts are stored
  but not delivered. Both realtime YuNet and offline video analysis use the built-in `ort`
  ONNX Runtime path.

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
    claimed/completed timestamps). Migration 0.6.0 adds segment deletion state and retry
    metadata (`deletion_attempts`, `deletion_failure`, `deletion_started_at`, `deleted_at`),
    extends the segment status check to `deleting`/`deleted`, and indexes retention and
    active-analysis lookups. Migration 0.7.0 adds `insight_host_live_state` (one current state
    row per room with live session, confirmation counters, last evidence, and last error) and
    `insight_host_live_alert` (transition kind, reason, evidence counts, and webhook delivery
    timestamps/attempts). Migration 0.8.0 adds `insight_host_live_state.last_face_boxes`;
    migration 0.9.0 adds `insight_storage_profiles` (immutable encrypted storage profiles and
    creation time), the `insight_storage_settings` singleton selecting `active_profile_id`,
    and `insight_recording_segment.storage_profile_id` with its foreign-key index. Migration
    0.11.0 adds `insight_employee`, `insight_endpoint_device` (unique device UID/code/number
    and token hash, one-to-one nullable employee/room binding with a check constraint,
    permissions/policy JSONB and policy revision), `insight_endpoint_event` (unique
    `(device_id, event_id)`), `insight_endpoint_screenshot` (unique `(device_id, frame_id)`,
    image bytes in `bytea`), and `insight_endpoint_command` with its query indexes. Migration
    0.12.0 adds nullable `brainid_user_id`, `email`, `phone`, and `status` to
    `insight_employee` with unique constraint `uq_insight_employee_brainid_user_id`; legacy
    local employee rows keep null `brainid_user_id`. Endpoint settings live under `endpoint`
    (`INSIGHT_ENDPOINT__ENROLLMENT_TOKEN`, `MAX_SCREENSHOT_BYTES`, `OFFLINE_AFTER_SECS`); an
    empty enrollment token disables agent registration. BrainID directory settings live under
    top-level `brainid` (`INSIGHT_BRAINID__OPENAPI_BASE_URL`, `CLIENT_ID`, `CLIENT_SECRET`,
    `TIMEOUT_SECS`, `INCLUDE_ADMINISTRATORS`); the Open API origin falls back to the OIDC
    issuer origin and client credentials fall back to `oidc.*`, and the BrainID app requires
    Open API scope `directory:read`. Capture policy domain fields are `domainPolicyEnabled`,
    `blockedDomains`, and `allowedDomains` with server-side rule normalization, deduplication,
    and validation (max 256 rules, each 1..=253 chars). Token SHA-256 hashing and
    constant-time comparison helpers live in `insight-shared::crypto`.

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
  Admin operations read outbox/inbox counts and pages from PostgreSQL and inspect or replay
  the bounded dead-letter queue via manual-ack `basic_get` (inspection requeues; replay confirms
  publish then acks valid envelopes and leaves invalid payloads queued). DLQ operations are
  wired only when `messaging.url` is configured; outbox/inbox reads remain available.
- Object storage: Apache OpenDAL 0.60.0 (`services-fs`, `services-oss`, `services-cos`,
  `services-s3`, `reqsign-rustcrypto`, reqwest HTTP transport, Tokio executor) for recording
  segments and large blobs. Approved providers: Alibaba Cloud OSS, Tencent Cloud COS, and Qiniu
  Cloud Kodo through its S3-compatible endpoint; filesystem is the default and MinIO or another
  S3-compatible endpoint is used for local verification. `storage.provider` selects the operator
  and remote settings supply endpoint, region (S3/Kodo) and credentials; never log credentials.
  Metadata stays in PostgreSQL. See `.agents/rules/object-storage.md`.

## Authentication and authorization

- Both the user side and the admin console sign in through BrainID OIDC using the official
  `brainid-oapi-sdk` crate as a Cargo git dependency from
  `https://github.com/tolimsuite/BrainID.git`, pinned to tag `v0.1.13-ga` with default features
  disabled. The SDK handles Authorization Code + PKCE login, callback token exchange, ID-token
  verification, token introspection, end-session URL construction and logout-notification
  verification. `openidconnect` remains only a test dependency for signing test tokens; the
  Douyin adapter uses reqwest 0.13.5.
- The employee directory adapter (`insight-communal::directory::BrainIdDirectoryClient`) uses
  reqwest with JSON, no redirects, and configured timeouts against the BrainID Open API
  origin (`POST /apis/brainid.tolim.cn/v1/auth/access_token`,
  `GET /apis/brainid.tolim.cn/v1/user/list`); it caches the app access token until expiry and
  refreshes once on HTTP 401 or business code `10005`, never logging credentials or tokens.
- Register one BrainID OIDC application/client for Insight. `INSIGHT_OIDC__ISSUER_URL` is its
  app-scoped `/connect/<app-code>` issuer; the single
  `INSIGHT_OIDC__CLIENT_ID`, `INSIGHT_OIDC__CLIENT_SECRET`, and issuer are shared by both
  audience flows. Register the two explicit callback URLs and both post-logout redirect URIs
  in that same application and set the corresponding
  `INSIGHT_OIDC__*_REDIRECT_URI` and `INSIGHT_OIDC__*_POST_LOGOUT_REDIRECT_URI` values;
  never accept a dynamic redirect target. No startup discovery call is needed: the issuer must
  be the app-scoped `/connect/<app-code>` URL from which the SDK derives all endpoints. Login stores the ID token hint, access
  token and refresh token in the server-side session. `/auth/me` introspects the access token
  with BrainID and refreshes it under a server-side lock when inactive; a refresh rejected
  with `invalid_grant` flushes the Insight session, so logout at BrainID also ends Insight on
  the next session check. A transient provider failure keeps the session for retry.
  BrainID's configured `logout_notification_url` points at the public Insight API base plus
  `/auth/logout-notification`. That public endpoint accepts a BrainID `logout+jwt` POST as
  `application/jwt`; the SDK verifies its RS256 signature against the global `/connect/jwks`
  and validates issuer, audience, back-channel `events` claim and iat. Insight then deletes all
  sessions linked to the BrainID `sid` idempotently by `jti` in PostgreSQL. `/auth/logout`
  clears the session and returns the SDK-built BrainID end-session URL with the matching
  post-logout redirect URI. Additional OIDC scopes default to empty for least privilege;
  `user_type` is still sent.
- Server-side session: tower-sessions 0.15.0 with tower-sessions-sqlx-store 0.16.0
  (PostgreSQL). The browser receives an HttpOnly, Secure, SameSite=Lax session cookie; access
  and refresh tokens stay server-side. The logout flow exposes the validated ID token only as
  the required `id_token_hint` in the BrainID end-session URL. The default single-origin
  deployment serves visual at `/` and the admin console at `/mgt`, so a host-only cookie is
  sufficient; set `session.cookie_domain` to a dotted shared parent only when additional
  Insight hostnames must share one server-side session and logout (browsers reject
  `Domain=localhost`). The SDK's pending-login and logout-jti stores are in-memory, while the
  durable session and logout idempotency live in PostgreSQL; the current single-container
  deployment runs one `insight-apps` process. Multi-replica login would require a shared
  pending-login store.
- Role source: the `user_type` claim in the validated ID token. Valid values are `user` and
  `admin`. Missing or unknown values grant no admin access.
- Verify signature (BrainID JWKS), issuer, audience, expiry and nonce before reading claims.
  Never trust roles from query strings, headers, request bodies, cookies or local storage.
- Admin endpoints require an explicit server-side `user_type == "admin"` check in shared
  `insight-control` middleware, not per-handler checks or frontend hiding.
- There is no local password login, registration, password reset, or fallback role mechanism.

## Shared libraries

- Copied engine workspace: `crates/insight-engine` vendors rust-srec's `mesio`, `danmaku`, `strev`
  CLIs and supporting `core/*` crates. Root path dependencies expose `platforms-parser` 0.6.0,
  `mesio-engine` 0.10.0, `danmaku` (conversion), FLV/HLS/MP4 fix/container crates,
  `pipeline-common`, `proxy-target`, and `process-utils`; do not publish these crates.
- Additional approved libraries: `jiff` 1.0.3 + `jiff-cron` 0.3 (recording schedules), `lettre`
  0.11.23 (SMTP email notifications), `zip` 9.0.5 and `tar` 0.4.46 (workflow archives), `regex`
  1.13.1, `url` 2.5.8, `bytes` 1.12.1, `parking_lot` 0.12.5, and the copied engine transitive
  dependencies declared in the root `[workspace.dependencies]`.
- Credential encryption: chacha20poly1305 0.11.0, wrapped only by
  `insight-shared::crypto::CredentialCipher` (XChaCha20-Poly1305 with a fresh random nonce and
  profile-bound associated data); no other module imports the cipher crate. The master key is
  `INSIGHT_CREDENTIALS__MASTER_KEY` (64 hex characters); without a key the pre-save
  environment fallback remains readable but saves are disabled, and an invalid key fails
  startup validation.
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

## Deployment

- Deployment is a single container modeled after BrainID: the root `Dockerfile` uses
  `node:26-alpine`, `oven/bun:1.5.0-alpine`, `rust:1.95-trixie`, and
  `debian:trixie-slim` (trixie provides the newer libstdc++ required by prebuilt ort-sys);
  it builds the Umi visual/mgt apps, then the `insight-apps` and `insight-worker` binaries,
  and runs them with nginx and supervisord as UID/GID 10001.
  FFmpeg is statically embedded via ffmpeg-next, so no FFmpeg executable is installed.
  Realtime YuNet uses the built-in `ort` ONNX Runtime environment; no system OpenCV,
  libopencv-dev, or OpenCV pkg-config probe is required.
  The Rust build stage installs build-essential, clang, libclang-dev, nasm, and perl for
  the ffmpeg-next build-dependency and FFmpeg build; no pkg-config executable is required.
- `deploy/docker-compose.yml` defines exactly one service, `insight`, built from the
  repository root. Do not add compose services for PostgreSQL, Redis, RabbitMQ, or object
  storage; they stay external. Copy `deploy/.env.example` to `deploy/.env`, apply the
  Liquibase migrations before first start, and start with `docker compose up -d --build`.
- 1Panel uses `deploy/docker-compose-1panel.yml` with the external `1panel-network` and
  `deploy/.env.1panel.example`. It is the same single `insight` service, pulls
  `ccr.ccs.tencentyun.com/tolim/insight:latest`, publishes
  `${INSIGHT_HTTP_PORT:-18080}:8080`, and derives the PostgreSQL/AMQP URLs from the
  `INSIGHT_DB_*` and `INSIGHT_RABBITMQ_*` variables. Redis is optional through
  `INSIGHT_REDIS__URL`.
- Inside the container, supervisord runs `insight-apps`, `insight-worker`, and nginx. The API
  binds `127.0.0.1:18080` (image default `INSIGHT_HTTP__BIND`); nginx is the only public
  listener on 8080/8443. Nginx serves `INSIGHT_VISUAL_DOMAIN` (default
  `visual.insight.localhost`) with `/app/frontends/visual` at `/` and `/app/frontends/mgt`
  under `/mgt` and `/mgt/`, and proxies `/apis/` with WebSocket upgrade headers to the API.
  Optional TLS uses `deploy/certs/fullchain.pem` and `privkey.pem` when
  `INSIGHT_HTTP_ONLY=false`; `INSIGHT_HTTPS_PUBLIC_PORT` defaults to 8443.
- `/data` and `/app/logs` are named volumes; `deploy/certs` is mounted read-only. Runtime
  path defaults are `/data/recording-spool`, `/data/recordings`, and
  `/data/analytics-spool`. The compose service has a 4 GiB memory limit and json-file log
  rotation of 50 MiB x 5.
- `deploy/nginx/snippets/insight-api.conf` is the shared `/apis` reverse proxy, and the
  security header snippet is shared by the visual and `/mgt` location blocks.

## Deferred (do not add yet)

- Metrics exporters / OpenTelemetry, an input-validation library, OpenCV C++ bindings, and
  GPU inference.
- Do not add another cache, broker, object-store SDK, or OpenAPI generator without a recorded
  decision.
- `insight-apps` and `insight-worker` run as separate processes in one container. Monitoring
  scheduler replicas are coordinated by the Redis leader lease when configured; worker
  replicas are coordinated by outbox claims, manual-ack queue delivery and the inbox. See
  Deployment above for the single-container setup.

## Change record

- Once a dependency is added, its exact version is pinned in `[workspace.dependencies]` and is
  the source of truth. Update this file in the same change as the manifest.
- Do not silently pick an alternative library in a module.
