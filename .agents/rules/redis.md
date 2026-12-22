# Redis Rules

These rules apply to Redis usage.

## Client and scope

- Use the `redis` 1.8.5 crate with Tokio support. Do not add another Redis client.
- Redis is for ephemeral state only: read caches, rate-limit counters, short-lived locks and
  live-status pub/sub. Durable records belong in PostgreSQL.
- Redis is not a message broker. Asynchronous work goes through RabbitMQ
  (`.agents/rules/messaging.md`).
- Do not store OIDC tokens in Redis. Sessions remain in the PostgreSQL session store.
- Redis connection settings come from configuration; never hard-code a URL or credentials.

## Keys and lifetime

- Prefix every key with `insight:`, followed by a service and entity; keep segments lower snake
  case.
- Include a payload schema version when the value shape can change.
- Every key must have an explicit TTL. Persistent state belongs in the relational database.
- Do not use keys without the namespace or unbounded collections.
- A cache miss must be safe: the source of truth is PostgreSQL.

## Locks and counters

- For distributed locks use `SET key token NX PX ttl`. Release only when the stored token
  matches, through a Lua script or atomic compare-and-delete. Renew before expiry when the
  operation is long.
- A lock must always have a finite TTL and a unique owner token.
- Rate-limit counters use atomic `INCR` with a TTL; do not use read-modify-write races.
- A lock or cache failure must be logged; never silently grant a lock or bypass a required
  limit.
