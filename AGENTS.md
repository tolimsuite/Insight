# Repository Instructions

## Scope

These instructions apply to the entire repository.

## Project

- Insight is a live room monitoring system. The backend is written in Rust.
- The repository is backend-only for now. Do not add a frontend, deployment stack,
  documentation, or extra service processes without explicit user approval.
- The project is in its skeleton stage. Existing crates and module placeholders record
  intended boundaries; they are not completed functionality. Do not assume behavior that
  has not been implemented.
- When a structural decision is made, record it here and keep the rules aligned.
- The workspace version is defined once in the root `Cargo.toml` (`[workspace.package]`);
  member crates inherit it. Do not hardcode versions elsewhere.

## Workspace

| Path | Responsibility |
| --- | --- |
| `crates/insight-domain` | Domain models and port traits. Pure Rust, no I/O dependencies. |
| `crates/insight-application` | Application use cases and orchestration. |
| `crates/insight-communal` | Infrastructure adapters: persistence, cache, platform collectors, notifications. |
| `crates/insight-control` | HTTP / WebSocket interface layer. Transport only; no business rules. |
| `crates/insight-scheduler` | Background jobs and scheduling. |
| `crates/insight-shared` | Configuration, tracing, IDs, time and shared error types. |
| `apps/insight-apps` | Main entry point. |
| `apps/insight-worker` | Standalone worker entry point. |

## Dependency direction

- `insight-domain` has no internal dependencies and must stay free of database, HTTP, WebSocket, runtime and adapter concerns.
- `insight-application` may depend on `insight-domain` and `insight-shared`.
- `insight-communal` implements domain ports and may depend on `insight-domain` and `insight-shared`.
- `insight-control` and `insight-scheduler` may depend on `insight-application` and `insight-shared`.
- `insight-shared` has no internal dependencies.
- The app crates are composition roots and may depend on the library crates they wire.
- Declare third-party dependencies centrally in the root `Cargo.toml` under `[workspace.dependencies]`; member crates reference them with `dep.workspace = true`.
- Do not introduce a dependency cycle between crates.

## Current decisions

- Rust edition 2024, MSRV 1.85, workspace version 0.1.0; all are declared in `[workspace.package]`.
- `unsafe_code = "forbid"` is a workspace lint. Member crates inherit workspace lints with `[lints] workspace = true`.
- `unused_dependencies` is temporarily allowed in `[workspace.lints.cargo]` because the skeleton declares intended layer dependencies before code exists. Remove that override once real code uses those dependencies.
- No HTTP/WebSocket framework, persistence store, cache, scheduler runtime, or API prefix has been chosen yet. Record the decision here before adding one.
- There is no frontend, deployment stack, or CI workflow yet.
- `docs/` and `.cw_skill/` are git-ignored scratch paths; they do not authorize creating documentation.

## Build and Verification

- Full verification from the repository root: `./scripts/check.sh` — runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
- Useful targeted commands: `cargo check --workspace --all-targets`, `cargo test -p <package>`, `cargo run -p insight-apps`, and `cargo run -p insight-worker`.
- Run the full verification after every completed change; skip it only when the user explicitly waives testing. If it cannot run, say so and do not report the task as complete.
- A passing test run with 0 tests is not evidence of behavior coverage. Do not claim behavior is verified until tests for it exist and pass.

## Rule Loading

Read the rules that apply before changing files:

- `.agents/rules/code-style.md` before writing or changing source code.
- `.agents/rules/dependencies.md` before adding, replacing, or removing a dependency or third-party library.
- `.agents/rules/defensive-programming.md` before writing or changing production or test code.
- `.agents/rules/security.md` before changing authentication, authorization, session, token, or secret-handling code.
- `.agents/rules/authentication-session.md` before changing authentication, session, token, permission, or SSO flow code.
- `.agents/rules/encryption.md` before changing encryption, decryption, hashing, signature, or key-management code.
- `.agents/rules/web.md` before changing HTTP/WebSocket endpoints or request and response types.
- `.agents/rules/api-routing.md` before changing API routes, protocol endpoints, gateway routes, or generated URLs.
- `.agents/rules/database.md` before changing schemas, migrations, storage names, or cache keys.
- `.agents/rules/error-handling.md` before changing error handling or error responses.
- `.agents/rules/frontend-ui.md` before changing frontend UI code, components, styles, motion, charts, or UI dependencies (only once a frontend exists).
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
- Commit on a dedicated branch; create one from the current `HEAD` when on the main branch.
- Do not add documentation or other unrequested artifacts. The user decides when docs are created.
