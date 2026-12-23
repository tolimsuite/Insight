# Messaging Rules

These rules apply to RabbitMQ producers and consumers.

## Stack

- Broker: RabbitMQ (AMQP 0-9-1), client: lapin 4.13.0. Do not add another broker or client.
- Use durable exchanges and queues, persistent messages, publisher confirms, and manual
  acknowledgements. Acknowledge after the handler succeeds.
- Consumers must be idempotent: deliveries are at least once. Deduplicate by message id or a
  stable domain key.
  An unexpired unfinished inbox claim must be deferred for a recheck, not acknowledged as an
  already-completed duplicate; otherwise a redelivery after a consumer crash loses the work.
- Retry with bounded backoff; after the retry limit send the message to a dead-letter
  exchange/queue. Do not retry forever or discard poison messages silently.

## Message contract

- Every message envelope includes `message_id` (UUID), `type`, `schema_version`, `occurred_at`
  (UTC), optional `trace_id`, and `payload`.
- Keep event names and routing keys stable; use lowercase dotted names such as
  `insight.recording.segment_created`.
- Define payload structs with serde; include the schema version when the shape changes.
  Unknown or invalid messages go to the dead-letter path.
- Log message ids and types, never full payloads or secrets.

## Reliability

- Publish domain events through a transactional outbox: write an outbox row in the same
  database transaction as the state change; a relay publishes it to RabbitMQ.
- Do not publish inside the database transaction or use the broker for synchronous
  request/response.
- Declare exchanges, queues, bindings, retry and DLQ topology in one place; do not create
  ad-hoc queues from handlers.
- Use one queue per consumer role; do not share a work queue between unrelated consumer types.
- Admin-only operations endpoints may inspect delivery state: outbox/inbox summaries and pages
  come from PostgreSQL; dead-letter inspection uses manual-ack `basic_get` and requeues every
  inspected delivery so nothing is consumed. Bounded dead-letter replay republishes only valid
  envelopes to the main exchange with publisher confirms, then acknowledges the DLQ delivery;
  invalid payloads stay queued. Replay is the only direct-publish path outside the outbox relay.
  Never log full DLQ payloads; the API exposes them only to authenticated admins.
