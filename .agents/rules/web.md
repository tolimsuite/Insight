# Web Rules

These rules apply to HTTP handlers, request and response types, and their mapping.

The approved HTTP/WebSocket stack is Axum 0.8 with tower-http middleware. Transport lives in
`insight-control`; business rules stay in `insight-application`.

## Handler Role

- A handler binds the request, validates it, calls one application service, and maps the result
  to a status code and response body. Nothing else belongs in it.
- Do not branch on business state, call a repository directly, open a transaction, or reference a
  persistence type in a handler.
- Keep transport framework annotations out of domain types.
- Name handler types after their feature and keep them in the feature module.

## Request and Response Types

- Define request and response types as dedicated, immutable transport types.
- Do not accept or return untyped maps, arbitrary objects, raw data trees, entities, or domain
  types that carry persistence concerns.
- Do not wrap a successful response in an envelope such as `{"data": ...}`.
- Validate the request at the boundary with the framework's standard validation and let the
  error handler map failures. Do not write manual presence, length, or range checks in the
  handler.
- Apply validation to nested objects and collection elements.
- Use camelCase field names in JSON bodies unless the external contract requires otherwise.
- WebSocket messages obey the same transport types, validation, and error rules as HTTP bodies.

## Status Codes

- A create returns `201` with a `Location` header and the created representation.
- A delete returns `204` with no body.
- A read or update returns `200` with the representation.
- Never return `200` with a `success` flag or an error field.
- Do not set a status code from the handler for a failure; the error handler owns it.

## Collections

- An endpoint that returns stored resources is paginated.
- Accept explicit page and size parameters, cap the size, and return page metadata in the
  response.
- Do not return a bare list from an endpoint that reads storage.

## Review

- For each changed handler, confirm it contains no branch on domain state, no repository call,
  and no persistence type.
- Confirm every response type is a dedicated transport type and every failure path returns the
  shared error envelope.
