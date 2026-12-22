# Logging Rules

These rules apply whenever code writes a log statement.

## Facility

- Put the shared logging setup in `insight-shared` (the placeholder is `src/telemetry.rs`).
  Choose one logging or tracing library and use it through that module; do not add a second.
- Do not use `println!`, `eprintln!`, or `dbg!` for logging in application code. The current
  skeleton entry points are placeholders and must move to the shared logging facility as soon
  as real startup code is added.
- Use structured fields for correlation data instead of building strings. Write log messages in
  English and keep event names stable.

## Levels

- ERROR: a failure that prevented the requested outcome and needs operator attention.
- WARN: a recoverable anomaly or a degraded path that still completes.
- INFO: security-relevant and lifecycle events such as startup, shutdown, and configuration
  changes.
- DEBUG: diagnostic detail, disabled by default, and never the only trace of a failure.
- Do not log expected control flow at WARN or ERROR.

## Format

- Write one declarative line per event. No banners, separators, or multi-line messages.
- Build structured event detail with the project's logging helper; render operation, target, and
  outcome as fields instead of concatenated prose.
- Do not concatenate strings or call `to_string()` to build a message just to pass data.
- Pass the error as a field while preserving its source chain. Do not embed stack traces in the
  message.

## Content

- Never log secrets, tokens, passwords, session identifiers, full request or response bodies,
  or personal data that operations do not require.
- Live chat messages, viewer identifiers, stream keys, and signed stream URLs are sensitive.
  Log them only as required by an approved operational need.
- Log identifiers such as `traceId`, `roomId`, and `taskId` as structured correlation fields,
  not embedded in prose.
- Log a failure once, in the layer that handles it. Do not log and rethrow.
- Include what an operator needs to act: operation, target identifier, and outcome.

## Correlation

- Correlation fields come from the project's request context through the shared logging
  utilities.
- Keep the standard correlation keys in one place. Do not invent ad-hoc keys; extend the shared
  key definition instead.

## Configuration

- Shared logging defaults live in `insight-shared`; reference that setup instead of redefining
  the filter or format per app.
- `RUST_LOG` in `.env.example` is the local filter setting. Keep the documented environment
  names in one place.

## Prohibited

- `println!`, `eprintln!`, and `dbg!` in production paths.
- Logging inside tight loops without sampling or aggregation.
- Logging request headers or cookies at INFO or below.
