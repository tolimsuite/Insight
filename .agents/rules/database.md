# Data and Storage Rules

These rules apply to schemas, migrations, storage names, and cache keys.

## Status

- No database, cache, or migration tool has been chosen for Insight yet. Record the decision in
  `AGENTS.md` before adding a persistence adapter.
- Durable state lives behind port traits in `insight-domain`; concrete implementations belong in
  `insight-communal`.
- Migrations live in the root `migrations/` directory.

## Allowed Stores

- Use the project's approved relational database for durable state. Do not introduce another
  database, document store, or key-value store without an explicit rule change.
- Use the project's approved cache for ephemeral state. Do not add another store for the same
  purpose.
- Use the approved database's native syntax and types; do not copy idioms from another engine.

## Schema Changes

- Use the approved migration tool as the only schema source. Do not add a second migration tool.
- Keep one master changelog or entry point and append new changesets as new, forward-only files.
  Never edit a changeset that may already have run.
- Migration files live in `migrations/` at the repository root. Shell scripts, container init
  directories, and manual patches are not schema sources.
- Changesets must be reviewable, deterministic, and safe to run against a populated database.
- Do not add comments to migration files; let the changeset identifiers and keys speak.
- Destructive changes — dropping tables or columns, rewriting data, narrowing types — require an
  explicit plan and an approved backup or rollback path in the change description.

## Naming

- Use lower snake case for table names, column names, keys, and key segments.
- Use plural nouns for tables and apply the project's table prefix if one is defined.
- Name indexes and constraints consistently: `idx_` for indexes, `uq_` for unique constraints,
  `fk_` for foreign keys, followed by the table and column names.

## Modeling

- Enforce referential integrity with foreign keys and index every foreign key column.
- Add an index per real query pattern, not speculatively.
- Store timestamps as timezone-aware values in UTC; do not store dates or times as strings or
  epoch integers.
- Functions, triggers, and stored procedures require an explicit decision; prefer application
  code.

## Cache

- Prefix every key with the `insight:` namespace, followed by the service and entity. Keep key
  segments lower snake case and include the payload schema version when the shape can change.
- Give every key an explicit time-to-live. Persistent state belongs in the relational database,
  not the cache.
- Sessions follow `.agents/rules/authentication-session.md` and the approved server-side session
  store.

## Review

- Confirm the change uses only the approved data and cache stores.
- Confirm every schema change is a migration under `migrations/`, with no ad-hoc SQL files involved.
- Confirm names, keys, indexes, and TTLs follow the conventions above.
- Confirm destructive changes carry a rollback or backup plan.
