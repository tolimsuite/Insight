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
| `web/packages/site-ui` | Shared BrainID-aligned design system: theme tokens, light/dark/system theme provider, layout shell, and motion primitives. |
| `web/packages/site-utils` | Shared date/API-error helpers and room overview loaders. |
| `web/apps/visual` | Umi Max + Ant Design monitoring wall for live rooms (dev port 4200). |
| `web/apps/mgt` | Umi Max + Ant Design admin console mounted at `/mgt` (dev port 4300, dev URL `http://localhost:4300/mgt`). |
| `web/e2e` | Playwright end-to-end baseline for the API and the `visual` / `mgt` apps. |
| `web/scripts` | Web version synchronization and workspace verification scripts. |
| `deploy` | Single-container deployment: Docker compose, supervisor, nginx, and environment example. |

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
  `/auth/login/{audience}` URLs and posts `/auth/logout` for the BrainID end-session URL; its
  `./react` entry exports `AuthProvider`/`useAuth` with session refresh, expiry handling,
  focus/visibility rechecks and an `isAdmin` convenience. It relies on the `insight_session`
  cookie and implements no local password login.
- Insight registers one BrainID OIDC application. Set `INSIGHT_OIDC__ISSUER_URL` to its
  app-scoped `/connect/<app-code>` issuer together with one
  `INSIGHT_OIDC__CLIENT_ID` and `INSIGHT_OIDC__CLIENT_SECRET`. BrainID's application
  configuration also requires `logout_notification_url` to be the public Insight API base plus
  `/apis/insight.tolim.cn/v1/auth/logout-notification`. The same application registers
  both frontend callbacks through `INSIGHT_OIDC__USER_REDIRECT_URI` and
  `INSIGHT_OIDC__ADMIN_REDIRECT_URI`; the official Rust SDK derives the application endpoints
  from that app-scoped issuer and builds both audience flows from the shared client. The
  `audience` path segment selects only the
  callback/UI flow, never a role. Do not set separate per-role issuers or client secrets.
  The same app must register the two post-logout redirect URIs from
  `INSIGHT_OIDC__USER_POST_LOGOUT_REDIRECT_URI` and
  `INSIGHT_OIDC__ADMIN_POST_LOGOUT_REDIRECT_URI`. Login stores the ID token hint and access and
  refresh tokens in the server-side session. `/auth/me` introspects the access token with
  BrainID and rotates tokens through its refresh grant; BrainID's `invalid_grant` flushes the
  Insight session, so logging out in BrainID also ends Insight on the next session check.
  BrainID's logout notification is a signed `logout+jwt` POSTed as `application/jwt` to
  `POST /auth/logout-notification`: it is verified against BrainID's global `/connect/jwks`
  public keys derived from the `/connect/<app-code>` issuer (issuer, audience, events claim
  and iat), then every linked Insight session for the `sid` is deleted idempotently by `jti`. `POST /auth/logout` clears the session and returns BrainID's
  end-session URL, which the frontend navigates to. Both frontends share one origin in
  deployment (the admin console lives under `/mgt`), so a host-only session cookie is
  sufficient; set `INSIGHT_SESSION__COOKIE_DOMAIN` to a dotted shared parent only when
  additional Insight hostnames must share the session (browsers reject `Domain=localhost`).
- Login, callback token exchange, ID-token validation, token introspection and logout-token
  verification use the official `brainid-oapi-sdk` crate as a Cargo git dependency from
  `https://github.com/tolimsuite/BrainID.git` pinned to an official tag. Do not add a second
  hand-written OIDC protocol implementation. Only the refresh-token grant stays as a small
  HTTP adapter in `insight-control`, because the SDK does not expose token refresh. The SDK's
  pending-login store is in-memory while durable sessions and logout idempotency remain in
  PostgreSQL, so OIDC login currently assumes the single `insight-apps` process in the
  single-container deployment.
- `user_type` is emitted without the `profile` scope, so the default additional scopes stay
  empty for least privilege. BrainID's password login also leaves the auth-session
  `applications` list empty, so app-scoped authorization
  returns 403 even with an access-policy row; its own OIDC app E2E patches that Redis session
  field to include the app code. Treat that as a BrainID provider blocker, not an Insight
  config workaround.
- `web/apps/visual` and `web/apps/mgt` are Umi Max 4.7.49 + Ant Design 6.7.4 apps. Both use
  `AuthProvider` behind a route guard. Visual starts the `user` sign-in flow and mgt the
  `admin` flow; both use the same OIDC application and client. The `user_type` claim still
  decides access, and all current monitoring endpoints require an admin session. Authenticated
  non-admin users see a forbidden state. The route guard redirects unauthenticated users
  automatically to the API `/auth/login/{audience}` URL, with no click-to-login screen;
  the registered OIDC `redirect_uri` is the frontend route `/auth/callback/{audience}` for
  visual, and `/mgt/auth/callback/admin` for mgt (mgt uses Umi `base: '/mgt'` and
  `publicPath: '/mgt/'`; dev: `http://localhost:4200/auth/callback/user` and
  `http://localhost:4300/mgt/auth/callback/admin`). That page calls `auth.completeLogin` and
  returns to the path remembered in session storage. Umi proxies `/apis` to
  `INSIGHT_API_PROXY_TARGET` (default `http://127.0.0.1:8080`). `AuthProvider` rechecks
  `/auth/me` every 25 seconds and on window focus/visibility; a 401 clears the user and the
  guard goes to BrainID login again. A logout ends the shared server session and BrainID's
  SSO session, so the other frontend sees the change on its next check.
- Both frontends use the BrainID-aligned `@insight/site-ui` design system: warm neutral
  surfaces, one orange accent, light/dark/system themes persisted under `insight-theme`, and
  the shared `SiteLayout` shell (`layout="side"`, fixed 240px sider, no desktop top header,
  56px mobile header, rounded workspace surface, and ThemeToggle/user menu in the sider
  footer). `visual` uses this shell for its live console at `/` and `/rooms/:id`. The sider's
  collapse control shrinks it to a 64px icon rail. Its `menuContentRender` holds equal-width
  `全部` / `直播中` / `未直播` / `暂无观测` tabs (count badges), search, and the room list.
  The collapsed rail keeps the same four filters in a plain menu-style filter-icon dropdown
  above the room icons. Its 36px circular targets with centered 16px icons match the shared
  menu; the active room uses the orange accent-soft background and accent text, with no count
  badge or status dot on the rail.
  On wide screens the live view is a fixed, non-scrolling 9:16 portrait stage at the left of
  a viewport-height console; only the right details pane scrolls. It holds a single compact
  responsive summary card (`直播间详情`) with a top line pairing the live tag, platform /
  room / monitor status, and host-live state + primary face-box count with 查看详情 in the
  card header. A hairline separates a bottom row of viewer-count and live-duration metrics
  from compact session/snapshot/recording counters. Detailed timestamps, session IDs, update
  time, and polling interval are intentionally omitted from the summary so the lower area of
  the pane holds the recording replay card; both rows wrap naturally on narrow widths.
  Narrower viewports stack the same 9:16 stage above the details and resume normal page scroll.
  While a room is open, its current monitoring status is polled every second (paused when the
  document is hidden);
  viewer count and live state feed the summary and matching sidebar row, and the elapsed time
  renders `HH:MM:SS` from a one-second tick so it advances without a detail refresh.
  A history drawer shows recent live sessions, snapshots, recording runs, and host-live alerts.
  Below the summary, the `回放与历史录制` card has a date selector and a recording timeline:
  the bar spans the date's ready-segment coverage, paints recorded ranges over hatched gaps,
  previews the timestamp under the pointer, and on click or drag seeks to the nearest ready
  segment at that timestamp (including the offset within that segment). The ruler shows five
  evenly spaced HH:MM ticks, and the playhead follows playback. The first ready segment of the
  selected date is selected without autoplay; selecting a segment starts playback, and a
  finished segment continues to the next ready segment (arrow keys move between segments).
  Hovering, keyboard-focusing, or dragging shows the time preview bubble; dragging also shows
  松开定位 and commits on release. The card header has a Segmented switch 全天 / 分片. 全天
  shows the continuous date timeline, with a 9:16 playback stage at the left below it and a
  全天观看热度 chart filling the rest of that row. The chart plots per-minute peak viewers
  (filled line) and mean viewers (dashed line) over the same time axis as the timeline, with
  a thin green 主播在席 ribbon from host-live transitions and clickable Top 3 peak chips that
  seek playback. Hovering or dragging either the chart or the timeline shares one time
  preview (chart tooltip plus timeline bubble); clicking or dragging the chart seeks to the
  nearest ready segment, and the chart is keyboard-operable with minute steps and Enter to
  seek. It counts viewer snapshots only and never plots danmaku. 分片 swaps the timeline for a
  paginated 分片列表 table beside the stage. Its 第 N 段 ordinal is the chronological index in
  the day's ready segments (not the server's per-run sequence), and rows share the same selection and
  playback state: clicking a row starts that segment, auto-advance continues chronologically
  and follows the page. The table shows eight rows per page, or five on viewports shorter
  than 950px, and the timeline caption shows the selected segment range and 最新录制至
  HH:MM:SS. The card's refresh reloads its data, while the page refresh reloads and resets it
  to the newest date.
  The heavier detail/overview refresh still runs every 15 seconds and `/` redirects to the
  first live room when present.
- Frontend data-load failures are surfaced through Ant Design global `notification`
  (the per-app `useErrorNotification` hook: stable key, optional retry action, cleared when
  the error resolves). Do not render inline error/warning `Alert` banners; informational
  disabled/empty states remain inline.
- `mgt` is served under `/mgt` and currently provides a dashboard (`/mgt/dashboard`), room
  list with create/edit/delete (`/mgt/rooms`), room detail (`/mgt/rooms/:id`), operations
  (`/mgt/operations`) with outbox/inbox tables, dead-letter inspection, and replay, plus
  system settings (`/mgt/settings`) for
  object-storage configuration. It uses the shared `SiteLayout` shell and `PageContainer`
  from `@insight/site-ui`. All of these are behind the admin guard.
- `@insight/site-ui` owns the shared BrainID visual language: `tokens.css` semantic variables,
  Ant Design 6 theme configuration, `SiteThemeProvider` (which sets `<html data-theme>`),
  `ThemeToggle`, `SiteLayout`, `PageContainer`, and CSS-based `AmbientGlow`, `PageTransition`,
  `Reveal`, and `Cascade` primitives with reduced-motion handling. Apps consume these exports
  instead of defining local themes or duplicating layout chrome.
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
- Room management is admin-only and lives under `/rooms`. The add form parses a numeric
  Douyin `web_rid` from a `https://live.douyin.com/<web_rid>` URL into `platform_room_id`
  and rejects a mismatch; `platform_room_id` is immutable after creation. OIDC login starts at
  `/auth/login/{audience}`; the frontend callback page at `/auth/callback/{audience}` (admin
  under `/mgt/auth/callback/admin`) calls the API callback at the same suffix under the API
  prefix, and the protected `/auth/me` and
  `/auth/logout` routes use the session. Authentication and admin checks are applied
  centrally in `insight-control` middleware. See `.agents/rules/authentication-session.md`.
- The monitoring scheduler polls enabled rooms at each room's configured interval through the
  Douyin live-status probe. It records snapshots and opens or closes live sessions from the
  observed state. Admins can read the current status, snapshot history and live sessions at
  `/rooms/{id}/live-status`, `/rooms/{id}/snapshots` and `/rooms/{id}/live-sessions`.
  `GET /rooms/{id}/viewer-heat?from=&to=` aggregates live snapshots with viewer counts into
  UTC-minute buckets (max/mean viewer count and sample count) and folds host-live transition
  alerts into clipped host-present windows; the range must be 48 hours or shorter. It reads
  existing data and returns no danmaku counts.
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
- Object-storage settings are managed in mgt at `/settings` through
  `GET /settings/object-storage`, `PUT /settings/object-storage`, and
  `POST /settings/object-storage/test` (all admin-only). The effective configuration comes
  from immutable `insight_storage_profiles` rows selected by `insight_storage_settings`; the
  startup `storage` environment values are the fallback until the first save. Credentials are
  write-only in the API, must be omitted or blank to keep the current values, and are encrypted
  at rest with the XChaCha20-Poly1305 `CredentialCipher` using `credentials.master_key`
  (`INSIGHT_CREDENTIALS__MASTER_KEY`, 64 hexadecimal characters). A valid key is required to
  save profiles and to decrypt them later; without a configured key the pre-save environment
  fallback remains readable and saves return 503
  `SETTINGS_ENCRYPTION_KEY_NOT_CONFIGURED`. Every recording segment pins its
  `storage_profile_id`; new uploads resolve the active profile while playback, retry, retention,
  and analysis resolve the segment's own profile. The first save also creates a profile from the
  startup environment settings and binds any legacy `NULL` segment bindings before switching.
  Profiles are immutable; the connection test performs a write-read-delete probe and does not
  persist the candidate.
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
  Offline host-present summaries use these host-face matches. Real-time host presence is the
  separate face-box-only path below and does not compare identities.
  Offline model files are local configured artifacts pinned by SHA-256; analytics is
  disabled by default. Do not add a Python sidecar. The realtime YuNet face-box path uses the
  built-in `ort` ONNX Runtime environment and has no system OpenCV or pkg-config dependency.
- Real-time host-live detection is mandatory and always enabled (no `realtime.enabled` opt-out) and is face-box-only; startup fails if the bundled YuNet detector cannot initialize. It
  runs the official OpenCV Zoo YuNet `2023mar` ONNX model bundled in
  `insight-communal/assets` (MIT license, pinned SHA-256 test) with the built-in `ort` ONNX
  Runtime through `YuNetFaceDetector`; it needs no system OpenCV, pkg-config, user-supplied
  model path/hash, `analytics.enabled`, person/embedding models, or host-face enrollment. The scheduler leader starts one sampling task per live
  session, decodes live frames with embedded `ffmpeg-next` every `sample_interval_secs`,
  detects face boxes on blocking threads with `YuNetFaceDetector`, and confirms
  `host_present` after `present_confirmations` consecutive samples with at least one face box
  or `host_absent` after `absent_confirmations` samples without. Inference errors are not
  counted as absence. Initial absence emits no transition alert; an ended live session
  confirms absence and emits `host_live_ended` only when the state was present. State and
  alerts live in migration 0.7.0 tables; admins read `GET /rooms/{id}/host-live` and
  `/rooms/{id}/host-live-alerts`. Legacy person/match fields remain for API compatibility;
  the face-box-only sampler stores the detected face-box count in
  `lastMatchedFaces`/`matchedFaces` and leaves person counts empty or zero. A generic JSON
  webhook (`realtime.webhook_url`) receives transition alerts with bounded attempts and
  timeout; alerts remain stored if no URL is configured. Never log the webhook URL. When the
  host-live endpoints defensively answer `HOST_LIVE_DISABLED` (only reachable in partial test
  wiring, never in production where the service is mandatory), the visual live console and mgt
  room detail remember that state and stop re-requesting them on later polls; the visual sidebar
  and mgt dashboard share the same guard in `@insight/site-utils`. Migration 0.8.0 stores the latest normalized face boxes in
  `insight_host_live_state.last_face_boxes` (JSONB); `GET /rooms/{id}/host-live` returns
  the largest YuNet face box as the primary host face in `faceBoxes`. The visual live
  console polls host-live every 500 ms while the room is live and draws the box over the video
  on the actual `object-fit: contain` content rect (transform transitions; it holds the last
  box for up to 2.5 s across a single-frame miss unless the state is `host_absent`, and hides
  once the sample is older than 6 s).
- `GET /rooms/{id}/live-stream` is an admin-only read that resolves the current FLV URL from
  the existing `LiveStreamProvider`, returns `LIVE_STREAM_UNAVAILABLE` (409 offline, 502
  provider failure) without leaking provider details, and sends `Cache-Control: no-store`.
  Visual plays the URL with `mpegts.js` 1.8.2; signed media URLs must never be logged.
- `crates/insight-engine` is a standalone copied workspace (`mesio`, `danmaku`, `strev` CLIs plus
  `core/*` supporting crates copied from rust-srec). Insight consumes `platforms-parser`,
  `danmaku`, `mesio-engine` and related crates through path dependencies declared in the root
  `[workspace.dependencies]`; copied manifests are adapted to explicit lint/dependency fields
  because Cargo resolves their workspace inheritance against the Insight root.
- `Platform` supports Bilibili, Douyin, Douyu, Huya, Twitch, TikTok, SOOP, Bigo, Acfun, PandaTV,
  Picarto, RedBook, TwitCasting, Weibo and Streamlink fallback (migration 0.13.0). The generic
  `MultiPlatformLiveProbe` and `MultiPlatformDanmakuSource` adapt `platforms-parser` to the
  `LiveStatusProbe`/`LiveStreamProvider`/`DanmakuSource` ports; unsupported danmaku platforms fail
  with a clear error.
- Four-level configuration (global → platform/template → room) with templates, weekly/cron/
  category recording schedules, saved proxies, platform accounts/pools, concurrency and rate-limit
  settings is stored in migration 0.14.0 tables (`insight_config_*`, `insight_proxy`,
  `insight_platform_account`, `insight_recording_schedule`) and exposed under `/config/*`. Saved
  proxy passwords and account cookie/token/refresh_token values are sealed with
  `CredentialCipher` (`enc:v1:` prefix) when the master key is configured, with legacy plaintext
  read fallback. The scheduler resolves effective config per room to apply poll intervals,
  `recording_enabled`, and assigned schedules before starting/stopping recording. Platform
  probes, stream resolution, and danmaku resolve the configured account pool and proxy route,
  cache route-specific HTTP clients, enforce per-connection token-bucket limits, honor
  `Retry-After` pauses (clamped 1..=900s), and publish a `platform_rate_limited` notification.
- Notifications (migration 0.15.0) support Webhook, Email, Feishu and DingTalk channels with
  priority/language/subscription filtering, event log, delivery records, bounded retry and
  per-channel circuit breaker; admin routes live under `/notifications/*` and a 5-second dispatch
  loop runs in `insight-apps`.
- Enhanced danmaku (migration 0.16.0) stores message kind/sender/gift/superchat/guard metadata,
  exports Bilibili-compatible XML, merges segmented XML, converts to ASS via the copied `danmaku`
  crate, computes timeline/active-viewer/high-energy/top-word/gift statistics, and tracks 5-minute
  reconnect outages. Admin routes are under `/rooms/{id}/danmaku/{export,ass,statistics}`; visual
  renders live/replay danmaku overlays with persisted settings, blocking, duplicate merging and a
  replay heat bar.
- Post-processing workflows (migration 0.17.0) implement DAG validation/execution, operation
  presets, recipes, three trigger stages (`segment`, `paired_segment`, `session_complete`), task
  queue/progress and processors for remux/transcode (CPU + GPU encoder mappings), lossless merge,
  thumbnail, audio extract, ZIP/tar.gz archive, metadata, danmaku→ASS, ASS burn-in, copy/move,
  STRM, delete and command execution. Processors shell out to configurable `ffmpeg`/`ffprobe`
  paths; recording itself stays on embedded FFmpeg. Admin routes live under `/workflows` and
  `/workflow-tasks`.
- Recording engines (migration 0.18.0) are selectable between Mesio (in-process FLV/HLS/DASH with
  fix pipelines, DRM key config, raw mode, split/CDN/refresh settings) and the existing embedded
  FFmpeg recorder. Engine configuration profiles are resolved per room at runtime and passed to
  the session recorder; direct downloads resolve profile scopes with `direct_download: true`.
  Direct FLV/HLS/DASH downloads run through a queued worker with protocol probing, output
  templates, disk write gate and `/engines/*` + `/direct-downloads/*` admin routes. Workflow
  operation preset and recipe CRUD are exposed at `/workflow-presets` and `/workflow-recipes`.
- The frontend now includes the visual live console with danmaku overlay/settings and recording
  replay; mgt has dashboard, rooms, room detail (including danmaku export/ASS/stats), endpoints,
  employees, operations, storage settings, configuration center, notifications, workflows,
  downloads and engine settings pages. There is no CI workflow yet.
- Deployment follows BrainID's single-container model: the root `Dockerfile` builds both Umi
  frontends and the two Rust binaries; `deploy/docker-compose.yml` defines one `insight`
  service. `deploy/supervisord.conf` runs `insight-apps`, `insight-worker`, and nginx inside
  that container. Nginx serves `INSIGHT_VISUAL_DOMAIN` with visual at `/` and the mgt build
  under `/mgt` and `/mgt/`, proxies `/apis/` to `127.0.0.1:18080`, and exposes 8080 (or
  optional 8443 TLS with certificates from `deploy/certs/`). PostgreSQL, Redis, RabbitMQ,
  object storage, and OIDC
  stay external; load a Liquibase-migrated database before first start. Realtime YuNet uses
  the built-in `ort` ONNX Runtime environment (no system OpenCV or libopencv-dev). Register
  the user callback/post-logout URLs and the admin callback
  `https://<domain>/mgt/auth/callback/admin` plus post-logout `https://<domain>/mgt/` in
  BrainID; set `INSIGHT_SESSION__COOKIE_DOMAIN` only when additional Insight hostnames must
  share the session. Persistent local data is under `/data`. Use `deploy/.env.example` as the
  deployment configuration template.
  The 1Panel variant uses `deploy/docker-compose-1panel.yml` on the external
  `1panel-network`, pulls the registry image, publishes `${INSIGHT_HTTP_PORT:-18080}:8080`,
  and uses `deploy/.env.1panel.example` for its DB/broker/OIDC variable names.
- Endpoint/employee device management and agent ingestion live in migration 0.11.0 tables
  `insight_employee`, `insight_endpoint_device`, `insight_endpoint_event`,
  `insight_endpoint_screenshot`, and `insight_endpoint_command`; migration 0.12.0 adds
  nullable `brainid_user_id`, `email`, `phone`, and `status` to `insight_employee` with unique
  `uq_insight_employee_brainid_user_id`. Agents call `/agent/register` (enrollment token
  `endpoint.enrollment_token`, `INSIGHT_ENDPOINT__ENROLLMENT_TOKEN`; empty disables
  registration with `ENDPOINT_ENROLLMENT_DISABLED`) and device-authenticated
  `/agent/heartbeat`, `/agent/control`, `/agent/commands/{id}/result`, `/agent/events`, and
  `/agent/screenshots` with `Authorization: Bearer <deviceToken>` (64 lowercase hex; only the
  SHA-256 hex hash is stored, rotated on re-registration). Device auth is applied centrally by
  the `require_device` middleware; admin routes under `/employees` and `/endpoint-devices`
  require the admin session. `GET /employees` is read-only: it lists live BrainID directory
  users through the BrainID Open API using top-level `brainid.*` settings
  (`INSIGHT_BRAINID__*`; `openapi_base_url` is an origin falling back to the OIDC issuer
  origin, client credentials fall back to `oidc.*`, timeout 1..=60 seconds; the BrainID app
  needs Open API scope `directory:read`) and upserts them into `insight_employee` by
  `brainid_user_id` preserving local ids for binding. Local employee create/update/delete
  routes are removed; missing configuration returns 503 `BRAINID_DIRECTORY_NOT_CONFIGURED`
  and provider failures return 502 `BRAINID_DIRECTORY_UNAVAILABLE`. Each device has
  one-to-one employee or room binding (or unbound), a versioned capture policy (`policy`
  JSONB, `policy_revision` incremented per patch; domain rules are normalized/deduplicated:
  `domain_policy_enabled`, `blocked_domains`, `allowed_domains`), and `online` is computed
  from `last_seen_at` within `endpoint.offline_after_secs`. Commands created by admins are
  `message`, `start_recording`, and `stop_recording`; `capture_snapshot` creation is rejected
  while legacy stored rows still parse. Screenshot uploads store decoded JPEG/PNG bytes in
  `insight_endpoint_screenshot.bytea` and must be `recording_frame` with non-empty
  `recording_id` (legacy `snapshot` rows remain readable/listable), with idempotent
  `(device_id, frame_id)` uploads, size limit `endpoint.max_screenshot_bytes`, and admin
  content reads send `Cache-Control: private, no-store`. Events deduplicate by
  `(device_id, event_id)` and commands move `pending -> delivered -> succeeded/failed`.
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
- Container verification: copy `deploy/.env.example` to `deploy/.env`, then run
  `docker compose config` from `deploy/`. `docker compose build` builds the root `Dockerfile`
  (both frontends and both Rust binaries); `docker compose up -d` needs the external
  PostgreSQL with migrations, RabbitMQ, and OIDC settings configured. For 1Panel, copy
  `deploy/.env.1panel.example` to `deploy/.env` and run
  `docker compose -f docker-compose-1panel.yml config` from `deploy/`.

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
