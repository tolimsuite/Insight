# API Routing Rules

These rules apply to every HTTP endpoint, protocol endpoint, gateway route, and generated URL.

## Status

No API prefix or version has been fixed yet. Choose one versioned prefix and record it in
`AGENTS.md` before adding the first business route. The API version is independent of the
workspace package version in `Cargo.toml`.

## Prefix and Versioning

- Every business API route must start with the project's configured API prefix and version.
- The project version has a single source of truth in the build or version configuration. Do not
  hardcode the version or the full prefix anywhere else.
- Derive the complete prefix once as a shared constant and reference that constant from handlers,
  configuration, and generated URLs.
- Do not expose an unprefixed alias for a business route.
- Generated URLs — discovery documents, redirects, metadata, callback and logout endpoints, and
  gateway routes — must use the same prefix.
- A version bump is a contract change: do not silently change paths under an existing version.

## Path Design

- Use lowercase kebab-case path segments and plural nouns for resources.
- Model resources as paths and operations as HTTP methods. Avoid verbs in paths for standard
  create, read, update, and delete operations.
- Use query parameters for filtering, sorting, and pagination; do not encode them as path
  segments.
- Keep identifiers opaque in paths; do not expose internal storage keys when a public identifier
  exists.

## Gateway

- Gateway business routes may only expose paths under the versioned prefix.
- Do not add rewrite or strip-prefix aliases that expose an unprefixed API path.
- Health checks, metrics, API documentation, static resources, and protocol discovery documents
  may remain outside the prefix; keep the exemption list explicit and change it only with an
  explicit rule change.

## Enforcement

- Enforce the prefix in one place — routing configuration, interceptor, or filter — so a
  misconfigured handler cannot serve an unprefixed business route.
- Update tests and generated clients when routes change.
