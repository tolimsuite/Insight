//! Per-room platform connection resolution, proxy client caching, and route rate limiting.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, SecondsFormat, Utc};
use insight_application::configuration::{ConfigurationService, ConfigurationServiceError};
use insight_application::notification::NotificationService;
use insight_domain::configuration::{
    AccountUsage, EffectiveConfig, PlatformAccount, ProxyRoute, SavedProxy,
};
use insight_domain::notification::{
    NotificationCategory, NotificationEvent, NotificationEventKind, NotificationLanguage,
    NotificationPriority,
};
use insight_domain::platform::Platform;
use insight_domain::room::MonitorRoom;
use platforms_parser::danmaku::DanmuProxy;
use platforms_parser::extractor::error::ExtractorError;
use platforms_parser::proxy::{ProxyEndpoint, ProxyTarget};
use serde_json::json;
use thiserror::Error;
use uuid::Uuid;

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const REDIRECT_LIMIT: usize = 5;
const MIN_PAUSE_SECS: u64 = 1;
const MAX_PAUSE_SECS: u64 = 900;
const DEFAULT_PAUSE_SECS: u64 = 60;

/// Token-bucket and backoff policy for one canonical platform connection route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConnectionRateLimitConfig {
    /// Sustained requests allowed per minute on one route.
    pub requests_per_minute: u32,
    /// Token-bucket burst capacity.
    pub burst_size: u32,
    /// Pause applied when a rate limit carries no retry delay.
    pub default_retry_after_secs: u64,
}

impl Default for ConnectionRateLimitConfig {
    fn default() -> Self {
        Self {
            requests_per_minute: 60,
            burst_size: 10,
            default_retry_after_secs: DEFAULT_PAUSE_SECS,
        }
    }
}

impl ConnectionRateLimitConfig {
    fn rate_per_second(self) -> f64 {
        f64::from(self.requests_per_minute.max(1)) / 60.0
    }

    fn capacity(self) -> f64 {
        f64::from(self.burst_size.max(1))
    }
}

/// Errors returned while resolving one room connection.
#[derive(Debug, Error)]
pub enum PlatformConnectionError {
    /// Configuration resolution or account selection failed.
    #[error("failed to resolve platform configuration: {0}")]
    Configuration(String),
    /// The selected account disappeared after pool selection.
    #[error("platform account {0} was not found")]
    AccountNotFound(Uuid),
    /// A selected saved proxy no longer exists.
    #[error("saved proxy {0} was not found")]
    ProxyNotFound(Uuid),
    /// A saved proxy cannot be used by the platform HTTP client.
    #[error("saved proxy {0} is invalid: {1}")]
    InvalidProxy(Uuid, &'static str),
    /// The route-specific HTTP client could not be built.
    #[error("failed to initialize platform HTTP client")]
    ClientBuild,
}

/// An active route pause that prevents platform requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitActive {
    remaining: Duration,
}

impl RateLimitActive {
    /// Time left until the route may be used again.
    pub fn remaining(self) -> Duration {
        self.remaining
    }

    /// Safe error text naming the pause deadline without leaking route credentials.
    pub fn message(self) -> String {
        rate_limit_message(Utc::now(), self.remaining)
    }
}

/// The resolved HTTP client, credentials, proxy routing, and limiter key for one room.
#[derive(Clone)]
pub struct ResolvedPlatformConnection {
    pub(crate) client: reqwest::Client,
    pub(crate) cookie: Option<String>,
    pub(crate) proxy_target: ProxyTarget,
    pub(crate) danmu_proxy: Option<DanmuProxy>,
    pub(crate) route_label: String,
    pub(crate) route_kind: &'static str,
    pub(crate) account_id: Option<Uuid>,
}

impl ResolvedPlatformConnection {
    /// Canonical rate-limit key for this route.
    pub fn route_label(&self) -> &str {
        &self.route_label
    }

    /// Safe route kind (`direct`, `system`, or `saved`).
    pub fn route_kind(&self) -> &'static str {
        self.route_kind
    }

    /// Selected account identifier, when an account was used.
    pub fn account_id(&self) -> Option<Uuid> {
        self.account_id
    }

    /// Route-specific HTTP client.
    pub fn client(&self) -> &reqwest::Client {
        &self.client
    }
}

/// Resolves platform configuration, accounts, proxies, and rate limits per room and usage.
#[derive(Clone)]
pub struct PlatformConnectionResolver {
    configuration: Arc<ConfigurationService>,
    notifications: Option<Arc<NotificationService>>,
    rate_limit: ConnectionRateLimitConfig,
    request_timeout: Duration,
    routes: Arc<tokio::sync::Mutex<HashMap<String, CachedRoute>>>,
    limiters: Arc<Mutex<HashMap<String, ConnectionRateState>>>,
}

impl PlatformConnectionResolver {
    /// Create a resolver using the given configuration and optional notification service.
    pub fn new(
        configuration: Arc<ConfigurationService>,
        notifications: Option<Arc<NotificationService>>,
    ) -> Self {
        Self {
            configuration,
            notifications,
            rate_limit: ConnectionRateLimitConfig::default(),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            routes: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
            limiters: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Attach a notification service for platform rate-limit alerts.
    pub fn with_notifications(mut self, notifications: Arc<NotificationService>) -> Self {
        self.notifications = Some(notifications);
        self
    }

    /// Override the per-route token bucket and pause policy.
    pub fn with_rate_limit_config(mut self, rate_limit: ConnectionRateLimitConfig) -> Self {
        self.rate_limit = rate_limit;
        self
    }

    /// Override the timeout applied to route-specific HTTP clients.
    pub fn with_request_timeout(mut self, request_timeout: Duration) -> Self {
        self.request_timeout = request_timeout;
        self
    }

    /// Resolve the effective route, account cookie, client, and proxy routing for one room.
    pub async fn resolve_connection(
        &self,
        room: &MonitorRoom,
        usage: AccountUsage,
        fallback_cookie: Option<&str>,
    ) -> Result<ResolvedPlatformConnection, PlatformConnectionError> {
        let effective = self
            .configuration
            .effective_config(room.id, room.platform)
            .await
            .map_err(|error| PlatformConnectionError::Configuration(error.to_string()))?;
        let excluded = HashSet::new();
        let selection = self
            .configuration
            .select_accounts(
                room.id,
                room.platform,
                &effective.account_selection,
                usage,
                &excluded,
            )
            .await
            .map_err(|error| PlatformConnectionError::Configuration(error.to_string()))?;
        let account = match selection.primary_id {
            Some(account_id) => Some(self.configuration.get_account(account_id).await.map_err(
                |error| match error {
                    ConfigurationServiceError::AccountNotFound => {
                        PlatformConnectionError::AccountNotFound(account_id)
                    }
                    other => PlatformConnectionError::Configuration(other.to_string()),
                },
            )?),
            None => None,
        };
        let route = resolve_route(&effective, account.as_ref());
        let route_label = canonical_route_label(&route);
        let route_kind = canonical_route_kind(&route);
        let cached = self.cached_route(&route, &route_label).await?;
        let cookie = resolve_cookie(account.as_ref(), fallback_cookie);
        Ok(ResolvedPlatformConnection {
            client: cached.client,
            cookie,
            proxy_target: cached.proxy_target,
            danmu_proxy: cached.danmu_proxy,
            route_label,
            route_kind,
            account_id: account.map(|account| account.id),
        })
    }

    async fn cached_route(
        &self,
        route: &ProxyRoute,
        route_label: &str,
    ) -> Result<CachedRoute, PlatformConnectionError> {
        {
            let routes = self.routes.lock().await;
            if let Some(cached) = routes.get(route_label) {
                return Ok(cached.clone());
            }
        }
        let cached = self.build_route(route).await?;
        let mut routes = self.routes.lock().await;
        if let Some(existing) = routes.get(route_label) {
            return Ok(existing.clone());
        }
        routes.insert(route_label.to_owned(), cached.clone());
        Ok(cached)
    }

    async fn build_route(
        &self,
        route: &ProxyRoute,
    ) -> Result<CachedRoute, PlatformConnectionError> {
        let builder = reqwest::Client::builder()
            .timeout(self.request_timeout)
            .redirect(reqwest::redirect::Policy::limited(REDIRECT_LIMIT));
        match route {
            ProxyRoute::Direct | ProxyRoute::Inherit => {
                let client = builder
                    .no_proxy()
                    .build()
                    .map_err(|_| PlatformConnectionError::ClientBuild)?;
                Ok(CachedRoute {
                    client,
                    proxy_target: ProxyTarget::Direct,
                    danmu_proxy: None,
                })
            }
            ProxyRoute::System => {
                let client = builder
                    .build()
                    .map_err(|_| PlatformConnectionError::ClientBuild)?;
                Ok(CachedRoute {
                    client,
                    proxy_target: ProxyTarget::System,
                    danmu_proxy: None,
                })
            }
            ProxyRoute::Saved(proxy_id) => {
                let saved = self
                    .configuration
                    .get_proxy(*proxy_id)
                    .await
                    .map_err(|error| match error {
                        ConfigurationServiceError::ProxyNotFound => {
                            PlatformConnectionError::ProxyNotFound(*proxy_id)
                        }
                        other => PlatformConnectionError::Configuration(other.to_string()),
                    })?;
                let proxy_url = format_saved_proxy_url(*proxy_id, &saved)?;
                let proxy = reqwest::Proxy::all(&proxy_url).map_err(|_| {
                    PlatformConnectionError::InvalidProxy(*proxy_id, "proxy URL is not supported")
                })?;
                let client = builder
                    .proxy(proxy)
                    .build()
                    .map_err(|_| PlatformConnectionError::ClientBuild)?;
                let login = saved
                    .username
                    .as_ref()
                    .zip(saved.password.as_ref())
                    .map(|(username, password)| (username.clone(), password.clone()));
                let endpoint = ProxyEndpoint::new(saved.display_url(), login);
                let danmu_proxy = DanmuProxy::new(endpoint.clone()).map_err(|_| {
                    PlatformConnectionError::InvalidProxy(*proxy_id, "proxy URL is not supported")
                })?;
                Ok(CachedRoute {
                    client,
                    proxy_target: ProxyTarget::Explicit(endpoint),
                    danmu_proxy: Some(danmu_proxy),
                })
            }
        }
    }

    /// Wait for a token on the route bucket, or fail immediately while paused.
    pub async fn wait_for_turn(&self, route_label: &str) -> Result<(), RateLimitActive> {
        loop {
            let outcome = {
                let now = Instant::now();
                let mut limiters = self
                    .limiters
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                let rate_limit = self.rate_limit;
                let state = limiters
                    .entry(route_label.to_owned())
                    .or_insert_with(|| ConnectionRateState::new(now, rate_limit));
                state.try_acquire(now, rate_limit)
            };
            match outcome {
                AcquireOutcome::Ready => return Ok(()),
                AcquireOutcome::Paused(remaining) => return Err(RateLimitActive { remaining }),
                AcquireOutcome::Wait(wait) => {
                    tokio::time::sleep(wait.max(Duration::from_millis(1))).await;
                }
            }
        }
    }

    /// Check the route pause without consuming a token.
    pub fn check_pause(&self, route_label: &str) -> Result<(), RateLimitActive> {
        let now = Instant::now();
        let limiters = self
            .limiters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match limiters
            .get(route_label)
            .and_then(|state| state.pause_remaining(now))
        {
            Some(remaining) => Err(RateLimitActive { remaining }),
            None => Ok(()),
        }
    }

    /// Pause the route after a platform rate-limit response and publish a safe alert.
    pub async fn record_rate_limit(
        &self,
        connection: &ResolvedPlatformConnection,
        platform: Platform,
        retry_after: Option<Duration>,
    ) {
        let now = Instant::now();
        let delay = {
            let mut limiters = self
                .limiters
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let rate_limit = self.rate_limit;
            let state = limiters
                .entry(connection.route_label.clone())
                .or_insert_with(|| ConnectionRateState::new(now, rate_limit));
            state.record_pause(now, retry_after, rate_limit)
        };
        tracing::warn!(
            platform = platform.as_str(),
            route_kind = connection.route_kind,
            retry_after_secs = delay.as_secs(),
            "platform rate limit pause activated"
        );
        if let Some(notifications) = &self.notifications {
            let occurred_at = Utc::now();
            let event = NotificationEvent::new(
                NotificationEventKind::Custom("platform_rate_limited".to_string()),
                NotificationPriority::High,
                format!("{} platform rate limited", platform.display_name()),
                format!(
                    "{} requests through the {} connection are paused for {} seconds",
                    platform.display_name(),
                    connection.route_kind,
                    delay.as_secs()
                ),
                NotificationLanguage::En,
                occurred_at,
            )
            .with_category(NotificationCategory::System)
            .with_data(json!({
                "platform": platform.as_str(),
                "route_kind": connection.route_kind,
                "retry_after_secs": delay.as_secs(),
            }));
            if let Err(error) = notifications.publish(event, occurred_at).await {
                tracing::warn!(
                    %error,
                    platform = platform.as_str(),
                    route_kind = connection.route_kind,
                    "platform rate-limit notification failed"
                );
            }
        }
    }
}

#[derive(Clone)]
struct CachedRoute {
    client: reqwest::Client,
    proxy_target: ProxyTarget,
    danmu_proxy: Option<DanmuProxy>,
}

#[derive(Debug, Clone)]
struct ConnectionRateState {
    tokens: f64,
    last_refill: Instant,
    paused_until: Option<Instant>,
}

enum AcquireOutcome {
    Ready,
    Wait(Duration),
    Paused(Duration),
}

impl ConnectionRateState {
    fn new(now: Instant, config: ConnectionRateLimitConfig) -> Self {
        Self {
            tokens: config.capacity(),
            last_refill: now,
            paused_until: None,
        }
    }

    fn refill(&mut self, now: Instant, config: ConnectionRateLimitConfig) {
        if now > self.last_refill {
            let elapsed = now.duration_since(self.last_refill);
            self.tokens = (self.tokens + elapsed.as_secs_f64() * config.rate_per_second())
                .min(config.capacity());
            self.last_refill = now;
        }
    }

    fn pause_remaining(&self, now: Instant) -> Option<Duration> {
        self.paused_until
            .and_then(|until| (until > now).then(|| until.duration_since(now)))
    }

    fn record_pause(
        &mut self,
        now: Instant,
        retry_after: Option<Duration>,
        config: ConnectionRateLimitConfig,
    ) -> Duration {
        let requested =
            retry_after.unwrap_or_else(|| Duration::from_secs(config.default_retry_after_secs));
        let delay = requested.clamp(
            Duration::from_secs(MIN_PAUSE_SECS),
            Duration::from_secs(MAX_PAUSE_SECS),
        );
        self.paused_until = Some(now + delay);
        delay
    }

    fn try_acquire(&mut self, now: Instant, config: ConnectionRateLimitConfig) -> AcquireOutcome {
        if let Some(remaining) = self.pause_remaining(now) {
            return AcquireOutcome::Paused(remaining);
        }
        self.refill(now, config);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            AcquireOutcome::Ready
        } else {
            let missing = 1.0 - self.tokens;
            let wait = Duration::from_secs_f64(missing / config.rate_per_second());
            AcquireOutcome::Wait(wait)
        }
    }
}

fn resolve_route(effective: &EffectiveConfig, account: Option<&PlatformAccount>) -> ProxyRoute {
    let account_route = account
        .map(|account| account.proxy_route.clone())
        .unwrap_or(ProxyRoute::Inherit);
    match account_route.resolve_over(effective.proxy_route.clone()) {
        ProxyRoute::Inherit => ProxyRoute::Direct,
        route => route,
    }
}

fn canonical_route_label(route: &ProxyRoute) -> String {
    match route {
        ProxyRoute::Direct | ProxyRoute::Inherit => "direct".to_string(),
        ProxyRoute::System => "system".to_string(),
        ProxyRoute::Saved(proxy_id) => format!("saved:{proxy_id}"),
    }
}

fn canonical_route_kind(route: &ProxyRoute) -> &'static str {
    match route {
        ProxyRoute::Direct | ProxyRoute::Inherit => "direct",
        ProxyRoute::System => "system",
        ProxyRoute::Saved(_) => "saved",
    }
}

fn resolve_cookie(account: Option<&PlatformAccount>, fallback: Option<&str>) -> Option<String> {
    if let Some(account) = account {
        if let Some(cookie) = account
            .cookie
            .as_deref()
            .map(str::trim)
            .filter(|cookie| !cookie.is_empty())
        {
            return Some(cookie.to_owned());
        }
        if let Some(token) = account
            .token
            .as_deref()
            .map(str::trim)
            .filter(|token| token_is_cookie_header(token))
        {
            return Some(token.to_owned());
        }
    }
    fallback
        .map(str::trim)
        .filter(|cookie| !cookie.is_empty())
        .map(str::to_owned)
}

fn token_is_cookie_header(token: &str) -> bool {
    if token.is_empty()
        || token.to_ascii_lowercase().starts_with("bearer ")
        || token.chars().any(char::is_control)
    {
        return false;
    }
    let mut saw_pair = false;
    for pair in token
        .split(';')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
    {
        let Some((name, _)) = pair.split_once('=') else {
            return false;
        };
        if name.trim().is_empty() {
            return false;
        }
        saw_pair = true;
    }
    saw_pair
}

fn format_saved_proxy_url(
    proxy_id: Uuid,
    proxy: &SavedProxy,
) -> Result<String, PlatformConnectionError> {
    let base = proxy.display_url();
    let Some((scheme, authority)) = base.split_once("://") else {
        return Err(PlatformConnectionError::InvalidProxy(
            proxy_id,
            "proxy address is invalid",
        ));
    };
    let formatted = match (proxy.username.as_deref(), proxy.password.as_deref()) {
        (Some(username), Some(password)) => format!(
            "{scheme}://{}:{}@{authority}",
            percent_encode_userinfo(username),
            percent_encode_userinfo(password)
        ),
        (None, None) => base.clone(),
        _ => {
            return Err(PlatformConnectionError::InvalidProxy(
                proxy_id,
                "proxy credentials are incomplete",
            ));
        }
    };
    reqwest::Url::parse(&formatted)
        .map_err(|_| PlatformConnectionError::InvalidProxy(proxy_id, "proxy address is invalid"))?;
    Ok(formatted)
}

fn percent_encode_userinfo(value: &str) -> String {
    use std::fmt::Write as _;

    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            let _ = write!(&mut encoded, "%{byte:02X}");
        }
    }
    encoded
}

fn rate_limit_message(now: DateTime<Utc>, remaining: Duration) -> String {
    let seconds = remaining.as_secs().clamp(MIN_PAUSE_SECS, MAX_PAUSE_SECS) as i64;
    let until = now + chrono::Duration::seconds(seconds);
    format!(
        "rate limited until {}",
        until.to_rfc3339_opts(SecondsFormat::Secs, true)
    )
}

pub(crate) fn rate_limit_retry_after(error: &ExtractorError) -> Option<Option<Duration>> {
    match error {
        ExtractorError::RateLimited { retry_after, .. } => Some(*retry_after),
        ExtractorError::HttpError(http) => match http.status().map(|status| status.as_u16()) {
            Some(429 | 503) => Some(None),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use insight_domain::configuration::{AccountInput, AccountPurpose, ProxyInput, ProxyScheme};

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_790_000_000, 0).expect("valid timestamp")
    }

    fn saved_proxy(input: ProxyInput) -> SavedProxy {
        SavedProxy::create(input, now()).expect("valid proxy")
    }

    fn account(cookie: Option<&str>, token: Option<&str>) -> PlatformAccount {
        PlatformAccount::create(
            AccountInput {
                platform: Platform::Douyin,
                name: "account".to_string(),
                enabled: true,
                cookie: cookie.map(str::to_owned),
                token: token.map(str::to_owned),
                refresh_token: None,
                priority: 0,
                proxy_route: ProxyRoute::Inherit,
                use_purpose: AccountPurpose::ALL,
            },
            now(),
        )
        .expect("valid account")
    }

    #[test]
    fn formats_saved_proxy_url_with_encoded_login_and_redacts_display() {
        let proxy = saved_proxy(ProxyInput {
            name: "proxy".to_string(),
            scheme: ProxyScheme::Http,
            host: "proxy.example".to_string(),
            port: 8080,
            username: Some("us@r".to_string()),
            password: Some("p%41 @:x/%".to_string()),
        });
        assert_eq!(proxy.display_url(), "http://proxy.example:8080");
        assert!(!proxy.display_url().contains("us@r"));
        assert!(!proxy.display_url().contains("p%41"));
        let url = format_saved_proxy_url(proxy.id, &proxy).expect("proxy URL formats");
        assert_eq!(
            url,
            "http://us%40r:p%2541%20%40%3Ax%2F%25@proxy.example:8080"
        );
        assert!(reqwest::Url::parse(&url).is_ok());
    }

    #[test]
    fn formats_ipv6_saved_proxy_without_credentials() {
        let proxy = saved_proxy(ProxyInput {
            name: "v6".to_string(),
            scheme: ProxyScheme::Socks5h,
            host: "[::1]".to_string(),
            port: 1080,
            username: None,
            password: None,
        });
        assert_eq!(proxy.display_url(), "socks5h://[::1]:1080");
        assert_eq!(
            format_saved_proxy_url(proxy.id, &proxy).expect("proxy URL formats"),
            "socks5h://[::1]:1080"
        );
    }

    #[test]
    fn route_labels_are_canonical_and_credential_free() {
        let proxy_id = Uuid::now_v7();
        assert_eq!(canonical_route_label(&ProxyRoute::Direct), "direct");
        assert_eq!(canonical_route_label(&ProxyRoute::System), "system");
        assert_eq!(
            canonical_route_label(&ProxyRoute::Saved(proxy_id)),
            format!("saved:{proxy_id}")
        );
        assert_eq!(canonical_route_kind(&ProxyRoute::Direct), "direct");
        assert_eq!(canonical_route_kind(&ProxyRoute::System), "system");
        assert_eq!(canonical_route_kind(&ProxyRoute::Saved(proxy_id)), "saved");
    }

    #[test]
    fn concrete_account_proxy_route_overrides_effective_route() {
        let effective = EffectiveConfig {
            proxy_route: ProxyRoute::Saved(Uuid::now_v7()),
            ..EffectiveConfig::default()
        };
        let mut account = account(None, None);
        account.proxy_route = ProxyRoute::Direct;
        assert_eq!(
            resolve_route(&effective, Some(&account)),
            ProxyRoute::Direct
        );
        account.proxy_route = ProxyRoute::Inherit;
        assert_eq!(
            resolve_route(&effective, Some(&account)),
            effective.proxy_route
        );
        assert_eq!(resolve_route(&effective, None), effective.proxy_route);
    }

    #[test]
    fn cookie_selection_prefers_account_cookie_then_cookie_shaped_token_then_fallback() {
        let with_cookie = account(Some(" session=account "), Some("session=token"));
        assert_eq!(
            resolve_cookie(Some(&with_cookie), Some("session=global")).as_deref(),
            Some("session=account")
        );

        let with_token = account(None, Some("session=token; theme=dark"));
        assert_eq!(
            resolve_cookie(Some(&with_token), Some("session=global")).as_deref(),
            Some("session=token; theme=dark")
        );

        let bearer = account(None, Some("Bearer session=token"));
        assert_eq!(
            resolve_cookie(Some(&bearer), Some("session=global")).as_deref(),
            Some("session=global")
        );

        let opaque = account(None, Some("eyJhbGciOiJIUzI1NiJ9.payload.signature"));
        assert_eq!(
            resolve_cookie(Some(&opaque), Some("session=global")).as_deref(),
            Some("session=global")
        );

        assert_eq!(
            resolve_cookie(None, Some("session=global")).as_deref(),
            Some("session=global")
        );
        assert_eq!(resolve_cookie(None, Some("  ")), None);
    }

    #[test]
    fn limiter_burst_refills_and_pause_backoff_is_clamped() {
        let config = ConnectionRateLimitConfig::default();
        let base = Instant::now();
        let mut state = ConnectionRateState::new(base, config);
        assert!(matches!(
            state.try_acquire(base, config),
            AcquireOutcome::Ready
        ));
        assert!(matches!(
            state.try_acquire(base, config),
            AcquireOutcome::Ready
        ));
        for _ in 0..8 {
            assert!(matches!(
                state.try_acquire(base, config),
                AcquireOutcome::Ready
            ));
        }
        match state.try_acquire(base, config) {
            AcquireOutcome::Wait(wait) => {
                assert!(wait >= Duration::from_millis(900), "{wait:?}");
                assert!(wait <= Duration::from_secs(1), "{wait:?}");
            }
            _ => panic!("burst should be exhausted"),
        }
        assert!(matches!(
            state.try_acquire(base + Duration::from_secs(1), config),
            AcquireOutcome::Ready
        ));

        let pause_at = base + Duration::from_secs(2);
        assert_eq!(
            state.record_pause(pause_at, None, config),
            Duration::from_secs(60)
        );
        assert_eq!(
            state.pause_remaining(pause_at + Duration::from_secs(10)),
            Some(Duration::from_secs(50))
        );
        assert!(matches!(
            state.try_acquire(pause_at + Duration::from_secs(10), config),
            AcquireOutcome::Paused(remaining) if remaining == Duration::from_secs(50)
        ));
        assert_eq!(
            state.pause_remaining(pause_at + Duration::from_secs(60)),
            None
        );

        assert_eq!(
            state.record_pause(pause_at, Some(Duration::from_millis(1)), config),
            Duration::from_secs(1)
        );
        assert_eq!(
            state.record_pause(pause_at, Some(Duration::from_secs(5000)), config),
            Duration::from_secs(900)
        );
    }

    #[test]
    fn rate_limit_message_is_utc_and_bounded() {
        let now = Utc.with_ymd_and_hms(2024, 12, 2, 10, 30, 0).unwrap();
        assert_eq!(
            rate_limit_message(now, Duration::from_secs(30)),
            "rate limited until 2024-12-02T10:30:30Z"
        );
        assert_eq!(
            rate_limit_message(now, Duration::from_secs(5000)),
            "rate limited until 2024-12-02T10:45:00Z"
        );
    }
}
