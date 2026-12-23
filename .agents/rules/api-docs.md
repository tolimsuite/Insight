# OpenAPI Contract Rules

These rules apply to API documentation and its code generation.

## Generation

- OpenAPI is generated from Rust code, not hand-written. Use utoipa 6.0.0 and utoipa-axum 0.3.0
  for schemas and Axum route annotations.
- Put generated schemas and handlers in `insight-control`; DTOs and the route table must carry
  their utoipa metadata.
- A dedicated crate `crates/insight-api-docs` (the counterpart of BrainID's `api-docs` module)
  owns generation and validation. It contains no business logic.
- The generated contract is committed at
  `api-docs/openapi/v3_0/apis_api_<version>.json` as OpenAPI 3.0.1. The version is the
  workspace package version from `Cargo.toml`.
- `info.title` is `Insight`. Use `servers: [{ "url": "/" }]` and include the fixed
  `/apis/insight.tolim.cn/v1` prefix in every path.
- Do not edit the generated JSON by hand. Change DTOs, route metadata or the generator instead.
- utoipa 6 emits OpenAPI 3.1.0 and nullable `type` arrays. The docs crate owns the
  deterministic normalization to OpenAPI 3.0.1 (nullable schemas and the version string).

## Validation and drift

- Validate the generated contract with `openapi-spec-validator-rs` 0.2.4 in the docs crate.
- Re-generate into a temporary file and fail if it differs from the committed file. Run this
  drift check from `./scripts/check.sh` once the contract exists.
- A route or DTO change must regenerate the contract in the same change.
- After a contract change, also run `bun run openapi:generate` from `web/` and commit the
  updated `web/packages/api-client` output.
- The OpenAPI document is a public contract: a path or schema change without a version bump is
  a breaking change and requires an explicit note.
