//! Persistence ports for configuration layers, templates, schedules, proxies, and accounts.

use async_trait::async_trait;
use insight_domain::configuration::{
    ConfigTemplate, GlobalConfig, PlatformAccount, PlatformConfigOverride, RecordingSchedule,
    RoomConfigOverride, SavedProxy,
};
use insight_domain::platform::Platform;
use insight_domain::ports::RepositoryError;
use uuid::Uuid;

/// Persistence boundary for configuration management.
#[async_trait]
pub trait ConfigurationRepository: Send + Sync {
    /// Load the singleton global configuration row, when present.
    async fn get_global_config(&self) -> Result<Option<GlobalConfig>, RepositoryError>;

    /// Insert or replace the singleton global configuration row.
    async fn save_global_config(&self, config: &GlobalConfig) -> Result<(), RepositoryError>;

    /// List all configuration templates in a stable order.
    async fn list_templates(&self) -> Result<Vec<ConfigTemplate>, RepositoryError>;

    /// Find one template by identifier.
    async fn find_template(&self, id: Uuid) -> Result<Option<ConfigTemplate>, RepositoryError>;

    /// Insert a new template.
    async fn insert_template(&self, template: &ConfigTemplate) -> Result<(), RepositoryError>;

    /// Update an existing template. Returns whether the row existed.
    async fn update_template(&self, template: &ConfigTemplate) -> Result<bool, RepositoryError>;

    /// Delete a template. Returns whether the row existed.
    async fn delete_template(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// List all platform configuration overrides.
    async fn list_platform_configs(&self) -> Result<Vec<PlatformConfigOverride>, RepositoryError>;

    /// Find one platform configuration override.
    async fn find_platform_config(
        &self,
        platform: Platform,
    ) -> Result<Option<PlatformConfigOverride>, RepositoryError>;

    /// Insert or replace a platform configuration override.
    async fn save_platform_config(
        &self,
        config: &PlatformConfigOverride,
    ) -> Result<(), RepositoryError>;

    /// Delete a platform configuration override. Returns whether the row existed.
    async fn delete_platform_config(&self, platform: Platform) -> Result<bool, RepositoryError>;

    /// List all room configuration overrides.
    async fn list_room_configs(&self) -> Result<Vec<RoomConfigOverride>, RepositoryError>;

    /// Find one room configuration override.
    async fn find_room_config(
        &self,
        room_id: Uuid,
    ) -> Result<Option<RoomConfigOverride>, RepositoryError>;

    /// Insert or replace a room configuration override.
    async fn save_room_config(&self, config: &RoomConfigOverride) -> Result<(), RepositoryError>;

    /// Delete a room configuration override. Returns whether the row existed.
    async fn delete_room_config(&self, room_id: Uuid) -> Result<bool, RepositoryError>;

    /// List all recording schedules in a stable order.
    async fn list_schedules(&self) -> Result<Vec<RecordingSchedule>, RepositoryError>;

    /// Find one recording schedule by identifier.
    async fn find_schedule(&self, id: Uuid) -> Result<Option<RecordingSchedule>, RepositoryError>;

    /// Insert a new recording schedule.
    async fn insert_schedule(&self, schedule: &RecordingSchedule) -> Result<(), RepositoryError>;

    /// Update an existing recording schedule. Returns whether the row existed.
    async fn update_schedule(&self, schedule: &RecordingSchedule) -> Result<bool, RepositoryError>;

    /// Delete a recording schedule. Returns whether the row existed.
    async fn delete_schedule(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// List all saved proxies in a stable order.
    async fn list_proxies(&self) -> Result<Vec<SavedProxy>, RepositoryError>;

    /// Find one saved proxy by identifier.
    async fn find_proxy(&self, id: Uuid) -> Result<Option<SavedProxy>, RepositoryError>;

    /// Insert a new saved proxy.
    async fn insert_proxy(&self, proxy: &SavedProxy) -> Result<(), RepositoryError>;

    /// Update an existing saved proxy. Returns whether the row existed.
    async fn update_proxy(&self, proxy: &SavedProxy) -> Result<bool, RepositoryError>;

    /// Delete a saved proxy. Returns whether the row existed.
    async fn delete_proxy(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// List all platform accounts in priority order.
    async fn list_accounts(&self) -> Result<Vec<PlatformAccount>, RepositoryError>;

    /// List accounts for one platform in priority order.
    async fn list_accounts_for_platform(
        &self,
        platform: Platform,
    ) -> Result<Vec<PlatformAccount>, RepositoryError>;

    /// Find one platform account by identifier.
    async fn find_account(&self, id: Uuid) -> Result<Option<PlatformAccount>, RepositoryError>;

    /// Insert a new platform account.
    async fn insert_account(&self, account: &PlatformAccount) -> Result<(), RepositoryError>;

    /// Update an existing platform account. Returns whether the row existed.
    async fn update_account(&self, account: &PlatformAccount) -> Result<bool, RepositoryError>;

    /// Delete a platform account. Returns whether the row existed.
    async fn delete_account(&self, id: Uuid) -> Result<bool, RepositoryError>;
}
