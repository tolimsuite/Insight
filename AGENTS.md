# Repository Instructions

## Scope

These instructions apply to the entire repository.

## Project

- Insight is a live room monitoring system. The backend is written in Rust. `web/` is a
  Bun workspace for the generated API client, shared web packages, and the `visual` and `mgt`
  Umi Max frontends. Do not add a deployment stack, documentation, or extra service processes
  without explicit user approval.
- The project is in its skeleton stage. Existing crates and module placeholders record
  intended boundaries; they are not completed functionality. Do not assume behavior that
  has not been implemented.
- When a structural decision is made, record it here and keep the rules aligned.
- The workspace version is defined once in the root `Cargo.toml` (`[workspace.package]`);
  member crates inherit it. The root `VERSIONS` file mirrors that value for the web tools and
  must match it. Do not hardcode versions elsewhere.

## Product scope

- Insight monitors live rooms: live status, viewer count, danmaku, 24/7 recording, and person and
  face recognition.
- Only Douyin (抖音) is supported in v0. Add another platform only after an explicit decision
  and a dedicated adapter in `insight-communal`.
- Recording starts as soon as a room goes live and covers the whole live session.
- The number of monitored rooms and each room's polling interval are configuration, not
  hard-coded values.
- Both the user side and the admin console sign in through BrainID OIDC. The validated
  `user_type` claim (`user` or `admin`) is the only role source.

## Workspace

| Path | Responsibility |
| --- | --- |
| `crates/insight-domain` | Domain models and port traits. Pure Rust, no I/O dependencies. |
| `crates/insight-application` | Application use cases and orchestration. |
| `crates/insight-communal` | Infrastructure adapters: persistence, cache, platform collectors, notifications. |
| `crates/insight-control` | HTTP / WebSocket interface layer. Transport only; no business rules. |
| `crates/insight-scheduler` | Background jobs and scheduling. |
| `crates/insight-shared` | Configuration, tracing, IDs, time and shared error types. |
| `crates/insight-api-docs` | OpenAPI contract generation and validation. |
| `apps/insight-apps` | Main entry point. |
| `apps/insight-worker` | Standalone worker entry point. |
| `web/packages/api-client` | Generated TypeScript API client (`@insight/api-client`) for the committed OpenAPI contract. |
| `web/packages/site-authentication` | Browser OIDC session service and React `AuthProvider` for Insight authentication. |
| `web/packages/site-utils` | Shared date/API-error helpers and room overview loaders. |
| `web/apps/visual` | Umi Max + Ant Design monitoring wall for live rooms (dev port 4200). |
| `web/apps/mgt` | Umi Max + Ant Design admin console (dev port 4300). |
| `web/e2e` | Playwright end-to-end baseline for the API and the `visual` / `mgt` apps. |
| `web/scripts` | Web version synchronization and workspace verification scripts. |

## Dependency direction

- `insight-domain` has no internal dependencies and must stay free of database, HTTP, WebSocket, runtime and adapter concerns.
- `insight-application` may depend on `insight-domain` and `insight-shared`.
- `insight-communal` implements domain ports and application-owned adapter traits (recording and danmaku), and may depend on `insight-domain`, `insight-shared`, and `insight-application`. `insight-application` must not depend on `insight-communal`; do not introduce a dependency cycle.
- `insight-control` and `insight-scheduler` may depend on `insight-application`, `insight-domain` and `insight-shared`.
- `insight-api-docs` may depend on `insight-control` and `utoipa`; it contains no business logic.
- `insight-shared` has no internal dependencies.
- The app crates are composition roots and may depend on the library crates they wire.
- Declare third-party dependencies centrally in the root `Cargo.toml` under `[workspace.dependencies]`; member crates reference them with `dep.workspace = true`.
- Do not introduce a dependency cycle between crates.

## Current decisions

- Rust edition 2024, MSRV 1.95, workspace version 0.1.0; all are declared in `[workspace.package]`.
- The approved stack and versions are recorded in `.agents/rules/tech-stack.md`. Update that
  file and `[workspace.dependencies]` together when a decision changes.
- `unsafe_code = "forbid"` is a workspace lint. Member crates inherit workspace lints with `[lints] workspace = true`.
- `unused_dependencies` is temporarily allowed in `[workspace.lints.cargo]` because the skeleton declares intended layer dependencies before code exists. Remove that override once real code uses those dependencies.
- PostgreSQL is the durable store; schema changes are Liquibase XML changelogs under `migrations/`. SQLx is for queries only; do not use its migration runner.
- Redis is approved for ephemeral cache and coordination, RabbitMQ is the message broker, and
  S3-compatible object storage holds recording blobs. See `.agents/rules/redis.md`,
  `.agents/rules/messaging.md` and `.agents/rules/object-storage.md`.
- OpenAPI contracts are generated from utoipa annotations by the dedicated
  `insight-api-docs` crate and committed under `api-docs/openapi/v3_0/`. The docs crate
  normalizes utoipa's 3.1 output to the committed 3.0.1 contract. See `.agents/rules/api-docs.md`.
- `web/` is a Bun workspace. `web/packages/api-client` (`@insight/api-client`) is generated
  from the committed OpenAPI contract with `openapi-generator-cli`'s `typescript-axios`
  generator. Generated `src/` and `entry/api-client.ts` are committed and must not be
  hand-edited; change the generation scripts or the contract and run
  `bun run openapi:generate` from `web/`. The generator reads the root `VERSIONS` file,
  which must match the `Cargo.toml` workspace version. The entry exports `apiBasePath`, `apiClient`, `createApiClient` and
  `createInsightAxiosInstance`; its Axios instance sends session cookies by default. See
  `.agents/rules/tech-stack.md`.
- `web/packages/site-authentication` (`@insight/site-authentication`) is the browser session
  package for the BrainID OIDC flow: `AuthService` reads `/auth/me`, builds
  `/auth/login/{audience}` URLs and posts `/auth/logout`; its `./react` entry exports
  `AuthProvider`/`useAuth` with session refresh, expiry handling and an `isAdmin` convenience.
  It relies on the `insight_session` cookie and implements no local password login.
- `web/apps/visual` and `web/apps/mgt` are Umi Max 4.7.49 + Ant Design 6.7.4 apps. Both use
  `AuthProvider` behind a route guard. All current monitoring endpoints require an admin
  session, so both apps log in with the `admin` audience for now and show a forbidden state
  for authenticated non-admin users. Login starts at the API `/auth/login/{audience}` URL;
  the registered OIDC `redirect_uri` is the frontend route `/auth/callback/{audience}`
  (dev: `http://localhost:4200/auth/callback/user` and
  `http://localhost:4300/auth/callback/admin`). That page calls `auth.completeLogin` and
  returns to the path remembered in session storage. Umi proxies `/apis` to
  `INSIGHT_API_PROXY_TARGET` (default `http://127.0.0.1:8080`).
- `visual` currently provides the live monitor wall at `/` and a room detail page at
  `/rooms/:id`: auto-refresh, status filter and search, viewer count, live duration, host-live
  state, recent sessions, snapshots, recording runs, and host-live alerts.
- `mgt` currently provides a dashboard (`/dashboard`), room list with create/edit/delete
  (`/rooms`), room detail (`/rooms/:id`), and operations (`/operations`) with outbox/inbox
  tables, dead-letter inspection, and replay. All of these are behind the admin guard.
- `@insight/site-utils` holds shared date/duration/viewer formatting, API problem helpers,
  and `RoomOverview` loaders used by both apps; its tests run in the normal web test script.
- `web/e2e` is the Playwright package (`@insight/e2e`). Its `api` project covers the health
  endpoint and anonymous authentication boundaries by default; the `visual` and `mgt`
  browser projects are reserved for the two login-protected apps and use storage state under
  `web/e2e/tests/.auth/`. End-to-end tests require running services and are not part of the
  default `bun run check`.
- `web/scripts/sync-version.mjs` syncs root `VERSIONS` from `Cargo.toml` (`bun run
  version:sync`) or checks it (`bun run version:check`). `web/scripts/check.sh` (`bun run
  check` from `web/`) runs frozen install, version check, typecheck, unit tests, the API
  client build, both Umi app builds, and an API-client generation drift check.
- Room management is admin-only and lives under `/rooms`. OIDC login starts at
  `/auth/login/{audience}`; the frontend callback page at `/auth/callback/{audience}` calls
  the API callback at the same suffix under the API prefix, and the protected `/auth/me` and
  `/auth/logout` routes use the session. Authentication and admin checks are applied
  centrally in `insight-control` middleware. See `.agents/rules/authentication-session.md`.
- The monitoring scheduler polls enabled rooms at each room's configured interval through the
  Douyin live-status probe. It records snapshots and opens or closes live sessions from the
  observed state. Admins can read the current status, snapshot history and live sessions at
  `/rooms/{id}/live-status`, `/rooms/{id}/snapshots` and `/rooms/{id}/live-sessions`.
- Live sessions drive recording and danmaku collection. Recording uses the embedded
  `ffmpeg-next` libraries (statically built FFmpeg, no external `ffmpeg` executable) to
  stream-copy the live input into local MPEG-TS segments, uploads finalized segments through
  the configured OpenDAL provider (filesystem by default; OSS, COS, or S3-compatible Qiniu
  Kodo) and keeps run/segment metadata in PostgreSQL. Provider, endpoint, region and credentials
  come from `storage` settings; never log credentials. The admin WebSocket
  at `/rooms/{id}/danmaku` pushes validated messages as JSON. The Douyin adapter bootstraps an
  anonymous site cookie when no Cookie is configured and signs its own WebSocket handshake; do
  not log stream URLs, cookies or signatures. Admins list recording runs at
  `/rooms/{id}/recording-runs`, list a run's segments at `/rooms/{id}/recording-runs/{run_id}/segments`,
  read bytes (with single-range support) at `/rooms/{id}/recording-segments/{segment_id}/content`,
  and retry failed segments at `/rooms/{id}/recording-segments/{segment_id}/retry`. Stored
  danmaku history is at `/rooms/{id}/danmaku/messages`, optionally filtered by `liveSessionId`.
  Startup retries pending/failed segments from their deterministic spool path and retains spool
  files that still fail. See `.agents/rules/tech-stack.md`.
- Recording retention uses global `recording.retention_days` (zero keeps segments forever).
  The leader cleanup loop marks expired ready segments `deleting`, deletes the object
  idempotently (a missing object succeeds), removes the deterministic spool file, then marks
  metadata `deleted`; failures remain retryable with `deletion_failure` recorded. Segments
  with a running analysis are not claimed, and analysis insertion locks the segment and
  requires `ready`. Playback of `deleting`/`deleted` segments returns
  `410 RECORDING_SEGMENT_EXPIRED`, not a storage error.
- Reliable event delivery uses migration 0.5.0 tables `insight_outbox` and
  `insight_consumer_inbox`. Marking a recording segment ready writes its
  `insight.recording.segment_ready` envelope to the outbox in the same PostgreSQL transaction.
  The standalone `insight-worker` relays outbox rows to RabbitMQ with publisher confirms,
  consumes the durable analytics queue with manual acks, schedules bounded exponential retries
  through per-message TTL queues, and dead-letters invalid or exhausted deliveries. Inbox claims
  keyed by `(consumer_name, message_id)` make analytics handling idempotent; an unexpired
  in-progress claim is deferred for a delayed recheck rather than acknowledged as a duplicate.
- Admins inspect delivery operations at `/operations/outbox` (pending/scheduled/claimed/
  published counts and a paged row list), `/operations/inbox` (in-progress/completed counts
  and a paged list), and `/operations/dead-letters` (bounded, non-destructive DLQ inspection).
  `POST /operations/dead-letters/replay` republishes valid envelopes to the main exchange with
  publisher confirms, acknowledges those DLQ deliveries, leaves invalid payloads queued, and
  resets the retry budget. Limits are clamped to 1..=100. Without a configured or reachable
  broker the DLQ endpoints return `503 EVENT_BROKER_UNAVAILABLE`; outbox and inbox reads still
  work from PostgreSQL.
- When `redis.url` is configured, `insight-apps` runs the monitoring scheduler behind a
  renewable Redis leader lease (`SET NX PX`, token-checked Lua renew/release, periodic renewal,
  cancel-and-release on shutdown). Only the leader runs startup pending-segment recovery,
  monitoring, recording, danmaku collection, real-time host-live sampling, and webhook
  dispatch; losing the lease stops active recording, danmaku, and host-live tasks plus retention
  cleanup before the token is released. An empty URL keeps the
  single-process scheduler
  path. Worker replicas coordinate through `SKIP LOCKED` outbox claims and manual-ack queue
  deliveries.
- All business HTTP and WebSocket routes use the fixed prefix `/apis/insight.tolim.cn/v1`.
  Define the prefix once; it is independent of the workspace package version.
- Video analytics are opt-in and currently offline, admin-triggered per ready recording
  segment through `POST /rooms/{id}/recording-segments/{segment_id}/analyze`; when enabled,
  `insight-worker` also runs the same analysis automatically for `segment_ready` events. The service reads
  the stored segment, samples bounded frames with embedded `ffmpeg-next` at a configured
  interval, runs
  YOLOX-nano person detection, SCRFD-2.5g-bnkps face detection with five landmarks and
  MobileFaceNet embeddings on blocking threads, aligns faces, compares each face with the room
  host profile at a configured threshold, and stores run/detection rows with model name and
  version. Admins list/read runs at `/rooms/{id}/analysis-runs` and manage the host reference
  at `/rooms/{id}/host-face` (`GET`/`PUT` raw JPEG or PNG/`DELETE`). Embeddings are never
  returned or logged and raw face crops are not stored. Automatic offline analysis is limited
  to finalized recorded segments delivered by the worker; real-time sampling is the separate
  opt-in host-live path below.
  Admins can backfill up to 100 eligible ready segments of one room in a time range at
  `POST /rooms/{id}/analysis-backfills` (optionally retrying latest-failed segments) and read
  time-bucket summaries at `GET /rooms/{id}/analysis-summary`. Summaries use the latest
  analysis per segment; `hostPresent` fields require a completed run with at least one
  host-face match, not merely any person or face.
  The product purpose is detecting whether the host is live: person detections and matches
  against the enrolled room host face are evidence of host presence, not generic face
  recognition or arbitrary people counting.
  Model files are local configured artifacts pinned by SHA-256; analytics is
  disabled by default. Do not add a Python sidecar or OpenCV C++ bindings in v0.
- Real-time host-live detection is opt-in through `realtime.enabled` (requires
  `analytics.enabled`, pinned models, and a room host-face enrollment). The scheduler leader
  starts one sampling task per live session, decodes live frames with embedded `ffmpeg-next`
  every `sample_interval_secs`, analyzes on blocking threads, and confirms `host_present` after
  `present_confirmations` consecutive host-face-matched samples or `host_absent` after
  `absent_confirmations` misses. Only a completed sample with a host-face match counts as
  present; person counts are evidence, not a generic face/person-count trigger. Initial
  absence emits no transition alert; an ended live session confirms absence and emits
  `host_live_ended` only when the state was present. State and alerts live in migration 0.7.0
  tables; admins read `GET /rooms/{id}/host-live` and `/rooms/{id}/host-live-alerts`. A generic
  JSON webhook (`realtime.webhook_url`) receives transition alerts with bounded attempts and
  timeout; alerts remain stored if no URL is configured. Never log the webhook URL.
- The frontend is an initial slice only: visual has the monitor wall and room detail; mgt has
  the dashboard, room management, room detail, and operations pages. Recording/analysis
  control views, danmaku display, and most other admin screens are not built yet. There is
  still no deployment stack or CI workflow.
- `docs/` and `.cw_skill/` are git-ignored scratch paths; they do not authorize creating documentation.

## Build and Verification

- Full verification from the repository root: `./scripts/check.sh` — runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo run --quiet -p insight-api-docs -- verify`.
- Useful targeted commands: `cargo check --workspace --all-targets`, `cargo test -p <package>`, `cargo run -p insight-apps`, and `cargo run -p insight-worker`.
- Run the full verification after every completed change; skip it only when the user explicitly waives testing. If it cannot run, say so and do not report the task as complete.
- A passing test run with 0 tests is not evidence of behavior coverage. Do not claim behavior is verified until tests for it exist and pass.
- Web workspace verification from `web/`: `bun run check` runs frozen install, the version
  check, typecheck, tests, the API-client build, both Umi app builds, and an API-client
  regeneration diff check. Run `bun run test:e2e` separately when the services and apps are
  available. These checks remain separate from `./scripts/check.sh`.

## Rule Loading

Read the rules that apply before changing files:

- `.agents/rules/tech-stack.md` before selecting, adding, replacing, or removing a library, framework, runtime, storage, or other infrastructure choice.
- `.agents/rules/code-style.md` before writing or changing source code.
- `.agents/rules/dependencies.md` before adding, replacing, or removing a dependency or third-party library.
- `.agents/rules/defensive-programming.md` before writing or changing production or test code.
- `.agents/rules/security.md` before changing authentication, authorization, session, token, or secret-handling code.
- `.agents/rules/authentication-session.md` before changing authentication, session, token, permission, or SSO flow code.
- `.agents/rules/encryption.md` before changing encryption, decryption, hashing, signature, or key-management code.
- `.agents/rules/web.md` before changing HTTP/WebSocket endpoints or request and response types.
- `.agents/rules/api-routing.md` before changing API routes, protocol endpoints, gateway routes, or generated URLs.
- `.agents/rules/vision.md` before changing recording, frame sampling, person/face detection, or model integration.
- `.agents/rules/redis.md` before changing Redis usage.
- `.agents/rules/messaging.md` before changing RabbitMQ producers, consumers, or message contracts.
- `.agents/rules/object-storage.md` before changing recording storage or object-store access.
- `.agents/rules/api-docs.md` before changing the OpenAPI generator or committed contract.
- `.agents/rules/database.md` before changing schemas, migrations, storage names, or cache keys.
- `.agents/rules/error-handling.md` before changing error handling or error responses.
- `.agents/rules/frontend-ui.md` before changing frontend UI code, components, styles, motion, charts, or UI dependencies.
- `.agents/rules/testing.md` before adding or changing tests.
- `.agents/rules/comment.md` before adding, changing, or reviewing comments.
- `.agents/rules/logging.md` before adding or changing log statements.
- `.agents/rules/changelog.md` before changing changelog files or published release notes.
- `.agents/rules/commit.md` before staging or committing.
- `.agents/rules/pull-request.md` before drafting or creating a pull request.

Rules are mandatory. When a nested `AGENTS.md` gives more specific instructions, follow it within that directory.

## Workflow

- Inspect existing code and tests before adding abstractions or dependencies.
- Keep changes scoped; do not reformat or refactor untouched code.
- Use the `review` skill for code reviews and pre-commit quality gates.
- Use the `commit` skill only when the user explicitly asks to commit.
- Merge pull requests with rebase (or squash) so main stays linear; never create merge commits. Follow `.agents/rules/pull-request.md` for the full merge policy.
- Commit directly on `main` unless the user asks for a dedicated branch. Check the current branch before staging.
- Do not add documentation or other unrequested artifacts. The user decides when docs are created.
