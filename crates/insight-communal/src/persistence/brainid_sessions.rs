//! Links Insight sessions to the BrainID central sessions that authorized them.

use async_trait::async_trait;
use insight_domain::ports::{BrainIdSessionLinkRepository, RepositoryError};
use sqlx::PgPool;

/// PostgreSQL-backed mapping used to revoke Insight sessions from a BrainID logout notification.
#[derive(Clone)]
pub struct PostgresBrainIdSessionLinkRepository {
    pool: PgPool,
}

impl PostgresBrainIdSessionLinkRepository {
    /// Create the repository on the shared PostgreSQL pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn unavailable(error: sqlx::Error) -> RepositoryError {
    RepositoryError::Unavailable(Box::new(error))
}

#[async_trait]
impl BrainIdSessionLinkRepository for PostgresBrainIdSessionLinkRepository {
    async fn link_session(
        &self,
        insight_session_id: &str,
        brainid_sid: &str,
        subject: &str,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "INSERT INTO insight_brainid_session (session_id, brainid_sid, subject) VALUES ($1, $2, $3) ON CONFLICT (session_id) DO UPDATE SET brainid_sid = EXCLUDED.brainid_sid, subject = EXCLUDED.subject, linked_at = CURRENT_TIMESTAMP",
        )
        .bind(insight_session_id)
        .bind(brainid_sid)
        .bind(subject)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn revoke_sessions(
        &self,
        brainid_sid: &str,
        notification_id: &str,
        subject: &str,
    ) -> Result<u64, RepositoryError> {
        let mut transaction = self.pool.begin().await.map_err(unavailable)?;
        let recorded = sqlx::query(
            "INSERT INTO insight_logout_notification (jti, brainid_sid, subject) VALUES ($1, $2, $3) ON CONFLICT (jti) DO NOTHING",
        )
        .bind(notification_id)
        .bind(brainid_sid)
        .bind(subject)
        .execute(&mut *transaction)
        .await
        .map_err(unavailable)?;
        if recorded.rows_affected() == 0 {
            transaction.commit().await.map_err(unavailable)?;
            return Ok(0);
        }

        let deleted = sqlx::query(
            "DELETE FROM insight_session WHERE id IN (SELECT session_id FROM insight_brainid_session WHERE brainid_sid = $1 AND subject = $2)",
        )
        .bind(brainid_sid)
        .bind(subject)
        .execute(&mut *transaction)
        .await
        .map_err(unavailable)?;
        sqlx::query("DELETE FROM insight_brainid_session WHERE brainid_sid = $1 AND subject = $2")
            .bind(brainid_sid)
            .bind(subject)
            .execute(&mut *transaction)
            .await
            .map_err(unavailable)?;
        let revoked = i32::try_from(deleted.rows_affected()).unwrap_or(i32::MAX);
        sqlx::query("UPDATE insight_logout_notification SET revoked_sessions = $2 WHERE jti = $1")
            .bind(notification_id)
            .bind(revoked)
            .execute(&mut *transaction)
            .await
            .map_err(unavailable)?;
        transaction.commit().await.map_err(unavailable)?;
        Ok(deleted.rows_affected())
    }
}
