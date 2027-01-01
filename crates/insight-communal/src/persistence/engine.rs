//! PostgreSQL persistence for engine configuration profiles and direct download jobs.

use std::str::FromStr;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::engine::{
    DirectDownloadJob, DirectDownloadProgress, DirectDownloadRepository, DirectDownloadRequest,
    DirectDownloadStatus, EngineConfig, EngineConfigRecord, EngineConfigRepository, EngineKind,
    EngineScope, Protocol,
};
use insight_domain::ports::RepositoryError;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

fn unavailable(error: sqlx::Error) -> RepositoryError {
    RepositoryError::Unavailable(Box::new(error))
}

fn constraint_is(error: &sqlx::Error, name: &str) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.constraint() == Some(name),
        _ => false,
    }
}

/// PostgreSQL-backed engine configuration profiles.
#[derive(Debug, Clone)]
pub struct PostgresEngineConfigRepository {
    pool: PgPool,
}

impl PostgresEngineConfigRepository {
    /// Create a repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct EngineConfigRow {
    id: Uuid,
    name: String,
    scope_kind: String,
    scope_ref: String,
    config: Value,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn engine_config_from_row(row: EngineConfigRow) -> Result<EngineConfigRecord, RepositoryError> {
    let scope = EngineScope::from_parts(&row.scope_kind, &row.scope_ref)
        .map_err(RepositoryError::InvalidData)?;
    let config: EngineConfig = serde_json::from_value(row.config)
        .map_err(|error| RepositoryError::InvalidData(format!("invalid engine config: {error}")))?;
    Ok(EngineConfigRecord {
        id: row.id,
        name: row.name,
        scope,
        config,
        created_at: row.created_at,
        updated_at: row.updated_at,
    })
}

fn engine_config_to_json(config: &EngineConfig) -> Result<Value, RepositoryError> {
    serde_json::to_value(config).map_err(|error| RepositoryError::Unavailable(Box::new(error)))
}

fn map_engine_config_error(error: sqlx::Error) -> RepositoryError {
    if constraint_is(&error, "uq_insight_engine_config_scope") {
        RepositoryError::AlreadyExists
    } else {
        unavailable(error)
    }
}

#[async_trait]
impl EngineConfigRepository for PostgresEngineConfigRepository {
    async fn insert(&self, record: &EngineConfigRecord) -> Result<(), RepositoryError> {
        let config = engine_config_to_json(&record.config)?;
        sqlx::query(
            "INSERT INTO insight_engine_config (id, name, scope_kind, scope_ref, config, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(record.id)
        .bind(&record.name)
        .bind(record.scope.scope_kind())
        .bind(record.scope.scope_ref())
        .bind(config)
        .bind(record.created_at)
        .bind(record.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_engine_config_error)?;
        Ok(())
    }

    async fn update(&self, record: &EngineConfigRecord) -> Result<bool, RepositoryError> {
        let config = engine_config_to_json(&record.config)?;
        let result = sqlx::query(
            "UPDATE insight_engine_config SET name = $2, scope_kind = $3, scope_ref = $4, config = $5, updated_at = $6 WHERE id = $1",
        )
        .bind(record.id)
        .bind(&record.name)
        .bind(record.scope.scope_kind())
        .bind(record.scope.scope_ref())
        .bind(config)
        .bind(record.updated_at)
        .execute(&self.pool)
        .await
        .map_err(map_engine_config_error)?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_engine_config WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn find(&self, id: Uuid) -> Result<Option<EngineConfigRecord>, RepositoryError> {
        let row = sqlx::query_as::<_, EngineConfigRow>(
            "SELECT id, name, scope_kind, scope_ref, config, created_at, updated_at FROM insight_engine_config WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(engine_config_from_row).transpose()
    }

    async fn find_by_scope(
        &self,
        scope: &EngineScope,
    ) -> Result<Option<EngineConfigRecord>, RepositoryError> {
        let row = sqlx::query_as::<_, EngineConfigRow>(
            "SELECT id, name, scope_kind, scope_ref, config, created_at, updated_at FROM insight_engine_config WHERE scope_kind = $1 AND scope_ref = $2 LIMIT 1",
        )
        .bind(scope.scope_kind())
        .bind(scope.scope_ref())
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(engine_config_from_row).transpose()
    }

    async fn list(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<EngineConfigRecord>, RepositoryError> {
        let offset = i64::try_from(offset)
            .map_err(|_| RepositoryError::InvalidData("offset out of range".to_string()))?;
        let rows = sqlx::query_as::<_, EngineConfigRow>(
            "SELECT id, name, scope_kind, scope_ref, config, created_at, updated_at FROM insight_engine_config ORDER BY updated_at DESC, created_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(engine_config_from_row).collect()
    }
}

/// PostgreSQL-backed direct download jobs.
#[derive(Debug, Clone)]
pub struct PostgresDirectDownloadRepository {
    pool: PgPool,
}

impl PostgresDirectDownloadRepository {
    /// Create a repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(sqlx::FromRow)]
struct DirectDownloadRow {
    id: Uuid,
    request: Value,
    status: String,
    resolved_protocol: Option<String>,
    engine: Option<String>,
    progress: Value,
    output_path: Option<String>,
    attempts: i32,
    error_code: Option<String>,
    error: Option<String>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
    updated_at: DateTime<Utc>,
}

fn direct_download_from_row(row: DirectDownloadRow) -> Result<DirectDownloadJob, RepositoryError> {
    let request: DirectDownloadRequest = serde_json::from_value(row.request).map_err(|error| {
        RepositoryError::InvalidData(format!("invalid direct download request: {error}"))
    })?;
    let status = row
        .status
        .parse::<DirectDownloadStatus>()
        .map_err(RepositoryError::InvalidData)?;
    let resolved_protocol = row
        .resolved_protocol
        .as_deref()
        .map(Protocol::from_str)
        .transpose()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
    let engine = row
        .engine
        .as_deref()
        .map(EngineKind::from_str)
        .transpose()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
    let progress: DirectDownloadProgress = if row.progress.is_null() {
        DirectDownloadProgress::default()
    } else {
        serde_json::from_value(row.progress).map_err(|error| {
            RepositoryError::InvalidData(format!("invalid direct download progress: {error}"))
        })?
    };
    let attempts = u32::try_from(row.attempts)
        .map_err(|_| RepositoryError::InvalidData("negative download attempts".to_string()))?;
    Ok(DirectDownloadJob {
        id: row.id,
        request,
        status,
        resolved_protocol,
        engine,
        progress,
        output_path: row.output_path,
        attempts,
        error_code: row.error_code,
        error: row.error,
        created_at: row.created_at,
        started_at: row.started_at,
        finished_at: row.finished_at,
        updated_at: row.updated_at,
    })
}

fn direct_download_json(job: &DirectDownloadJob) -> Result<(Value, Value), RepositoryError> {
    let request = serde_json::to_value(&job.request)
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
    let progress = serde_json::to_value(&job.progress)
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
    Ok((request, progress))
}

#[async_trait]
impl DirectDownloadRepository for PostgresDirectDownloadRepository {
    async fn insert(&self, job: &DirectDownloadJob) -> Result<(), RepositoryError> {
        let (request, progress) = direct_download_json(job)?;
        sqlx::query(
            "INSERT INTO insight_direct_download (id, request, status, resolved_protocol, engine, progress, output_path, attempts, error_code, error, created_at, started_at, finished_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(job.id)
        .bind(request)
        .bind(job.status.as_str())
        .bind(job.resolved_protocol.map(Protocol::as_str))
        .bind(job.engine.map(EngineKind::as_str))
        .bind(progress)
        .bind(&job.output_path)
        .bind(i32::try_from(job.attempts).unwrap_or(i32::MAX))
        .bind(&job.error_code)
        .bind(&job.error)
        .bind(job.created_at)
        .bind(job.started_at)
        .bind(job.finished_at)
        .bind(job.updated_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn update(&self, job: &DirectDownloadJob) -> Result<bool, RepositoryError> {
        let (request, progress) = direct_download_json(job)?;
        let result = sqlx::query(
            "UPDATE insight_direct_download SET request = $2, status = $3, resolved_protocol = $4, engine = $5, progress = $6, output_path = $7, attempts = $8, error_code = $9, error = $10, started_at = $11, finished_at = $12, updated_at = $13 WHERE id = $1",
        )
        .bind(job.id)
        .bind(request)
        .bind(job.status.as_str())
        .bind(job.resolved_protocol.map(Protocol::as_str))
        .bind(job.engine.map(EngineKind::as_str))
        .bind(progress)
        .bind(&job.output_path)
        .bind(i32::try_from(job.attempts).unwrap_or(i32::MAX))
        .bind(&job.error_code)
        .bind(&job.error)
        .bind(job.started_at)
        .bind(job.finished_at)
        .bind(job.updated_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn find(&self, id: Uuid) -> Result<Option<DirectDownloadJob>, RepositoryError> {
        let row = sqlx::query_as::<_, DirectDownloadRow>(
            "SELECT id, request, status, resolved_protocol, engine, progress, output_path, attempts, error_code, error, created_at, started_at, finished_at, updated_at FROM insight_direct_download WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(direct_download_from_row).transpose()
    }

    async fn list(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<DirectDownloadJob>, RepositoryError> {
        let offset = i64::try_from(offset)
            .map_err(|_| RepositoryError::InvalidData("offset out of range".to_string()))?;
        let rows = sqlx::query_as::<_, DirectDownloadRow>(
            "SELECT id, request, status, resolved_protocol, engine, progress, output_path, attempts, error_code, error, created_at, started_at, finished_at, updated_at FROM insight_direct_download ORDER BY created_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
        .bind(i64::from(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(direct_download_from_row).collect()
    }

    async fn list_queued(&self, limit: u32) -> Result<Vec<DirectDownloadJob>, RepositoryError> {
        let rows = sqlx::query_as::<_, DirectDownloadRow>(
            "SELECT id, request, status, resolved_protocol, engine, progress, output_path, attempts, error_code, error, created_at, started_at, finished_at, updated_at FROM insight_direct_download WHERE status = 'queued' ORDER BY created_at ASC, id ASC LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(direct_download_from_row).collect()
    }

    async fn count(&self) -> Result<u64, RepositoryError> {
        let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM insight_direct_download")
            .fetch_one(&self.pool)
            .await
            .map_err(unavailable)?;
        u64::try_from(count)
            .map_err(|_| RepositoryError::InvalidData("negative download count".to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::engine::DirectDownloadRequest;

    #[test]
    fn row_decoding_roundtrips_job_fields() {
        let now = DateTime::parse_from_rfc3339("2026-12-31T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let mut job = DirectDownloadJob::new(
            DirectDownloadRequest::new("https://cdn.example/live/stream.flv"),
            now,
        );
        job.mark_probing(now);
        job.mark_running(now, Protocol::Flv, EngineKind::Mesio);
        job.set_progress(
            DirectDownloadProgress {
                bytes_downloaded: 12,
                total_bytes: Some(24),
                ..DirectDownloadProgress::default()
            },
            now,
        );
        let row = DirectDownloadRow {
            id: job.id,
            request: serde_json::to_value(&job.request).unwrap(),
            status: job.status.as_str().to_string(),
            resolved_protocol: job.resolved_protocol.map(|p| p.as_str().to_string()),
            engine: job.engine.map(|e| e.as_str().to_string()),
            progress: serde_json::to_value(&job.progress).unwrap(),
            output_path: None,
            attempts: job.attempts as i32,
            error_code: None,
            error: None,
            created_at: job.created_at,
            started_at: job.started_at,
            finished_at: job.finished_at,
            updated_at: job.updated_at,
        };
        let decoded = direct_download_from_row(row).unwrap();
        assert_eq!(decoded.id, job.id);
        assert_eq!(decoded.status, DirectDownloadStatus::Running);
        assert_eq!(decoded.resolved_protocol, Some(Protocol::Flv));
        assert_eq!(decoded.engine, Some(EngineKind::Mesio));
        assert_eq!(decoded.progress.bytes_downloaded, 12);
        assert_eq!(decoded.attempts, 1);

        let bad = DirectDownloadRow {
            id: job.id,
            request: serde_json::to_value(&job.request).unwrap(),
            status: "unknown".into(),
            resolved_protocol: None,
            engine: None,
            progress: Value::Null,
            output_path: None,
            attempts: 0,
            error_code: None,
            error: None,
            created_at: now,
            started_at: None,
            finished_at: None,
            updated_at: now,
        };
        assert!(direct_download_from_row(bad).is_err());
    }

    #[test]
    fn engine_config_row_decoding_rejects_invalid_payloads() {
        let now = DateTime::parse_from_rfc3339("2026-12-31T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let record =
            EngineConfigRecord::new("global", EngineScope::Global, EngineConfig::default(), now);
        let row = EngineConfigRow {
            id: record.id,
            name: record.name.clone(),
            scope_kind: record.scope.scope_kind().to_string(),
            scope_ref: record.scope.scope_ref(),
            config: serde_json::to_value(&record.config).unwrap(),
            created_at: now,
            updated_at: now,
        };
        let decoded = engine_config_from_row(row).unwrap();
        assert_eq!(decoded.scope, EngineScope::Global);
        assert_eq!(decoded.config.kind, EngineKind::Mesio);

        let bad = EngineConfigRow {
            id: record.id,
            name: record.name,
            scope_kind: "unknown".into(),
            scope_ref: String::new(),
            config: serde_json::json!({}),
            created_at: now,
            updated_at: now,
        };
        assert!(engine_config_from_row(bad).is_err());
    }
}
