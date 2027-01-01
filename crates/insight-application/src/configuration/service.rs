//! Configuration CRUD, effective configuration resolution, schedule checks, and account selection.

use std::collections::HashSet;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use insight_domain::configuration::{
    AccountInput, AccountSelectionPolicy, AccountUsage, ConfigPatch, ConfigTemplate,
    ConfigTemplateInput, ConfigurationError, EffectiveConfig, GlobalConfig, PlatformAccount,
    PlatformConfigOverride, ProxyInput, RecordingSchedule, RecordingScheduleInput,
    RoomConfigOverride, SavedProxy,
};
use insight_domain::platform::Platform;
use insight_domain::ports::RepositoryError;
use thiserror::Error;
use uuid::Uuid;

use super::repository::ConfigurationRepository;
use super::selector::{AccountPoolSelection, AccountPoolSelector, ScheduleChecker};

/// Errors returned by configuration use cases.
#[derive(Debug, Error)]
pub enum ConfigurationServiceError {
    /// Configuration or model validation failed.
    #[error(transparent)]
    Validation(#[from] ConfigurationError),
    /// Persistence failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The requested template does not exist.
    #[error("configuration template not found")]
    TemplateNotFound,
    /// The requested platform override does not exist.
    #[error("platform configuration not found")]
    PlatformConfigNotFound,
    /// The requested room override does not exist.
    #[error("room configuration not found")]
    RoomConfigNotFound,
    /// The requested recording schedule does not exist.
    #[error("recording schedule not found")]
    ScheduleNotFound,
    /// The requested saved proxy does not exist.
    #[error("saved proxy not found")]
    ProxyNotFound,
    /// The requested platform account does not exist.
    #[error("platform account not found")]
    AccountNotFound,
    /// A room selected a template restricted to another platform.
    #[error("template {template_id} is restricted to platform {template_platform}, not {platform}")]
    TemplatePlatformMismatch {
        /// Template identifier.
        template_id: Uuid,
        /// Platform restriction declared by the template.
        template_platform: Platform,
        /// Platform of the room being resolved.
        platform: Platform,
    },
}

/// Configuration use cases.
#[derive(Clone)]
pub struct ConfigurationService {
    repository: Arc<dyn ConfigurationRepository>,
    account_selector: AccountPoolSelector,
    schedule_checker: ScheduleChecker,
}

impl ConfigurationService {
    /// Create a service backed by the supplied repository.
    pub fn new(repository: Arc<dyn ConfigurationRepository>) -> Self {
        Self {
            repository,
            account_selector: AccountPoolSelector::new(),
            schedule_checker: ScheduleChecker,
        }
    }

    /// Access the persistence port, primarily for callers that need custom queries.
    pub fn repository(&self) -> &Arc<dyn ConfigurationRepository> {
        &self.repository
    }

    /// Return the stored global configuration or the built-in defaults when unset.
    pub async fn get_global_config(&self) -> Result<GlobalConfig, ConfigurationServiceError> {
        Ok(self
            .repository
            .get_global_config()
            .await?
            .unwrap_or_else(|| GlobalConfig {
                config: ConfigPatch::default(),
                updated_at: Utc::now(),
            }))
    }

    /// Validate and save the global configuration layer.
    pub async fn update_global_config(
        &self,
        config: ConfigPatch,
    ) -> Result<GlobalConfig, ConfigurationServiceError> {
        let global = GlobalConfig::new(config, Utc::now())?;
        self.repository.save_global_config(&global).await?;
        Ok(global)
    }

    /// List configuration templates.
    pub async fn list_templates(&self) -> Result<Vec<ConfigTemplate>, ConfigurationServiceError> {
        Ok(self.repository.list_templates().await?)
    }

    /// Fetch one configuration template.
    pub async fn get_template(
        &self,
        id: Uuid,
    ) -> Result<ConfigTemplate, ConfigurationServiceError> {
        self.repository
            .find_template(id)
            .await?
            .ok_or(ConfigurationServiceError::TemplateNotFound)
    }

    /// Create a configuration template.
    pub async fn create_template(
        &self,
        input: ConfigTemplateInput,
    ) -> Result<ConfigTemplate, ConfigurationServiceError> {
        let template = ConfigTemplate::create(input, Utc::now())?;
        self.repository.insert_template(&template).await?;
        Ok(template)
    }

    /// Update a configuration template.
    pub async fn update_template(
        &self,
        id: Uuid,
        input: ConfigTemplateInput,
    ) -> Result<ConfigTemplate, ConfigurationServiceError> {
        let mut template = self.get_template(id).await?;
        template.update(input, Utc::now())?;
        if !self.repository.update_template(&template).await? {
            return Err(ConfigurationServiceError::TemplateNotFound);
        }
        Ok(template)
    }

    /// Delete a configuration template. Returns whether it existed.
    pub async fn delete_template(&self, id: Uuid) -> Result<bool, ConfigurationServiceError> {
        Ok(self.repository.delete_template(id).await?)
    }

    /// List platform configuration overrides.
    pub async fn list_platform_configs(
        &self,
    ) -> Result<Vec<PlatformConfigOverride>, ConfigurationServiceError> {
        Ok(self.repository.list_platform_configs().await?)
    }

    /// Find a platform configuration override.
    pub async fn get_platform_config(
        &self,
        platform: Platform,
    ) -> Result<Option<PlatformConfigOverride>, ConfigurationServiceError> {
        Ok(self.repository.find_platform_config(platform).await?)
    }

    /// Validate and upsert a platform configuration override.
    pub async fn upsert_platform_config(
        &self,
        platform: Platform,
        config: ConfigPatch,
    ) -> Result<PlatformConfigOverride, ConfigurationServiceError> {
        let override_config = PlatformConfigOverride::new(platform, config, Utc::now())?;
        self.repository
            .save_platform_config(&override_config)
            .await?;
        Ok(override_config)
    }

    /// Delete a platform configuration override. Returns whether it existed.
    pub async fn delete_platform_config(
        &self,
        platform: Platform,
    ) -> Result<bool, ConfigurationServiceError> {
        Ok(self.repository.delete_platform_config(platform).await?)
    }

    /// List room configuration overrides.
    pub async fn list_room_configs(
        &self,
    ) -> Result<Vec<RoomConfigOverride>, ConfigurationServiceError> {
        Ok(self.repository.list_room_configs().await?)
    }

    /// Find a room configuration override.
    pub async fn get_room_config(
        &self,
        room_id: Uuid,
    ) -> Result<Option<RoomConfigOverride>, ConfigurationServiceError> {
        Ok(self.repository.find_room_config(room_id).await?)
    }

    /// Validate and upsert a room configuration override and template assignment.
    pub async fn upsert_room_config(
        &self,
        room_id: Uuid,
        template_id: Option<Uuid>,
        config: ConfigPatch,
    ) -> Result<RoomConfigOverride, ConfigurationServiceError> {
        if let Some(template_id) = template_id {
            self.get_template(template_id).await?;
        }
        let override_config = RoomConfigOverride::new(room_id, template_id, config, Utc::now())?;
        self.repository.save_room_config(&override_config).await?;
        Ok(override_config)
    }

    /// Delete a room configuration override. Returns whether it existed.
    pub async fn delete_room_config(
        &self,
        room_id: Uuid,
    ) -> Result<bool, ConfigurationServiceError> {
        Ok(self.repository.delete_room_config(room_id).await?)
    }

    /// List recording schedules.
    pub async fn list_schedules(
        &self,
    ) -> Result<Vec<RecordingSchedule>, ConfigurationServiceError> {
        Ok(self.repository.list_schedules().await?)
    }

    /// Fetch one recording schedule.
    pub async fn get_schedule(
        &self,
        id: Uuid,
    ) -> Result<RecordingSchedule, ConfigurationServiceError> {
        self.repository
            .find_schedule(id)
            .await?
            .ok_or(ConfigurationServiceError::ScheduleNotFound)
    }

    /// Create a recording schedule.
    pub async fn create_schedule(
        &self,
        input: RecordingScheduleInput,
    ) -> Result<RecordingSchedule, ConfigurationServiceError> {
        let schedule = RecordingSchedule::create(input, Utc::now())?;
        self.repository.insert_schedule(&schedule).await?;
        Ok(schedule)
    }

    /// Update a recording schedule.
    pub async fn update_schedule(
        &self,
        id: Uuid,
        input: RecordingScheduleInput,
    ) -> Result<RecordingSchedule, ConfigurationServiceError> {
        let mut schedule = self.get_schedule(id).await?;
        schedule.update(input, Utc::now())?;
        if !self.repository.update_schedule(&schedule).await? {
            return Err(ConfigurationServiceError::ScheduleNotFound);
        }
        Ok(schedule)
    }

    /// Delete a recording schedule. Returns whether it existed.
    pub async fn delete_schedule(&self, id: Uuid) -> Result<bool, ConfigurationServiceError> {
        Ok(self.repository.delete_schedule(id).await?)
    }

    /// Evaluate a stored schedule at a UTC instant.
    pub async fn is_schedule_allowed(
        &self,
        id: Uuid,
        now_utc: DateTime<Utc>,
        live_category: Option<&str>,
        server_timezone: &str,
    ) -> Result<bool, ConfigurationServiceError> {
        let schedule = self.get_schedule(id).await?;
        Ok(self
            .schedule_checker
            .is_allowed(&schedule, now_utc, live_category, server_timezone))
    }

    /// List saved proxies.
    pub async fn list_proxies(&self) -> Result<Vec<SavedProxy>, ConfigurationServiceError> {
        Ok(self.repository.list_proxies().await?)
    }

    /// Fetch one saved proxy.
    pub async fn get_proxy(&self, id: Uuid) -> Result<SavedProxy, ConfigurationServiceError> {
        self.repository
            .find_proxy(id)
            .await?
            .ok_or(ConfigurationServiceError::ProxyNotFound)
    }

    /// Create a saved proxy.
    pub async fn create_proxy(
        &self,
        input: ProxyInput,
    ) -> Result<SavedProxy, ConfigurationServiceError> {
        let proxy = SavedProxy::create(input, Utc::now())?;
        self.repository.insert_proxy(&proxy).await?;
        Ok(proxy)
    }

    /// Update a saved proxy.
    pub async fn update_proxy(
        &self,
        id: Uuid,
        input: ProxyInput,
    ) -> Result<SavedProxy, ConfigurationServiceError> {
        let mut proxy = self.get_proxy(id).await?;
        proxy.update(input, Utc::now())?;
        if !self.repository.update_proxy(&proxy).await? {
            return Err(ConfigurationServiceError::ProxyNotFound);
        }
        Ok(proxy)
    }

    /// Delete a saved proxy. Returns whether it existed.
    pub async fn delete_proxy(&self, id: Uuid) -> Result<bool, ConfigurationServiceError> {
        Ok(self.repository.delete_proxy(id).await?)
    }

    /// List all platform accounts.
    pub async fn list_accounts(&self) -> Result<Vec<PlatformAccount>, ConfigurationServiceError> {
        Ok(self.repository.list_accounts().await?)
    }

    /// List accounts for one platform.
    pub async fn list_accounts_for_platform(
        &self,
        platform: Platform,
    ) -> Result<Vec<PlatformAccount>, ConfigurationServiceError> {
        Ok(self.repository.list_accounts_for_platform(platform).await?)
    }

    /// Fetch one platform account.
    pub async fn get_account(
        &self,
        id: Uuid,
    ) -> Result<PlatformAccount, ConfigurationServiceError> {
        self.repository
            .find_account(id)
            .await?
            .ok_or(ConfigurationServiceError::AccountNotFound)
    }

    /// Create a platform account.
    pub async fn create_account(
        &self,
        input: AccountInput,
    ) -> Result<PlatformAccount, ConfigurationServiceError> {
        let account = PlatformAccount::create(input, Utc::now())?;
        self.repository.insert_account(&account).await?;
        Ok(account)
    }

    /// Update a platform account.
    pub async fn update_account(
        &self,
        id: Uuid,
        input: AccountInput,
    ) -> Result<PlatformAccount, ConfigurationServiceError> {
        let mut account = self.get_account(id).await?;
        account.update(input, Utc::now())?;
        if !self.repository.update_account(&account).await? {
            return Err(ConfigurationServiceError::AccountNotFound);
        }
        Ok(account)
    }

    /// Delete a platform account. Returns whether it existed.
    pub async fn delete_account(&self, id: Uuid) -> Result<bool, ConfigurationServiceError> {
        Ok(self.repository.delete_account(id).await?)
    }

    /// Resolve the effective configuration for a room on `platform`.
    ///
    /// Precedence is global defaults, platform overrides, assigned template, then room overrides.
    pub async fn effective_config(
        &self,
        room_id: Uuid,
        platform: Platform,
    ) -> Result<EffectiveConfig, ConfigurationServiceError> {
        let global = self
            .repository
            .get_global_config()
            .await?
            .map(|config| config.config)
            .unwrap_or_default();
        let platform_config = self
            .repository
            .find_platform_config(platform)
            .await?
            .map(|config| config.config);
        let room_config = self.repository.find_room_config(room_id).await?;
        let template_id = room_config.as_ref().and_then(|room| room.template_id);
        let template_config = match template_id {
            Some(id) => {
                let template = self.get_template(id).await?;
                if let Some(template_platform) = template.platform
                    && template_platform != platform
                {
                    return Err(ConfigurationServiceError::TemplatePlatformMismatch {
                        template_id: id,
                        template_platform,
                        platform,
                    });
                }
                Some(template.config)
            }
            None => None,
        };
        let room_patch = room_config.map(|room| room.config);

        EffectiveConfig::resolve_for_room(
            &global,
            platform_config.as_ref(),
            template_config.as_ref(),
            room_patch.as_ref(),
            template_id,
        )
        .map_err(ConfigurationServiceError::from)
    }

    /// Select account candidates for a room/platform scope, advancing round-robin state.
    pub async fn select_accounts(
        &self,
        scope_id: Uuid,
        platform: Platform,
        policy: &AccountSelectionPolicy,
        usage: AccountUsage,
        excluded: &HashSet<Uuid>,
    ) -> Result<AccountPoolSelection, ConfigurationServiceError> {
        let accounts = self.repository.list_accounts_for_platform(platform).await?;
        Ok(self
            .account_selector
            .select(scope_id, platform, policy, &accounts, usage, excluded))
    }

    /// Reset round-robin state for one scope.
    pub fn reset_account_rotation(&self, scope_id: Uuid) {
        self.account_selector.reset_scope(scope_id);
    }
}
