# Code Style Rules

These rules apply to all Rust source code in the repository.

## Structure

- Organize code by feature. Do not create catch-all `util`, `common`, or `misc` modules; share
  code only after a second concrete use and give it a narrowly named home.
- Keep transport, application, domain, and persistence concerns in the layers defined in
  `AGENTS.md`. Handlers handle transport concerns; transaction boundaries belong to the
  application layer.
- Keep domain types free of transport and persistence types. `insight-domain` must not depend
  on I/O, HTTP, database, runtime, or adapter crates.
- Keep mutable state out of shared singletons.
- Do not add new empty modules, packages, or directories. The doc-only module placeholders that
  already exist in the skeleton mark the planned boundaries and must be replaced by real code as
  features land.

## Naming

- Use intention-revealing names. Prefer a rename over a comment that explains a poor name.
- Use English for identifiers, comments, and commit messages across the repository.
- Name files, types, and functions after what they represent or do, not after the layer that
  contains them.
- Crate names carry the `insight-` prefix. Types and modules inside a crate do not repeat it:
  use `Configuration`, not `InsightConfiguration`.

## Code

- Prefer immutability. Build types that make illegal states unrepresentable: newtypes, enums,
  and validating constructors.
- Keep functions small and focused on one level of abstraction.
- Prefer explicit code over clever code.
- Do not use a sentinel, null-like default, or empty value to stand in for absence or failure.
  Use `Option` or `Result` only when absence or failure is a real outcome.
- Use the standard library's date and time types; store and transmit timestamps in UTC with an
  explicit offset or zone.
- Do not leave dead code, unused parameters, or commented-out code. Delete it; version control
  keeps the history.
- Propagate errors with context; never swallow errors or discard their causes.
- Use the project's logging facility; do not print to standard output or standard error in
  production code.
- Unsafe code is forbidden by the workspace lint. Do not override it without an explicit
  decision recorded in the repository.
- Follow `.agents/rules/comment.md` before adding any comment.

## Formatting

- Run `cargo fmt --all` and follow the committed `rustfmt.toml`. Clippy runs as part of
  `./scripts/check.sh`.
- When tooling does not settle a style question, match the surrounding code.
- Do not reformat or rename unrelated code.

## Dependencies

- Add a dependency only for a concrete, present need. Do not add a second library for a
  capability the standard library or an existing dependency already provides.
- State why a new dependency is required in the change description.
- Declare dependency versions once in the root `Cargo.toml` under `[workspace.dependencies]` and
  reference them with `dep.workspace = true`.
