//! Use-case tests for configuration service orchestration.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::{TimeZone, Utc};
use insight_domain::configuration::{
    AccountInput, AccountPoolPolicy, AccountSelectionPolicy, AccountUsage, ConfigPatch,
    ConfigTemplate, ConfigurationError, GlobalConfig, PlatformAccount, PlatformConfigOverride,
    ProxyInput, ProxyRoute, ProxyScheme, RecordingSchedule, RecordingScheduleInput,
    RoomConfigOverride, SavedProxy, Weekday, WeeklyWindow,
};
use insight_domain::platform::Platform;
use insight_domain::ports::RepositoryError;
use uuid::Uuid;

use super::{ConfigurationRepository, ConfigurationService, ConfigurationServiceError};

#[derive(Default)]
struct MemoryState {
    global: Option<GlobalConfig>,
    templates: HashMap<Uuid, ConfigTemplate>,
    platforms: HashMap<Platform, PlatformConfigOverride>,
    rooms: HashMap<Uuid, RoomConfigOverride>,
    schedules: HashMap<Uuid, RecordingSchedule>,
    proxies: HashMap<Uuid, SavedProxy>,
    accounts: HashMap<Uuid, PlatformAccount>,
}

#[derive(Clone, Default)]
struct MemoryRepository {
    state: Arc<Mutex<MemoryState>>,
}

impl MemoryRepository {
    fn with_state<T>(
        &self,
        action: impl FnOnce(&mut MemoryState) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        action(&mut state)
    }
}

#[async_trait]
impl ConfigurationRepository for MemoryRepository {
    async fn get_global_config(&self) -> Result<Option<GlobalConfig>, RepositoryError> {
        self.with_state(|state| Ok(state.global.clone()))
    }

    async fn save_global_config(&self, config: &GlobalConfig) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.global = Some(config.clone());
            Ok(())
        })
    }

    async fn list_templates(&self) -> Result<Vec<ConfigTemplate>, RepositoryError> {
        self.with_state(|state| Ok(state.templates.values().cloned().collect()))
    }

    async fn find_template(&self, id: Uuid) -> Result<Option<ConfigTemplate>, RepositoryError> {
        self.with_state(|state| Ok(state.templates.get(&id).cloned()))
    }

    async fn insert_template(&self, template: &ConfigTemplate) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.templates.insert(template.id, template.clone());
            Ok(())
        })
    }

    async fn update_template(&self, template: &ConfigTemplate) -> Result<bool, RepositoryError> {
        self.with_state(|state| {
            if !state.templates.contains_key(&template.id) {
                return Ok(false);
            }
            state.templates.insert(template.id, template.clone());
            Ok(true)
        })
    }

    async fn delete_template(&self, id: Uuid) -> Result<bool, RepositoryError> {
        self.with_state(|state| Ok(state.templates.remove(&id).is_some()))
    }

    async fn list_platform_configs(&self) -> Result<Vec<PlatformConfigOverride>, RepositoryError> {
        self.with_state(|state| Ok(state.platforms.values().cloned().collect()))
    }

    async fn find_platform_config(
        &self,
        platform: Platform,
    ) -> Result<Option<PlatformConfigOverride>, RepositoryError> {
        self.with_state(|state| Ok(state.platforms.get(&platform).cloned()))
    }

    async fn save_platform_config(
        &self,
        config: &PlatformConfigOverride,
    ) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.platforms.insert(config.platform, config.clone());
            Ok(())
        })
    }

    async fn delete_platform_config(&self, platform: Platform) -> Result<bool, RepositoryError> {
        self.with_state(|state| Ok(state.platforms.remove(&platform).is_some()))
    }

    async fn list_room_configs(&self) -> Result<Vec<RoomConfigOverride>, RepositoryError> {
        self.with_state(|state| Ok(state.rooms.values().cloned().collect()))
    }

    async fn find_room_config(
        &self,
        room_id: Uuid,
    ) -> Result<Option<RoomConfigOverride>, RepositoryError> {
        self.with_state(|state| Ok(state.rooms.get(&room_id).cloned()))
    }

    async fn save_room_config(&self, config: &RoomConfigOverride) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.rooms.insert(config.room_id, config.clone());
            Ok(())
        })
    }

    async fn delete_room_config(&self, room_id: Uuid) -> Result<bool, RepositoryError> {
        self.with_state(|state| Ok(state.rooms.remove(&room_id).is_some()))
    }

    async fn list_schedules(&self) -> Result<Vec<RecordingSchedule>, RepositoryError> {
        self.with_state(|state| Ok(state.schedules.values().cloned().collect()))
    }

    async fn find_schedule(&self, id: Uuid) -> Result<Option<RecordingSchedule>, RepositoryError> {
        self.with_state(|state| Ok(state.schedules.get(&id).cloned()))
    }

    async fn insert_schedule(&self, schedule: &RecordingSchedule) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.schedules.insert(schedule.id, schedule.clone());
            Ok(())
        })
    }

    async fn update_schedule(&self, schedule: &RecordingSchedule) -> Result<bool, RepositoryError> {
        self.with_state(|state| {
            if !state.schedules.contains_key(&schedule.id) {
                return Ok(false);
            }
            state.schedules.insert(schedule.id, schedule.clone());
            Ok(true)
        })
    }

    async fn delete_schedule(&self, id: Uuid) -> Result<bool, RepositoryError> {
        self.with_state(|state| Ok(state.schedules.remove(&id).is_some()))
    }

    async fn list_proxies(&self) -> Result<Vec<SavedProxy>, RepositoryError> {
        self.with_state(|state| Ok(state.proxies.values().cloned().collect()))
    }

    async fn find_proxy(&self, id: Uuid) -> Result<Option<SavedProxy>, RepositoryError> {
        self.with_state(|state| Ok(state.proxies.get(&id).cloned()))
    }

    async fn insert_proxy(&self, proxy: &SavedProxy) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.proxies.insert(proxy.id, proxy.clone());
            Ok(())
        })
    }

    async fn update_proxy(&self, proxy: &SavedProxy) -> Result<bool, RepositoryError> {
        self.with_state(|state| {
            if !state.proxies.contains_key(&proxy.id) {
                return Ok(false);
            }
            state.proxies.insert(proxy.id, proxy.clone());
            Ok(true)
        })
    }

    async fn delete_proxy(&self, id: Uuid) -> Result<bool, RepositoryError> {
        self.with_state(|state| Ok(state.proxies.remove(&id).is_some()))
    }

    async fn list_accounts(&self) -> Result<Vec<PlatformAccount>, RepositoryError> {
        self.with_state(|state| Ok(state.accounts.values().cloned().collect()))
    }

    async fn list_accounts_for_platform(
        &self,
        platform: Platform,
    ) -> Result<Vec<PlatformAccount>, RepositoryError> {
        self.with_state(|state| {
            Ok(state
                .accounts
                .values()
                .filter(|account| account.platform == platform)
                .cloned()
                .collect())
        })
    }

    async fn find_account(&self, id: Uuid) -> Result<Option<PlatformAccount>, RepositoryError> {
        self.with_state(|state| Ok(state.accounts.get(&id).cloned()))
    }

    async fn insert_account(&self, account: &PlatformAccount) -> Result<(), RepositoryError> {
        self.with_state(|state| {
            state.accounts.insert(account.id, account.clone());
            Ok(())
        })
    }

    async fn update_account(&self, account: &PlatformAccount) -> Result<bool, RepositoryError> {
        self.with_state(|state| {
            if !state.accounts.contains_key(&account.id) {
                return Ok(false);
            }
            state.accounts.insert(account.id, account.clone());
            Ok(true)
        })
    }

    async fn delete_account(&self, id: Uuid) -> Result<bool, RepositoryError> {
        self.with_state(|state| Ok(state.accounts.remove(&id).is_some()))
    }
}

fn service() -> (ConfigurationService, Arc<MemoryRepository>) {
    let repository = Arc::new(MemoryRepository::default());
    (ConfigurationService::new(repository.clone()), repository)
}

#[tokio::test]
async fn resolves_effective_config_through_layers_and_template_assignment() {
    let (service, _) = service();
    service
        .update_global_config(ConfigPatch {
            poll_interval_secs: Some(30),
            download_engine: Some(insight_domain::configuration::RecordingEngine::Ffmpeg),
            ..ConfigPatch::default()
        })
        .await
        .unwrap();
    service
        .upsert_platform_config(
            Platform::Douyin,
            ConfigPatch {
                poll_interval_secs: Some(20),
                proxy_route: Some(ProxyRoute::Direct),
                ..ConfigPatch::default()
            },
        )
        .await
        .unwrap();
    let template = service
        .create_template(insight_domain::configuration::ConfigTemplateInput {
            name: "standard".to_string(),
            platform: Some(Platform::Douyin),
            config: ConfigPatch {
                poll_interval_secs: Some(10),
                output_format: Some(insight_domain::configuration::OutputFormat::Mp4),
                ..ConfigPatch::default()
            },
        })
        .await
        .unwrap();
    let room_id = Uuid::now_v7();
    service
        .upsert_room_config(
            room_id,
            Some(template.id),
            ConfigPatch {
                poll_interval_secs: Some(5),
                ..ConfigPatch::default()
            },
        )
        .await
        .unwrap();

    let effective = service
        .effective_config(room_id, Platform::Douyin)
        .await
        .unwrap();
    assert_eq!(effective.poll_interval_secs, 5);
    assert_eq!(effective.template_id, Some(template.id));
    assert_eq!(
        effective.download_engine,
        insight_domain::configuration::RecordingEngine::Ffmpeg
    );
    assert_eq!(
        effective.output_format,
        insight_domain::configuration::OutputFormat::Mp4
    );
    assert_eq!(effective.proxy_route, ProxyRoute::Direct);

    service.delete_room_config(room_id).await.unwrap();
    let effective = service
        .effective_config(room_id, Platform::Douyin)
        .await
        .unwrap();
    assert_eq!(effective.poll_interval_secs, 20);
    assert_eq!(effective.template_id, None);

    // Invalid updates are rejected before persistence.
    let error = service
        .update_template(
            template.id,
            insight_domain::configuration::ConfigTemplateInput {
                name: "standard".to_string(),
                platform: None,
                config: ConfigPatch {
                    poll_interval_secs: Some(0),
                    ..ConfigPatch::default()
                },
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(error, ConfigurationServiceError::Validation(_)));
}

#[tokio::test]
async fn rejects_missing_template_assignment() {
    let (service, _) = service();
    let room_id = Uuid::now_v7();
    let missing = Uuid::now_v7();
    let error = service
        .upsert_room_config(room_id, Some(missing), ConfigPatch::default())
        .await
        .unwrap_err();
    assert!(matches!(error, ConfigurationServiceError::TemplateNotFound));
}

#[tokio::test]
async fn proxy_account_and_schedule_crud_work_through_service() {
    let (service, _) = service();
    let proxy = service
        .create_proxy(ProxyInput {
            name: "main".to_string(),
            scheme: ProxyScheme::Http,
            host: "proxy.example".to_string(),
            port: 8080,
            username: None,
            password: None,
        })
        .await
        .unwrap();
    assert_eq!(service.get_proxy(proxy.id).await.unwrap().id, proxy.id);

    let account = service
        .create_account(AccountInput {
            platform: Platform::Douyin,
            name: "main".to_string(),
            enabled: true,
            cookie: Some("secret".to_string()),
            token: None,
            refresh_token: None,
            priority: 1,
            proxy_route: ProxyRoute::Saved(proxy.id),
            use_purpose: insight_domain::configuration::AccountPurpose::ALL,
        })
        .await
        .unwrap();
    assert_eq!(
        service.get_account(account.id).await.unwrap().id,
        account.id
    );

    let schedule = service
        .create_schedule(RecordingScheduleInput {
            name: "evening".to_string(),
            weekly_windows: vec![
                WeeklyWindow::from_hhmm(vec![Weekday::Monday], "20:00", "22:00", None).unwrap(),
            ],
            ..RecordingScheduleInput::default()
        })
        .await
        .unwrap();
    let monday = Utc.with_ymd_and_hms(2024, 12, 2, 20, 30, 0).unwrap();
    assert!(
        service
            .is_schedule_allowed(schedule.id, monday, None, "UTC")
            .await
            .unwrap()
    );

    let policy = AccountSelectionPolicy::pool(
        vec![account.id],
        AccountPoolPolicy::PreferOrdered,
        true,
        1,
        false,
        None,
    );
    let selection = service
        .select_accounts(
            Uuid::now_v7(),
            Platform::Douyin,
            &policy,
            AccountUsage::Check,
            &Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(selection.primary_id, Some(account.id));

    // Validation errors remain structured.
    let error = service
        .create_proxy(ProxyInput {
            name: "bad".to_string(),
            scheme: ProxyScheme::Http,
            host: "".to_string(),
            port: 8080,
            username: None,
            password: None,
        })
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ConfigurationServiceError::Validation(ConfigurationError::InvalidField { .. })
    ));
}

#[tokio::test]
async fn empty_schedule_filter_list_is_allowed() {
    let (service, _) = service();
    let schedule = service
        .create_schedule(RecordingScheduleInput {
            name: "always".to_string(),
            ..RecordingScheduleInput::default()
        })
        .await
        .unwrap();
    let now = Utc.with_ymd_and_hms(2024, 12, 2, 12, 0, 0).unwrap();
    assert!(
        service
            .is_schedule_allowed(schedule.id, now, None, "UTC")
            .await
            .unwrap()
    );
}
