# Object Storage Rules

These rules apply to storing recording segments and other large blobs.

## Stack

- Object storage: Apache OpenDAL 0.60.0. The approved providers are Alibaba Cloud OSS, Tencent
  Cloud COS, and Qiniu Cloud Kodo; local development uses MinIO or the filesystem backend.
- Use OpenDAL's `services-oss` feature for Alibaba OSS and `services-cos` for Tencent COS.
  Qiniu Kodo is accessed through its S3-compatible endpoint with `services-s3`; do not invent a
  provider-specific SDK or a separate Qiniu client.
- Select the provider through configuration. Each provider has its own endpoint, region and
  credentials; never assume one provider's defaults work for another.

## Settings profiles

- Administrative storage settings are persisted as immutable rows in `insight_storage_profiles`.
  `insight_storage_settings.active_profile_id` selects the profile for new uploads, and
  `insight_recording_segment.storage_profile_id` pins the profile that uploaded each segment.
  Never delete a referenced profile or rewrite its settings; old segments must still resolve
  their own profile for playback, retry, retention, and analysis.
- Storage credentials are write-only through the admin API and encrypted at rest with
  `insight-shared::crypto::CredentialCipher`. Never echo them in API responses, put them in
  logs, or persist them in plaintext. The startup `storage.*` values are the fallback before
  the first saved profile; on the first save they are captured as a profile that binds
  pre-existing unbound segments before the new active profile is selected.
- The admin connection test performs a server-generated probe write, read, and delete without
  persisting the candidate. It must remain behind the admin guard and must not reveal
  credentials or signed URLs.
- Do not add a provider-specific SDK. Keep all object-storage calls behind the
  `insight-communal` adapter that implements a domain port.
- Bucket, endpoint, region and credentials come from configuration. Never hard-code or log
  them.

## Keys and metadata

- Generate object keys on the server. Use a stable layout such as
  `recordings/<room_id>/<live_session_id>/<segment_id>.<ext>`.
- Never accept a client-supplied path or listing filter as an object key.
- PostgreSQL stores the metadata (bucket, key, byte size, checksum, content type, state). The
  object store holds the bytes; it is not the source of truth for metadata.
- Store `sha256` and content type with each recording object so recovery and verification are
  possible.

## Writes and reads

- The recorder writes to a local temp/spool directory; after finalizing a segment, the recorder
  uploads it through the storage adapter and marks the database record ready only after
  success.
- Do not delete an active segment. Apply retention only to finalized objects.
  Deletion is idempotent: an object that is already missing counts as success. A retention
  deletion marks metadata before removing bytes and records a retryable failure if storage
  deletion fails; do not lose the lifecycle state after deleting the object.
- Failed uploads retain a retry state and are retried with bounded backoff; never lose the
  failure status silently.
- Serve recordings through short-lived signed URLs or an authenticated streaming proxy. Never
  expose the bucket publicly and never log signed URLs.
- Tests use an in-memory filesystem or MinIO; never access the production bucket from tests.
