//! PostgreSQL persistence for immutable, encrypted object-storage settings profiles.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::storage_settings::{StorageProfile, StorageSettingsRepository};
use insight_domain::ports::RepositoryError;
use insight_shared::config::{StorageProvider, StorageSettings};
use insight_shared::crypto::CredentialCipher;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed immutable object-storage profiles.
#[derive(Clone)]
pub struct PostgresStorageSettingsRepository {
    pool: PgPool,
    cipher: Option<Arc<CredentialCipher>>,
}

#[derive(sqlx::FromRow)]
struct StorageProfileRow {
    id: Uuid,
    provider: String,
    bucket: String,
    root: String,
    endpoint: String,
    region: String,
    encrypted_credentials: Vec<u8>,
    created_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize)]
struct StoredCredentials {
    access_key_id: String,
    secret_access_key: String,
}

impl PostgresStorageSettingsRepository {
    /// Create the repository; without a cipher only environment fallback storage is readable.
    pub fn new(pool: PgPool, cipher: Option<Arc<CredentialCipher>>) -> Self {
        Self { pool, cipher }
    }

    fn cipher(&self) -> Result<&CredentialCipher, RepositoryError> {
        self.cipher.as_deref().ok_or_else(|| {
            RepositoryError::InvalidData(
                "stored storage settings require credentials.master_key".to_string(),
            )
        })
    }

    fn seal(
        &self,
        profile_id: Uuid,
        settings: &StorageSettings,
    ) -> Result<Vec<u8>, RepositoryError> {
        let credentials = StoredCredentials {
            access_key_id: settings.access_key_id.clone(),
            secret_access_key: settings.secret_access_key.clone(),
        };
        let plaintext = serde_json::to_vec(&credentials)
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        self.cipher()?
            .seal(profile_aad(profile_id).as_bytes(), &plaintext)
            .map_err(|_| {
                RepositoryError::InvalidData(
                    "storage profile credentials could not be encrypted".to_string(),
                )
            })
    }

    fn decrypt(&self, row: StorageProfileRow) -> Result<StorageProfile, RepositoryError> {
        let provider = StorageProvider::parse(&row.provider).ok_or_else(|| {
            RepositoryError::InvalidData(format!("unknown storage provider: {}", row.provider))
        })?;
        let plaintext = self
            .cipher()?
            .open(profile_aad(row.id).as_bytes(), &row.encrypted_credentials)
            .map_err(|_| {
                RepositoryError::InvalidData(
                    "stored storage profile credentials could not be decrypted".to_string(),
                )
            })?;
        let credentials: StoredCredentials = serde_json::from_slice(&plaintext).map_err(|_| {
            RepositoryError::InvalidData(
                "stored storage profile credentials are invalid".to_string(),
            )
        })?;
        Ok(StorageProfile {
            id: row.id,
            settings: StorageSettings {
                provider,
                bucket: row.bucket,
                root: PathBuf::from(row.root),
                endpoint: row.endpoint,
                region: row.region,
                access_key_id: credentials.access_key_id,
                secret_access_key: credentials.secret_access_key,
            },
            created_at: row.created_at,
        })
    }

    async fn insert_profile(
        &self,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        id: Uuid,
        settings: &StorageSettings,
        sealed: &[u8],
    ) -> Result<DateTime<Utc>, RepositoryError> {
        let created_at = sqlx::query_scalar::<_, DateTime<Utc>>(
            "INSERT INTO insight_storage_profiles (id, provider, bucket, root, endpoint, region, encrypted_credentials) VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING created_at",
        )
        .bind(id)
        .bind(settings.provider.as_str())
        .bind(&settings.bucket)
        .bind(settings.root.to_string_lossy().as_ref())
        .bind(&settings.endpoint)
        .bind(&settings.region)
        .bind(sealed)
        .fetch_one(&mut **transaction)
        .await
        .map_err(unavailable)?;
        Ok(created_at)
    }

    async fn bind_unbound_segments(
        &self,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        profile_id: Uuid,
    ) -> Result<(), RepositoryError> {
        sqlx::query(
            "UPDATE insight_recording_segment SET storage_profile_id = $1 WHERE storage_profile_id IS NULL",
        )
        .bind(profile_id)
        .execute(&mut **transaction)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn has_unbound_segments(
        &self,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<bool, RepositoryError> {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM insight_recording_segment WHERE storage_profile_id IS NULL)",
        )
        .fetch_one(&mut **transaction)
        .await
        .map_err(unavailable)
    }
}

#[async_trait]
impl StorageSettingsRepository for PostgresStorageSettingsRepository {
    async fn active_profile(&self) -> Result<Option<StorageProfile>, RepositoryError> {
        let row = sqlx::query_as::<_, StorageProfileRow>(
            "SELECT p.id, p.provider, p.bucket, p.root, p.endpoint, p.region, p.encrypted_credentials, p.created_at FROM insight_storage_settings AS s JOIN insight_storage_profiles AS p ON p.id = s.active_profile_id WHERE s.id = 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(|row| self.decrypt(row)).transpose()
    }

    async fn find_profile(&self, id: Uuid) -> Result<Option<StorageProfile>, RepositoryError> {
        let row = sqlx::query_as::<_, StorageProfileRow>(
            "SELECT id, provider, bucket, root, endpoint, region, encrypted_credentials, created_at FROM insight_storage_profiles WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(|row| self.decrypt(row)).transpose()
    }

    async fn save_active(
        &self,
        settings: &StorageSettings,
        legacy_settings: &StorageSettings,
    ) -> Result<StorageProfile, RepositoryError> {
        self.cipher()?;
        let mut transaction = self.pool.begin().await.map_err(unavailable)?;
        let current = sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT active_profile_id FROM insight_storage_settings WHERE id = 1 FOR UPDATE",
        )
        .fetch_optional(&mut *transaction)
        .await
        .map_err(unavailable)?;
        let current = current.ok_or_else(|| {
            RepositoryError::InvalidData("storage settings singleton is missing".to_string())
        })?;

        if current.is_none() && self.has_unbound_segments(&mut transaction).await? {
            let legacy_id = Uuid::now_v7();
            let sealed = self.seal(legacy_id, legacy_settings)?;
            self.insert_profile(&mut transaction, legacy_id, legacy_settings, &sealed)
                .await?;
            self.bind_unbound_segments(&mut transaction, legacy_id)
                .await?;
        }

        let profile_id = Uuid::now_v7();
        let sealed = self.seal(profile_id, settings)?;
        let created_at = self
            .insert_profile(&mut transaction, profile_id, settings, &sealed)
            .await?;
        sqlx::query(
            "UPDATE insight_storage_settings SET active_profile_id = $1, updated_at = $2 WHERE id = 1",
        )
        .bind(profile_id)
        .bind(Utc::now())
        .execute(&mut *transaction)
        .await
        .map_err(unavailable)?;
        transaction.commit().await.map_err(unavailable)?;
        Ok(StorageProfile {
            id: profile_id,
            settings: settings.clone(),
            created_at,
        })
    }
}

fn profile_aad(profile_id: Uuid) -> String {
    format!("insight.storage_profile.v1:{profile_id}")
}

fn unavailable(error: impl std::error::Error + Send + Sync + 'static) -> RepositoryError {
    RepositoryError::Unavailable(Box::new(error))
}
#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    fn repository() -> PostgresStorageSettingsRepository {
        let cipher = Arc::new(
            CredentialCipher::from_hex(&"11".repeat(32)).expect("test cipher key is valid"),
        );
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1/unused")
            .expect("lazy pool URL is valid");
        PostgresStorageSettingsRepository::new(pool, Some(cipher))
    }

    fn settings() -> StorageSettings {
        StorageSettings {
            provider: StorageProvider::Oss,
            bucket: "recorded".to_string(),
            root: PathBuf::new(),
            endpoint: "https://oss.example".to_string(),
            region: String::new(),
            access_key_id: "access-id".to_string(),
            secret_access_key: "secret-access-key".to_string(),
        }
    }

    fn row(id: Uuid, encrypted_credentials: Vec<u8>) -> StorageProfileRow {
        StorageProfileRow {
            id,
            provider: "oss".to_string(),
            bucket: "recorded".to_string(),
            root: String::new(),
            endpoint: "https://oss.example".to_string(),
            region: String::new(),
            encrypted_credentials,
            created_at: DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
        }
    }

    #[tokio::test]
    async fn credentials_are_encrypted_and_bound_to_the_profile_id() {
        let repository = repository();
        let id = Uuid::now_v7();
        let sealed = repository.seal(id, &settings()).unwrap();
        let text = String::from_utf8_lossy(&sealed);
        assert!(!text.contains("access-id"));
        assert!(!text.contains("secret-access-key"));

        let profile = repository.decrypt(row(id, sealed.clone())).unwrap();
        assert_eq!(profile.settings.access_key_id, "access-id");
        assert_eq!(profile.settings.secret_access_key, "secret-access-key");
        assert_eq!(profile.settings.bucket, "recorded");

        assert!(
            repository
                .decrypt(row(Uuid::now_v7(), sealed.clone()))
                .is_err()
        );
        let mut tampered = sealed;
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(repository.decrypt(row(id, tampered)).is_err());
    }

    #[tokio::test]
    async fn a_stored_profile_cannot_be_decrypted_without_the_master_key() {
        let repository = repository();
        let id = Uuid::now_v7();
        let sealed = repository.seal(id, &settings()).unwrap();
        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1/unused")
            .expect("lazy pool URL is valid");
        let without_key = PostgresStorageSettingsRepository::new(pool, None);
        assert!(without_key.decrypt(row(id, sealed)).is_err());
    }
}
