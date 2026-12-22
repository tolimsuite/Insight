# Data and Storage Rules

These rules apply to schemas, migrations, storage names, and cache keys.

## Approved stack

- PostgreSQL is the durable store. Use SQLx for queries and pooling; there is no ORM.
- Schema is managed by Liquibase XML changelogs in `migrations/`:
  `migrations/insight-changelog-master.xml` includes versioned `<version>-changelog.xml` files.
  Run the Liquibase CLI (Docker or local Java) outside the Rust process.
- Do not use SQLx migrations (`sqlx::migrate!` or SQLx's migrate feature) and do not add a second
  migration tool.
- Liquibase metadata tables: `insight_changelog_table` and `insight_changelog_lock_table`.
- Table names use the `insight_` prefix. Apply the naming rules below after the prefix.
- Durable state is accessed through `insight-domain` ports; implementations live in
  `insight-communal`.
- Redis is approved for ephemeral cache, counters, locks and live-status pub/sub; follow
  `.agents/rules/redis.md`. Durable state stays in PostgreSQL.
- RabbitMQ is the approved message broker; follow `.agents/rules/messaging.md`.
- S3-compatible object storage through OpenDAL is approved for recording blobs; PostgreSQL owns
  the metadata. Follow `.agents/rules/object-storage.md`.

## Schema Changes

- Append new changesets as forward-only entries in a versioned changelog. Never edit a changeset
  that may already have run; Liquibase checksums make that permanent.
- Every changeSet needs a stable, unique `id` and `author="Insight"`. Do not reuse or rename
  an applied id.
- Use declarative Liquibase changes (`createTable`, `addColumn`, etc.) when the change can be
  expressed that way. Raw `<sql>` is limited to data migrations that need it.
- Changesets must be reviewable, deterministic, and safe to run against a populated database.
- Do not add comments to migration files; let changeset ids and keys speak.
- Destructive changes — dropping tables or columns, rewriting data, narrowing types — require an
  explicit plan and an approved backup or rollback path in the change description.
- The same Liquibase changelog owns the tables used by `tower-sessions`. Do not let a session
  library create schema at startup.

## Naming

- Use lower snake case for table names, column names, keys, and key segments.
- Use plural nouns for tables and apply the `insight_` table prefix.
- Name indexes and constraints consistently: `idx_` for indexes, `uq_` for unique constraints,
  `fk_` for foreign keys, followed by the table and column names.

## Modeling

- Enforce referential integrity with foreign keys and index every foreign key column.
- Add an index per real query pattern, not speculatively.
- Store timestamps as timezone-aware values in UTC; do not store dates or times as strings or
  epoch integers.
- Functions, triggers, and stored procedures require an explicit decision; prefer application
  code.

## Cache and object storage

- Use Redis only for ephemeral state; key naming, TTL and locking rules are in
  `.agents/rules/redis.md`.
- Session state remains in the PostgreSQL `tower-sessions` store; do not mirror sessions into
  Redis.
- Object keys are generated server-side; recording metadata lives in PostgreSQL and bytes live
  in object storage. Follow `.agents/rules/object-storage.md`.

## Review

- Confirm the change uses only the approved data and cache stores.
- Confirm every schema change is a Liquibase changeSet under `migrations/`, with no ad-hoc SQL
  files involved.
- Confirm names, keys, indexes, and TTLs follow the conventions above.
- Confirm destructive changes carry a rollback or backup plan.
