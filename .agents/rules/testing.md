# Testing Rules

These rules apply to all test changes.

## Full Verification

From the repository root run `./scripts/check.sh`. It runs `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace`.
Run it after every completed change; skip it only when the user explicitly waives testing.

Rust unit tests live beside the code in `#[cfg(test)]` modules; crate-level integration tests
live in a crate's `tests/` directory. The skeleton currently has no tests.

## Approved test tools

- Built-in `cargo test` harness plus `tokio::test`.
- Parameterized tests: `rstest` 0.29.1.
- HTTP client tests: `wiremock` 0.6.5; never call live platform APIs in tests.
- PostgreSQL integration tests: SQLx integration tests against a real Postgres; do not fake
  database semantics. Set `INSIGHT_TEST_DATABASE_URL` to a Liquibase-migrated database and
  run the ignored repository tests with `-- --ignored`.
- Do not add another test framework, assertion library, or mocking framework without a decision.

## Required Coverage

- Add or update tests for every behavior change. A bug fix must include a regression test that
  demonstrates the failure.
- Do not weaken, delete, or skip a test merely to make a build pass.
- Treat smoke tests and context-loading tests as wiring checks, not as coverage for application
  behavior.
- Cover the failure paths of boundaries: invalid input, missing resources, conflicts, and
  permission denials.

## Test Design

- Mirror the production module structure in the test tree and name test files after the unit
  under test.
- Name tests after the behavior and condition, not after the implementation.
- Prefer a plain unit test when the unit can be isolated. Use integration tests when the subject
  is wiring, persistence, or protocol behavior.
- Use the project's established test framework and assertion library; keep one style across the
  suite.
- Keep tests deterministic and independent. Do not depend on execution order, wall-clock time,
  shared mutable files, or a live network.
- Do not use sleep-based waiting. Use the project's async test facilities or await observable
  conditions.
- Integration tests run against real dependencies (for example the project's database) when only
  that dependency provides the semantics under test; do not substitute an in-memory fake for
  behavior the production system defines.
- Tests must not weaken security controls: do not disable CSRF protection, TLS verification, or
  authorization checks to make a test pass.

## Assertions

- Assert observable behavior instead of private implementation details.
- Test one logical behavior per test. Multiple assertions are allowed when they describe that
  behavior.
- Assert the specific value or error. Do not use a bare not-null assertion as the only outcome
  check.

## Verification

- Run the project's documented verification command before handing off source, resource, or
  build changes; a focused subset is useful during development but does not replace the full
  suite.
- Report any test that could not run and why. Never present an unexecuted test as passing.

## Task Completion

- Run the repository's documented full verification command after every completed change, before
  reporting the task as done. The command compiles every module and runs every test.
- The verification must pass for the whole repository, not only the modules touched by the
  change. A task is not complete while any module fails to build or any test fails.
- Run it even when the change looks small or only touches documentation.
- Skip the verification only when the user explicitly says testing is not needed for that task.
- Report the command that was run and its result. If it cannot run, say why, and do not report
  the task as complete.