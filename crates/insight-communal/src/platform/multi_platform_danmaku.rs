//! Generic multi-platform danmaku source backed by `platforms-parser`.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::configuration::ConfigurationService;
use insight_application::danmaku::{DanmakuError, DanmakuSource, DanmakuStream, NewDanmaku};
use insight_domain::configuration::AccountUsage;
use insight_domain::platform::Platform;
use insight_domain::room::MonitorRoom;
use platforms_parser::danmaku::{
    ConnectionConfig, DanmuControlEvent, DanmuItem, DanmuMessage, ProviderRegistry,
};
use platforms_parser::extractor::error::ExtractorError;
use platforms_parser::extractor::factory::{ExtractorFactory, ExtractorSelection};
use tokio::sync::mpsc::Receiver;

use super::connection::{
    ConnectionRateLimitConfig, PlatformConnectionResolver, ResolvedPlatformConnection,
    rate_limit_retry_after,
};

const DEFAULT_EXTRACT_TIMEOUT: Duration = Duration::from_secs(20);

/// Connects to platform danmaku streams through `platforms-parser`.
#[derive(Clone)]
pub struct MultiPlatformDanmakuSource {
    http: reqwest::Client,
    cookie: Option<String>,
    extras: Option<HashMap<String, String>>,
    extract_timeout: Duration,
    configuration: Option<Arc<ConfigurationService>>,
    connection: Option<Arc<PlatformConnectionResolver>>,
    rate_limit_config: ConnectionRateLimitConfig,
}

impl MultiPlatformDanmakuSource {
    /// Create a source with optional cookies and platform-specific danmaku extras.
    pub fn new(
        http: reqwest::Client,
        cookie: Option<String>,
        extras: Option<HashMap<String, String>>,
    ) -> Self {
        Self {
            http,
            cookie,
            extras,
            extract_timeout: DEFAULT_EXTRACT_TIMEOUT,
            configuration: None,
            connection: None,
            rate_limit_config: ConnectionRateLimitConfig::default(),
        }
    }

    /// Override the bounded timeout used to enrich danmaku extras via extraction.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.extract_timeout = timeout;
        self
    }

    /// Attach configuration for account selection, saved proxies, and route rate limits.
    ///
    /// Extraction uses the resolved client and cookie. Explicit saved proxies are also passed to
    /// `ConnectionConfig::proxy`; direct and system routes leave provider-internal requests on
    /// `ProviderRegistry`'s shared client, while WebSocket transport stays direct unless a saved
    /// proxy is explicit.
    pub fn with_configuration(mut self, configuration: Arc<ConfigurationService>) -> Self {
        self.configuration = Some(configuration);
        self.rebuild_connection_resolver();
        self
    }

    /// Use a shared connection resolver for proxy clients and route rate limits.
    pub fn with_connection_resolver(mut self, connection: Arc<PlatformConnectionResolver>) -> Self {
        self.connection = Some(connection);
        self
    }

    /// Override the token-bucket and pause policy built with [`Self::with_configuration`].
    pub fn with_rate_limit_config(mut self, rate_limit_config: ConnectionRateLimitConfig) -> Self {
        self.rate_limit_config = rate_limit_config;
        self.rebuild_connection_resolver();
        self
    }

    fn rebuild_connection_resolver(&mut self) {
        if let Some(configuration) = &self.configuration {
            self.connection = Some(Arc::new(
                PlatformConnectionResolver::new(configuration.clone(), None)
                    .with_rate_limit_config(self.rate_limit_config),
            ));
        }
    }

    async fn note_rate_limit(
        &self,
        connection: Option<&ResolvedPlatformConnection>,
        platform: Platform,
        error: &ExtractorError,
    ) {
        let Some(retry_after) = rate_limit_retry_after(error) else {
            return;
        };
        let (Some(resolver), Some(connection)) = (&self.connection, connection) else {
            return;
        };
        resolver
            .record_rate_limit(connection, platform, retry_after)
            .await;
    }

    fn extraction_extras(&self) -> Option<serde_json::Value> {
        self.extras.as_ref().map(|extras| {
            serde_json::Value::Object(
                extras
                    .iter()
                    .map(|(key, value)| (key.clone(), serde_json::Value::String(value.clone())))
                    .collect(),
            )
        })
    }

    async fn enriched_extras(
        &self,
        room: &MonitorRoom,
        url: &str,
        connection: Option<&ResolvedPlatformConnection>,
    ) -> Option<HashMap<String, String>> {
        let mut merged = self.extras.clone().unwrap_or_default();
        let selection = if room.platform == Platform::Streamlink {
            ExtractorSelection::Streamlink
        } else {
            ExtractorSelection::Auto
        };
        let client = connection
            .map(|connection| connection.client.clone())
            .unwrap_or_else(|| self.http.clone());
        let cookie = connection
            .map(|connection| connection.cookie.clone())
            .unwrap_or_else(|| self.cookie.clone());
        let mut factory = ExtractorFactory::new(client);
        if let Some(connection) = connection {
            factory = factory.with_proxy(connection.proxy_target.clone());
            if let Some(proxy) = &connection.danmu_proxy {
                factory = factory.with_tunnel(Some(proxy.clone()));
            }
        }
        let Ok(extractor) =
            factory.create_extractor(url, cookie, self.extraction_extras(), selection)
        else {
            return (!merged.is_empty()).then_some(merged);
        };
        match tokio::time::timeout(self.extract_timeout, extractor.extract()).await {
            Ok(Ok(media)) => {
                if let Some(extras) = media.extras {
                    for (key, value) in extras {
                        merged.entry(key).or_insert(value);
                    }
                }
            }
            Ok(Err(error)) => {
                self.note_rate_limit(connection, room.platform, &error)
                    .await;
            }
            Err(_) => {}
        }
        (!merged.is_empty()).then_some(merged)
    }
}

#[async_trait]
impl DanmakuSource for MultiPlatformDanmakuSource {
    async fn connect(&self, room: &MonitorRoom) -> Result<Box<dyn DanmakuStream>, DanmakuError> {
        if !room.platform.supports_danmaku() {
            return Err(DanmakuError::Source(format!(
                "platform `{}` does not support danmaku",
                room.platform.as_str()
            )));
        }
        let url = room_url(room)?;
        let connection = if let Some(resolver) = &self.connection {
            let connection = resolver
                .resolve_connection(room, AccountUsage::Danmaku, self.cookie.as_deref())
                .await
                .map_err(|error| DanmakuError::Source(error.to_string()))?;
            if let Err(active) = resolver.wait_for_turn(&connection.route_label).await {
                return Err(DanmakuError::Source(active.message()));
            }
            Some(connection)
        } else {
            None
        };
        let extras = self.enriched_extras(room, &url, connection.as_ref()).await;
        if let Some(resolver) = &self.connection
            && let Some(connection) = &connection
            && let Err(active) = resolver.check_pause(&connection.route_label)
        {
            return Err(DanmakuError::Source(active.message()));
        }
        let cookies = connection
            .as_ref()
            .map(|connection| connection.cookie.clone())
            .unwrap_or_else(|| self.cookie.clone());
        let proxy = connection
            .as_ref()
            .and_then(|connection| connection.danmu_proxy.clone());
        let config = ConnectionConfig {
            cookies,
            extras,
            proxy,
            ..ConnectionConfig::default()
        };
        let danmu_room = ProviderRegistry::builtin()
            .resolve(&url, config)
            .map_err(|error| {
                DanmakuError::Source(format!(
                    "could not resolve {} danmaku room: {error}",
                    room.platform.as_str()
                ))
            })?;
        let receiver = danmu_room.connect().await.map_err(|error| {
            DanmakuError::Source(format!(
                "{} danmaku connection failed: {error}",
                room.platform.as_str()
            ))
        })?;
        Ok(Box::new(MultiPlatformDanmakuStream { receiver }))
    }
}

struct MultiPlatformDanmakuStream {
    receiver: Receiver<DanmuItem>,
}

#[async_trait]
impl DanmakuStream for MultiPlatformDanmakuStream {
    async fn next(&mut self) -> Result<Option<NewDanmaku>, DanmakuError> {
        loop {
            let Some(item) = self.receiver.recv().await else {
                return Ok(None);
            };
            match item {
                DanmuItem::Established => continue,
                DanmuItem::Control(DanmuControlEvent::StreamClosed { .. }) => return Ok(None),
                DanmuItem::Control(_) => continue,
                DanmuItem::Message(message) => {
                    if let Some(message) = map_message(message) {
                        return Ok(Some(message));
                    }
                }
            }
        }
    }
}

fn room_url(room: &MonitorRoom) -> Result<String, DanmakuError> {
    if let Some(url) = room
        .room_url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty())
    {
        return Ok(url.to_owned());
    }
    room.platform
        .default_room_url(&room.platform_room_id)
        .ok_or_else(|| {
            DanmakuError::Source(format!(
                "room has no URL and platform `{}` cannot derive one",
                room.platform.as_str()
            ))
        })
}

fn map_message(message: DanmuMessage) -> Option<NewDanmaku> {
    if message.content.trim().is_empty() {
        return None;
    }
    let platform_message_id = (!message.id.trim().is_empty()).then_some(message.id);
    let username = (!message.username.trim().is_empty()).then_some(message.username);
    Some(NewDanmaku {
        platform_message_id,
        username,
        content: message.content,
        received_at: chrono_time(message.timestamp),
    })
}

fn chrono_time(timestamp: jiff::Timestamp) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(timestamp.as_millisecond()).unwrap_or_else(Utc::now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::room::NewMonitorRoom;

    fn room(platform: Platform, id: &str) -> MonitorRoom {
        MonitorRoom::create(
            NewMonitorRoom::new(platform, id, 30),
            chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn rejects_platforms_without_a_danmaku_provider() {
        let source = MultiPlatformDanmakuSource::new(reqwest::Client::new(), None, None);
        for platform in [
            Platform::Acfun,
            Platform::Pandatv,
            Platform::Picarto,
            Platform::Weibo,
            Platform::Streamlink,
        ] {
            let error = source
                .connect(&room(platform, "12345"))
                .await
                .err()
                .expect("platform has no danmaku provider");
            let message = error.to_string();
            assert!(message.contains(platform.as_str()), "{message}");
            assert!(message.contains("does not support danmaku"), "{message}");
        }
    }

    #[test]
    fn builds_room_url_from_default_when_missing() {
        assert_eq!(
            room_url(&room(Platform::Bilibili, "123")).unwrap(),
            "https://live.bilibili.com/123"
        );
        assert!(matches!(
            room_url(&room(Platform::Streamlink, "not-a-url")),
            Err(DanmakuError::Source(_))
        ));
    }

    #[test]
    fn maps_chat_items_and_skips_empty_content() {
        let timestamp = jiff::Timestamp::from_millisecond(1_790_000_123_456).unwrap();
        let message = DanmuMessage::chat("m1", "u1", "Alice", "hello").with_timestamp(timestamp);
        let mapped = map_message(message).expect("chat is mapped");
        assert_eq!(mapped.platform_message_id.as_deref(), Some("m1"));
        assert_eq!(mapped.username.as_deref(), Some("Alice"));
        assert_eq!(mapped.content, "hello");
        assert_eq!(mapped.received_at.timestamp_millis(), 1_790_000_123_456);

        let gift = DanmuMessage::gift("m2", "u2", "Bob", "rose", 1);
        assert!(map_message(gift).is_none());
    }
}
