# Dependency and Library Rules

These rules apply whenever a dependency or third-party library is added, replaced, or removed.

## Approved Selection

- The approved stack and versions are recorded in `.agents/rules/tech-stack.md`; the exact
  versions actually in use live in the root `Cargo.toml` `[workspace.dependencies]`. Update
  both together.
- Use one library per concern. Do not add a second library for a capability already provided by
  the standard library, the platform, or an approved dependency.
- Prefer the approved library even when another library is more familiar.
- Do not import or expose a vendor SDK's bundled JSON, HTTP, logging, or utility libraries in
  application code; use the project's approved abstractions instead.
- Test-only dependencies follow the same approval rule. Integration tests should use the same
  dependency the production system uses when the test depends on that dependency's semantics.

## Governance

- Do not add a library outside the approved list without an explicit rule change recorded in the
  repository.
- State the concrete need for a new dependency in the change description.
- Declare versions once in `[workspace.dependencies]`. Member crates must reference workspace
  entries with `dep.workspace = true`; do not pin versions in individual crate manifests.
- Keep path dependencies for workspace crates in the same `[workspace.dependencies]` table.
- Commit `Cargo.lock`; do not edit it by hand. Cargo updates it when the workspace manifest
  changes.
- Before adding a dependency, confirm the standard library does not already provide the
  capability, and state why the existing options are insufficient.
