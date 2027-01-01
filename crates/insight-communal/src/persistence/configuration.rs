//! PostgreSQL persistence for configuration layers, templates, schedules, proxies, and accounts.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::configuration::ConfigurationRepository;
use insight_domain::configuration::{
    AccountPurpose, ConfigPatch, ConfigTemplate, GlobalConfig, PlatformAccount,
    PlatformConfigOverride, ProxyRoute, ProxyScheme, RecordingSchedule, RoomConfigOverride,
    SavedProxy, WeeklyWindow,
};
use insight_domain::platform::Platform;
use insight_domain::ports::RepositoryError;
use insight_shared::crypto::CredentialCipher;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

const ENCRYPTED_PREFIX: &str = "enc:v1:";

/// PostgreSQL-backed configuration repository.
#[derive(Debug, Clone)]
pub struct PostgresConfigurationRepository {
    pool: PgPool,
    cipher: Option<Arc<CredentialCipher>>,
}

impl PostgresConfigurationRepository {
    /// Create a repository backed by the supplied pool without secret encryption.
    ///
    /// Secrets written through this constructor are stored as legacy plaintext.
    /// Use [`Self::with_cipher`] in production.
    pub fn new(pool: PgPool) -> Self {
        Self { pool, cipher: None }
    }

    /// Create a repository backed by the supplied pool and optional credential cipher.
    pub fn with_cipher(pool: PgPool, cipher: Option<Arc<CredentialCipher>>) -> Self {
        Self { pool, cipher }
    }

    fn encrypt_secret(
        &self,
        associated_data: &str,
        value: Option<String>,
    ) -> Result<Option<String>, RepositoryError> {
        let Some(value) = value else {
            return Ok(None);
        };
        let Some(cipher) = self.cipher.as_deref() else {
            return Ok(Some(value));
        };
        let sealed = cipher
            .seal(associated_data.as_bytes(), value.as_bytes())
            .map_err(|_| {
                RepositoryError::InvalidData("credential value could not be encrypted".to_string())
            })?;
        Ok(Some(format!("{ENCRYPTED_PREFIX}{}", hex_encode(&sealed))))
    }

    fn decrypt_secret(
        &self,
        associated_data: &str,
        field_label: &str,
        value: Option<String>,
    ) -> Result<Option<String>, RepositoryError> {
        let Some(value) = value else {
            return Ok(None);
        };
        let Some(encoded) = value.strip_prefix(ENCRYPTED_PREFIX) else {
            return Ok(Some(value));
        };
        let Some(cipher) = self.cipher.as_deref() else {
            return Err(RepositoryError::InvalidData(format!(
                "stored {field_label} is encrypted but credentials.master_key is not configured"
            )));
        };
        let sealed = hex_decode(encoded).ok_or_else(|| {
            RepositoryError::InvalidData(format!("stored {field_label} ciphertext is malformed"))
        })?;
        let plaintext = cipher
            .open(associated_data.as_bytes(), &sealed)
            .map_err(|_| {
                RepositoryError::InvalidData(format!("stored {field_label} could not be decrypted"))
            })?;
        let plaintext = String::from_utf8(plaintext).map_err(|_| {
            RepositoryError::InvalidData(format!("stored {field_label} is not valid UTF-8"))
        })?;
        Ok(Some(plaintext))
    }

    fn proxy_from_row(&self, row: ProxyRow) -> Result<SavedProxy, RepositoryError> {
        let scheme = row
            .scheme
            .parse::<ProxyScheme>()
            .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
        let port = u16::try_from(row.port)
            .map_err(|_| RepositoryError::InvalidData("proxy port is out of range".to_string()))?;
        let password = self.decrypt_secret(
            &proxy_secret_aad(row.id, "password"),
            "proxy password",
            row.password,
        )?;
        let proxy = SavedProxy {
            id: row.id,
            name: row.name,
            scheme,
            host: row.host,
            port,
            username: row.username,
            password,
            created_at: row.created_at,
            updated_at: row.updated_at,
        };
        proxy
            .validate()
            .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
        Ok(proxy)
    }

    fn account_from_row(&self, row: AccountRow) -> Result<PlatformAccount, RepositoryError> {
        let platform = parse_platform(&row.platform)?;
        let proxy_route = ProxyRoute::from_parts(&row.proxy_route, row.proxy_id)
            .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
        let cookie = self.decrypt_secret(
            &account_secret_aad(row.id, "cookie"),
            "platform account cookie",
            row.cookie,
        )?;
        let token = self.decrypt_secret(
            &account_secret_aad(row.id, "token"),
            "platform account token",
            row.token,
        )?;
        let refresh_token = self.decrypt_secret(
            &account_secret_aad(row.id, "refresh_token"),
            "platform account refresh token",
            row.refresh_token,
        )?;
        let account = PlatformAccount {
            id: row.id,
            platform,
            name: row.name,
            enabled: row.enabled,
            cookie,
            token,
            refresh_token,
            priority: row.priority,
            proxy_route,
            use_purpose: AccountPurpose {
                check: row.use_check,
                record: row.use_record,
                danmaku: row.use_danmaku,
            },
            created_at: row.created_at,
            updated_at: row.updated_at,
        };
        account
            .validate()
            .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
        Ok(account)
    }
}

fn proxy_secret_aad(id: Uuid, field: &str) -> String {
    format!("insight.proxy.v1:{id}:{field}")
}

fn account_secret_aad(id: Uuid, field: &str) -> String {
    format!("insight.platform_account.v1:{id}:{field}")
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(HEX[usize::from(byte >> 4)] as char);
        encoded.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    encoded
}

fn hex_decode(encoded: &str) -> Option<Vec<u8>> {
    if !encoded.len().is_multiple_of(2) {
        return None;
    }
    let bytes = encoded.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let high = hex_nibble(pair[0])?;
        let low = hex_nibble(pair[1])?;
        decoded.push((high << 4) | low);
    }
    Some(decoded)
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[derive(sqlx::FromRow)]
struct GlobalConfigRow {
    config: Value,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct TemplateRow {
    id: Uuid,
    name: String,
    platform: Option<String>,
    config: Value,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct PlatformConfigRow {
    platform: String,
    config: Value,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct RoomConfigRow {
    room_id: Uuid,
    template_id: Option<Uuid>,
    config: Value,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ScheduleRow {
    id: Uuid,
    name: String,
    enabled: bool,
    weekly_windows: Value,
    cron_expression: Option<String>,
    cron_timezone: Option<String>,
    categories: Value,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct ProxyRow {
    id: Uuid,
    name: String,
    scheme: String,
    host: String,
    port: i32,
    username: Option<String>,
    password: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

#[derive(sqlx::FromRow)]
struct AccountRow {
    id: Uuid,
    platform: String,
    name: String,
    enabled: bool,
    cookie: Option<String>,
    token: Option<String>,
    refresh_token: Option<String>,
    priority: i32,
    proxy_route: String,
    proxy_id: Option<Uuid>,
    use_check: bool,
    use_record: bool,
    use_danmaku: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

fn constraint_is(error: &sqlx::Error, name: &str) -> bool {
    match error {
        sqlx::Error::Database(database_error) => database_error.constraint() == Some(name),
        _ => false,
    }
}

fn map_error(error: sqlx::Error, unique_constraint: Option<&str>) -> RepositoryError {
    if let Some(name) = unique_constraint
        && constraint_is(&error, name)
    {
        RepositoryError::AlreadyExists
    } else {
        RepositoryError::Unavailable(Box::new(error))
    }
}

fn parse_platform(value: &str) -> Result<Platform, RepositoryError> {
    value
        .parse::<Platform>()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))
}

fn config_to_value(config: &ConfigPatch) -> Result<Value, RepositoryError> {
    serde_json::to_value(config).map_err(|error| {
        RepositoryError::InvalidData(format!("configuration could not be serialized: {error}"))
    })
}

fn config_from_value(value: Value) -> Result<ConfigPatch, RepositoryError> {
    let config: ConfigPatch = serde_json::from_value(value).map_err(|error| {
        RepositoryError::InvalidData(format!("stored configuration is invalid: {error}"))
    })?;
    config
        .validate()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
    Ok(config)
}

fn global_from_row(row: GlobalConfigRow) -> Result<GlobalConfig, RepositoryError> {
    Ok(GlobalConfig {
        config: config_from_value(row.config)?,
        updated_at: row.updated_at,
    })
}

fn template_from_row(row: TemplateRow) -> Result<ConfigTemplate, RepositoryError> {
    let platform = row.platform.as_deref().map(parse_platform).transpose()?;
    let template = ConfigTemplate {
        id: row.id,
        name: row.name,
        platform,
        config: config_from_value(row.config)?,
        created_at: row.created_at,
        updated_at: row.updated_at,
    };
    template
        .validate()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
    Ok(template)
}

fn platform_config_from_row(
    row: PlatformConfigRow,
) -> Result<PlatformConfigOverride, RepositoryError> {
    Ok(PlatformConfigOverride {
        platform: parse_platform(&row.platform)?,
        config: config_from_value(row.config)?,
        updated_at: row.updated_at,
    })
}

fn room_config_from_row(row: RoomConfigRow) -> Result<RoomConfigOverride, RepositoryError> {
    Ok(RoomConfigOverride {
        room_id: row.room_id,
        template_id: row.template_id,
        config: config_from_value(row.config)?,
        updated_at: row.updated_at,
    })
}

fn schedule_from_row(row: ScheduleRow) -> Result<RecordingSchedule, RepositoryError> {
    let weekly_windows: Vec<WeeklyWindow> =
        serde_json::from_value(row.weekly_windows).map_err(|error| {
            RepositoryError::InvalidData(format!("stored weekly windows are invalid: {error}"))
        })?;
    let categories: Vec<String> = serde_json::from_value(row.categories).map_err(|error| {
        RepositoryError::InvalidData(format!("stored schedule categories are invalid: {error}"))
    })?;
    let schedule = RecordingSchedule {
        id: row.id,
        name: row.name,
        enabled: row.enabled,
        weekly_windows,
        cron_expression: row.cron_expression,
        cron_timezone: row.cron_timezone,
        categories,
        created_at: row.created_at,
        updated_at: row.updated_at,
    };
    schedule
        .validate()
        .map_err(|error| RepositoryError::InvalidData(error.to_string()))?;
    Ok(schedule)
}

fn proxy_route_columns(route: &ProxyRoute) -> (&'static str, Option<Uuid>) {
    match route {
        ProxyRoute::Inherit => ("inherit", None),
        ProxyRoute::Direct => ("direct", None),
        ProxyRoute::System => ("system", None),
        ProxyRoute::Saved(id) => ("saved", Some(*id)),
    }
}

#[async_trait]
impl ConfigurationRepository for PostgresConfigurationRepository {
    async fn get_global_config(&self) -> Result<Option<GlobalConfig>, RepositoryError> {
        let row = sqlx::query_as::<_, GlobalConfigRow>(
            "SELECT config, updated_at FROM insight_config_global WHERE id = 1",
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(global_from_row).transpose()
    }

    async fn save_global_config(&self, config: &GlobalConfig) -> Result<(), RepositoryError> {
        let value = config_to_value(&config.config)?;
        sqlx::query(
            "INSERT INTO insight_config_global (id, config, updated_at) VALUES (1, $1, $2)
             ON CONFLICT (id) DO UPDATE SET config = EXCLUDED.config, updated_at = EXCLUDED.updated_at",
        )
        .bind(value)
        .bind(config.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn list_templates(&self) -> Result<Vec<ConfigTemplate>, RepositoryError> {
        let rows = sqlx::query_as::<_, TemplateRow>(
            "SELECT id, name, platform, config, created_at, updated_at
             FROM insight_config_template ORDER BY name ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(template_from_row).collect()
    }

    async fn find_template(&self, id: Uuid) -> Result<Option<ConfigTemplate>, RepositoryError> {
        let row = sqlx::query_as::<_, TemplateRow>(
            "SELECT id, name, platform, config, created_at, updated_at
             FROM insight_config_template WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(template_from_row).transpose()
    }

    async fn insert_template(&self, template: &ConfigTemplate) -> Result<(), RepositoryError> {
        let value = config_to_value(&template.config)?;
        sqlx::query(
            "INSERT INTO insight_config_template (id, name, platform, config, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(template.id)
        .bind(&template.name)
        .bind(template.platform.map(Platform::as_str))
        .bind(value)
        .bind(template.created_at)
        .bind(template.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| map_error(error, Some("uq_insight_config_template_name")))?;
        Ok(())
    }

    async fn update_template(&self, template: &ConfigTemplate) -> Result<bool, RepositoryError> {
        let value = config_to_value(&template.config)?;
        let result = sqlx::query(
            "UPDATE insight_config_template
             SET name = $2, platform = $3, config = $4, updated_at = $5
             WHERE id = $1",
        )
        .bind(template.id)
        .bind(&template.name)
        .bind(template.platform.map(Platform::as_str))
        .bind(value)
        .bind(template.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| map_error(error, Some("uq_insight_config_template_name")))?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_template(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_config_template WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_platform_configs(&self) -> Result<Vec<PlatformConfigOverride>, RepositoryError> {
        let rows = sqlx::query_as::<_, PlatformConfigRow>(
            "SELECT platform, config, updated_at FROM insight_platform_config ORDER BY platform ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(platform_config_from_row).collect()
    }

    async fn find_platform_config(
        &self,
        platform: Platform,
    ) -> Result<Option<PlatformConfigOverride>, RepositoryError> {
        let row = sqlx::query_as::<_, PlatformConfigRow>(
            "SELECT platform, config, updated_at FROM insight_platform_config WHERE platform = $1",
        )
        .bind(platform.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(platform_config_from_row).transpose()
    }

    async fn save_platform_config(
        &self,
        config: &PlatformConfigOverride,
    ) -> Result<(), RepositoryError> {
        let value = config_to_value(&config.config)?;
        sqlx::query(
            "INSERT INTO insight_platform_config (platform, config, updated_at) VALUES ($1, $2, $3)
             ON CONFLICT (platform) DO UPDATE SET config = EXCLUDED.config, updated_at = EXCLUDED.updated_at",
        )
        .bind(config.platform.as_str())
        .bind(value)
        .bind(config.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn delete_platform_config(&self, platform: Platform) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_platform_config WHERE platform = $1")
            .bind(platform.as_str())
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_room_configs(&self) -> Result<Vec<RoomConfigOverride>, RepositoryError> {
        let rows = sqlx::query_as::<_, RoomConfigRow>(
            "SELECT room_id, template_id, config, updated_at FROM insight_room_config ORDER BY room_id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(room_config_from_row).collect()
    }

    async fn find_room_config(
        &self,
        room_id: Uuid,
    ) -> Result<Option<RoomConfigOverride>, RepositoryError> {
        let row = sqlx::query_as::<_, RoomConfigRow>(
            "SELECT room_id, template_id, config, updated_at FROM insight_room_config WHERE room_id = $1",
        )
        .bind(room_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(room_config_from_row).transpose()
    }

    async fn save_room_config(&self, config: &RoomConfigOverride) -> Result<(), RepositoryError> {
        let value = config_to_value(&config.config)?;
        sqlx::query(
            "INSERT INTO insight_room_config (room_id, template_id, config, updated_at)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (room_id) DO UPDATE
             SET template_id = EXCLUDED.template_id, config = EXCLUDED.config, updated_at = EXCLUDED.updated_at",
        )
        .bind(config.room_id)
        .bind(config.template_id)
        .bind(value)
        .bind(config.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn delete_room_config(&self, room_id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_room_config WHERE room_id = $1")
            .bind(room_id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_schedules(&self) -> Result<Vec<RecordingSchedule>, RepositoryError> {
        let rows = sqlx::query_as::<_, ScheduleRow>(
            "SELECT id, name, enabled, weekly_windows, cron_expression, cron_timezone, categories, created_at, updated_at
             FROM insight_recording_schedule ORDER BY name ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter().map(schedule_from_row).collect()
    }

    async fn find_schedule(&self, id: Uuid) -> Result<Option<RecordingSchedule>, RepositoryError> {
        let row = sqlx::query_as::<_, ScheduleRow>(
            "SELECT id, name, enabled, weekly_windows, cron_expression, cron_timezone, categories, created_at, updated_at
             FROM insight_recording_schedule WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(schedule_from_row).transpose()
    }

    async fn insert_schedule(&self, schedule: &RecordingSchedule) -> Result<(), RepositoryError> {
        let weekly_windows = serde_json::to_value(&schedule.weekly_windows).map_err(|error| {
            RepositoryError::InvalidData(format!("weekly windows could not be serialized: {error}"))
        })?;
        let categories = serde_json::to_value(&schedule.categories).map_err(|error| {
            RepositoryError::InvalidData(format!("categories could not be serialized: {error}"))
        })?;
        sqlx::query(
            "INSERT INTO insight_recording_schedule
             (id, name, enabled, weekly_windows, cron_expression, cron_timezone, categories, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(schedule.id)
        .bind(&schedule.name)
        .bind(schedule.enabled)
        .bind(weekly_windows)
        .bind(&schedule.cron_expression)
        .bind(&schedule.cron_timezone)
        .bind(categories)
        .bind(schedule.created_at)
        .bind(schedule.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(())
    }

    async fn update_schedule(&self, schedule: &RecordingSchedule) -> Result<bool, RepositoryError> {
        let weekly_windows = serde_json::to_value(&schedule.weekly_windows).map_err(|error| {
            RepositoryError::InvalidData(format!("weekly windows could not be serialized: {error}"))
        })?;
        let categories = serde_json::to_value(&schedule.categories).map_err(|error| {
            RepositoryError::InvalidData(format!("categories could not be serialized: {error}"))
        })?;
        let result = sqlx::query(
            "UPDATE insight_recording_schedule
             SET name = $2, enabled = $3, weekly_windows = $4, cron_expression = $5,
                 cron_timezone = $6, categories = $7, updated_at = $8
             WHERE id = $1",
        )
        .bind(schedule.id)
        .bind(&schedule.name)
        .bind(schedule.enabled)
        .bind(weekly_windows)
        .bind(&schedule.cron_expression)
        .bind(&schedule.cron_timezone)
        .bind(categories)
        .bind(schedule.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_schedule(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_recording_schedule WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_proxies(&self) -> Result<Vec<SavedProxy>, RepositoryError> {
        let rows = sqlx::query_as::<_, ProxyRow>(
            "SELECT id, name, scheme, host, port, username, password, created_at, updated_at
             FROM insight_proxy ORDER BY name ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter()
            .map(|row| self.proxy_from_row(row))
            .collect()
    }

    async fn find_proxy(&self, id: Uuid) -> Result<Option<SavedProxy>, RepositoryError> {
        let row = sqlx::query_as::<_, ProxyRow>(
            "SELECT id, name, scheme, host, port, username, password, created_at, updated_at
             FROM insight_proxy WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(|row| self.proxy_from_row(row)).transpose()
    }

    async fn insert_proxy(&self, proxy: &SavedProxy) -> Result<(), RepositoryError> {
        let port = i32::from(proxy.port);
        let password = self.encrypt_secret(
            &proxy_secret_aad(proxy.id, "password"),
            proxy.password.clone(),
        )?;
        sqlx::query(
            "INSERT INTO insight_proxy (id, name, scheme, host, port, username, password, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(proxy.id)
        .bind(&proxy.name)
        .bind(proxy.scheme.as_str())
        .bind(&proxy.host)
        .bind(port)
        .bind(&proxy.username)
        .bind(password)
        .bind(proxy.created_at)
        .bind(proxy.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| map_error(error, Some("uq_insight_proxy_name")))?;
        Ok(())
    }

    async fn update_proxy(&self, proxy: &SavedProxy) -> Result<bool, RepositoryError> {
        let port = i32::from(proxy.port);
        let password = self.encrypt_secret(
            &proxy_secret_aad(proxy.id, "password"),
            proxy.password.clone(),
        )?;
        let result = sqlx::query(
            "UPDATE insight_proxy
             SET name = $2, scheme = $3, host = $4, port = $5, username = $6, password = $7, updated_at = $8
             WHERE id = $1",
        )
        .bind(proxy.id)
        .bind(&proxy.name)
        .bind(proxy.scheme.as_str())
        .bind(&proxy.host)
        .bind(port)
        .bind(&proxy.username)
        .bind(password)
        .bind(proxy.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| map_error(error, Some("uq_insight_proxy_name")))?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_proxy(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_proxy WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }

    async fn list_accounts(&self) -> Result<Vec<PlatformAccount>, RepositoryError> {
        let rows = sqlx::query_as::<_, AccountRow>(
            "SELECT id, platform, name, enabled, cookie, token, refresh_token, priority,
                    proxy_route, proxy_id, use_check, use_record, use_danmaku, created_at, updated_at
             FROM insight_platform_account ORDER BY priority DESC, created_at ASC, id ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter()
            .map(|row| self.account_from_row(row))
            .collect()
    }

    async fn list_accounts_for_platform(
        &self,
        platform: Platform,
    ) -> Result<Vec<PlatformAccount>, RepositoryError> {
        let rows = sqlx::query_as::<_, AccountRow>(
            "SELECT id, platform, name, enabled, cookie, token, refresh_token, priority,
                    proxy_route, proxy_id, use_check, use_record, use_danmaku, created_at, updated_at
             FROM insight_platform_account
             WHERE platform = $1
             ORDER BY priority DESC, created_at ASC, id ASC",
        )
        .bind(platform.as_str())
        .fetch_all(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        rows.into_iter()
            .map(|row| self.account_from_row(row))
            .collect()
    }

    async fn find_account(&self, id: Uuid) -> Result<Option<PlatformAccount>, RepositoryError> {
        let row = sqlx::query_as::<_, AccountRow>(
            "SELECT id, platform, name, enabled, cookie, token, refresh_token, priority,
                    proxy_route, proxy_id, use_check, use_record, use_danmaku, created_at, updated_at
             FROM insight_platform_account WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        row.map(|row| self.account_from_row(row)).transpose()
    }

    async fn insert_account(&self, account: &PlatformAccount) -> Result<(), RepositoryError> {
        let (route_kind, proxy_id) = proxy_route_columns(&account.proxy_route);
        let cookie = self.encrypt_secret(
            &account_secret_aad(account.id, "cookie"),
            account.cookie.clone(),
        )?;
        let token = self.encrypt_secret(
            &account_secret_aad(account.id, "token"),
            account.token.clone(),
        )?;
        let refresh_token = self.encrypt_secret(
            &account_secret_aad(account.id, "refresh_token"),
            account.refresh_token.clone(),
        )?;
        sqlx::query(
            "INSERT INTO insight_platform_account
             (id, platform, name, enabled, cookie, token, refresh_token, priority,
              proxy_route, proxy_id, use_check, use_record, use_danmaku, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(account.id)
        .bind(account.platform.as_str())
        .bind(&account.name)
        .bind(account.enabled)
        .bind(cookie)
        .bind(token)
        .bind(refresh_token)
        .bind(account.priority)
        .bind(route_kind)
        .bind(proxy_id)
        .bind(account.use_purpose.check)
        .bind(account.use_purpose.record)
        .bind(account.use_purpose.danmaku)
        .bind(account.created_at)
        .bind(account.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| map_error(error, Some("uq_insight_platform_account_platform_name")))?;
        Ok(())
    }

    async fn update_account(&self, account: &PlatformAccount) -> Result<bool, RepositoryError> {
        let (route_kind, proxy_id) = proxy_route_columns(&account.proxy_route);
        let cookie = self.encrypt_secret(
            &account_secret_aad(account.id, "cookie"),
            account.cookie.clone(),
        )?;
        let token = self.encrypt_secret(
            &account_secret_aad(account.id, "token"),
            account.token.clone(),
        )?;
        let refresh_token = self.encrypt_secret(
            &account_secret_aad(account.id, "refresh_token"),
            account.refresh_token.clone(),
        )?;
        let result = sqlx::query(
            "UPDATE insight_platform_account
             SET platform = $2, name = $3, enabled = $4, cookie = $5, token = $6,
                 refresh_token = $7, priority = $8, proxy_route = $9, proxy_id = $10,
                 use_check = $11, use_record = $12, use_danmaku = $13, updated_at = $14
             WHERE id = $1",
        )
        .bind(account.id)
        .bind(account.platform.as_str())
        .bind(&account.name)
        .bind(account.enabled)
        .bind(cookie)
        .bind(token)
        .bind(refresh_token)
        .bind(account.priority)
        .bind(route_kind)
        .bind(proxy_id)
        .bind(account.use_purpose.check)
        .bind(account.use_purpose.record)
        .bind(account.use_purpose.danmaku)
        .bind(account.updated_at)
        .execute(&self.pool)
        .await
        .map_err(|error| map_error(error, Some("uq_insight_platform_account_platform_name")))?;
        Ok(result.rows_affected() > 0)
    }

    async fn delete_account(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_platform_account WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(|error| RepositoryError::Unavailable(Box::new(error)))?;
        Ok(result.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::postgres::PgPoolOptions;

    fn pool() -> PgPool {
        PgPoolOptions::new()
            .connect_lazy("postgres://unused:unused@127.0.0.1/unused")
            .expect("lazy pool URL is valid")
    }

    fn cipher(byte: &str) -> Arc<CredentialCipher> {
        Arc::new(CredentialCipher::from_hex(&byte.repeat(32)).expect("test cipher key is valid"))
    }

    fn repository_with_cipher(cipher: Arc<CredentialCipher>) -> PostgresConfigurationRepository {
        PostgresConfigurationRepository::with_cipher(pool(), Some(cipher))
    }

    fn proxy_row(id: Uuid, password: Option<String>) -> ProxyRow {
        let now = DateTime::from_timestamp(1_700_000_000, 0).expect("valid timestamp");
        ProxyRow {
            id,
            name: "proxy".to_string(),
            scheme: "http".to_string(),
            host: "127.0.0.1".to_string(),
            port: 8080,
            username: Some("user".to_string()),
            password,
            created_at: now,
            updated_at: now,
        }
    }

    fn account_row(
        id: Uuid,
        cookie: Option<String>,
        token: Option<String>,
        refresh_token: Option<String>,
    ) -> AccountRow {
        let now = DateTime::from_timestamp(1_700_000_000, 0).expect("valid timestamp");
        AccountRow {
            id,
            platform: "douyin".to_string(),
            name: "account".to_string(),
            enabled: true,
            cookie,
            token,
            refresh_token,
            priority: 0,
            proxy_route: "inherit".to_string(),
            proxy_id: None,
            use_check: true,
            use_record: true,
            use_danmaku: true,
            created_at: now,
            updated_at: now,
        }
    }

    #[tokio::test]
    async fn proxy_password_encrypts_decrypts_and_binds_to_row_id() {
        let repository = repository_with_cipher(cipher("11"));
        let id = Uuid::now_v7();
        let sealed = repository
            .encrypt_secret(&proxy_secret_aad(id, "password"), Some("s3cret".into()))
            .expect("seal succeeds")
            .expect("value present");
        assert!(sealed.starts_with(ENCRYPTED_PREFIX));
        assert!(!sealed.contains("s3cret"));

        let decoded = repository
            .proxy_from_row(proxy_row(id, Some(sealed.clone())))
            .expect("roundtrip decrypts");
        assert_eq!(decoded.password.as_deref(), Some("s3cret"));

        let wrong_id = repository.proxy_from_row(proxy_row(Uuid::now_v7(), Some(sealed)));
        assert!(matches!(wrong_id, Err(RepositoryError::InvalidData(_))));
    }

    #[tokio::test]
    async fn account_secrets_roundtrip_and_reject_tampering_wrong_key_and_field_swap() {
        let repository = repository_with_cipher(cipher("22"));
        let id = Uuid::now_v7();
        let cookie = repository
            .encrypt_secret(
                &account_secret_aad(id, "cookie"),
                Some("cookie-value".into()),
            )
            .expect("seal cookie")
            .expect("cookie present");
        let token = repository
            .encrypt_secret(&account_secret_aad(id, "token"), Some("token-value".into()))
            .expect("seal token")
            .expect("token present");
        let refresh_token = repository
            .encrypt_secret(
                &account_secret_aad(id, "refresh_token"),
                Some("refresh-value".into()),
            )
            .expect("seal refresh token")
            .expect("refresh token present");

        let account = repository
            .account_from_row(account_row(
                id,
                Some(cookie.clone()),
                Some(token.clone()),
                Some(refresh_token),
            ))
            .expect("roundtrip decrypts");
        assert_eq!(account.cookie.as_deref(), Some("cookie-value"));
        assert_eq!(account.token.as_deref(), Some("token-value"));
        assert_eq!(account.refresh_token.as_deref(), Some("refresh-value"));

        let mut tampered = cookie.clone();
        let last = tampered.pop().expect("non-empty ciphertext");
        tampered.push(if last == '0' { '1' } else { '0' });
        assert!(matches!(
            repository.account_from_row(account_row(id, Some(tampered), None, None)),
            Err(RepositoryError::InvalidData(_))
        ));

        let wrong_key = repository_with_cipher(cipher("33"));
        assert!(matches!(
            wrong_key.account_from_row(account_row(id, Some(cookie.clone()), None, None)),
            Err(RepositoryError::InvalidData(_))
        ));

        // A cookie ciphertext copied into the token field must not authenticate.
        assert!(matches!(
            repository.account_from_row(account_row(id, None, Some(cookie), None)),
            Err(RepositoryError::InvalidData(_))
        ));
    }

    #[tokio::test]
    async fn legacy_plaintext_remains_readable_and_no_cipher_fails_closed_for_ciphertext() {
        let repository = repository_with_cipher(cipher("44"));
        let legacy = repository
            .decrypt_secret("aad", "proxy password", Some("legacy-plaintext".into()))
            .expect("legacy plaintext is readable");
        assert_eq!(legacy.as_deref(), Some("legacy-plaintext"));

        let without_cipher = PostgresConfigurationRepository::new(pool());
        let plaintext = without_cipher
            .encrypt_secret("aad", Some("written-plaintext".into()))
            .expect("no cipher writes plaintext");
        assert_eq!(plaintext.as_deref(), Some("written-plaintext"));
        assert_eq!(
            without_cipher
                .decrypt_secret("aad", "proxy password", Some("legacy-plaintext".into()))
                .expect("legacy plaintext readable without cipher")
                .as_deref(),
            Some("legacy-plaintext")
        );
        assert!(matches!(
            without_cipher.decrypt_secret("aad", "proxy password", Some("enc:v1:00".into())),
            Err(RepositoryError::InvalidData(_))
        ));
    }
}
