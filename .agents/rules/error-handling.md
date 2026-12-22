# Error Handling Rules

These rules define how a failure becomes a response. They apply to transport handlers,
application services, and infrastructure adapters.

## Error Types

- Use `thiserror` for library error enums; `anyhow` is allowed only at app entry points. Do not expose `anyhow::Error` in library APIs.
- Keep shared error types in one location: a base domain error carrying a stable `code`, plus the
  concrete unauthorized, forbidden, not-found, conflict, and validation errors when those
  distinctions exist.
- Write `code` in upper snake case, for example `ORDER_NOT_FOUND`. A code is part of the API
  contract; do not rename one without a migration note.
- Return the most specific domain error. Do not signal failure with a boolean, an `Option` used
  as an error channel, an error field in a success body, or a transport-specific error type.
- Define shared error primitives in `insight-shared`; domain-specific errors belong to
  `insight-domain`. Do not create a second parallel error shape in a transport crate.
- Do not hardcode user-facing error sentences. The project has no message/i18n catalog yet; if
  one is introduced, route every caller-facing message through it and keep all locales in sync.

## Boundaries

- Translate errors to responses in one transport-level error mapper. Do not add error-handling
  blocks to individual handlers.
- Application services return domain errors. Persistence and transport adapters translate
  infrastructure errors into domain errors.
- Map each domain error type to one status code in the boundary handler; services do not choose
  status codes.
- Let unexpected errors reach the boundary handler and become a generic server error. Do not
  catch every error type to turn it into a client error.
- Use `Result` and explicit error types at boundaries; do not use panics for expected failure
  paths.

## Error Body

- Use one error envelope for the whole API, aligned with RFC 9457 Problem Details: `type`,
  `title`, `status`, `detail`, `code`, and `traceId`. Do not define a second error shape.
- Return a `detail` only for client errors, and only text written for the caller. Never return
  the message of an infrastructure error.
- For server errors, return no error message, stack trace, SQL, or internal type name. Return the
  `traceId` and a fixed `title`.
- Do not include `code` and `traceId` in a success body.

## Logging

- Log a failure once, in the boundary handler. Do not also log it in the service.
- Log client errors at `INFO` without a stack trace; log server errors at `ERROR` with the error.
- Include the method, path, `code`, and `traceId`. Do not log request bodies, headers, tokens, or
  credentials. Message text follows `.agents/rules/logging.md`.

## Validation

- Map boundary validation failures to `400` with the field names. Do not repeat those checks in
  the service.
- Keep rules the domain owns out of the request type; validate them in the domain type or the
  service.

## Review

- Confirm there is one boundary handler, one handler per error type, and no error response
  outside the shared envelope.
- For every added error conversion, confirm it translates an error or adds context; otherwise
  delete it.
