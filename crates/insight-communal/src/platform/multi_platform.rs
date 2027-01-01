//! Generic multi-platform live status probe and stream URL resolver.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use insight_application::configuration::ConfigurationService;
use insight_application::notification::NotificationService;
use insight_domain::configuration::AccountUsage;
use insight_domain::platform::Platform;
use insight_domain::ports::{LiveStatusProbe, LiveStatusProbeError, LiveStreamProvider};
use insight_domain::room::MonitorRoom;
use insight_domain::session::{LiveRoomObservation, LiveStatus};
use platforms_parser::extractor::error::ExtractorError;
use platforms_parser::extractor::factory::{ExtractorFactory, ExtractorSelection};
use platforms_parser::extractor::platform_extractor::PlatformExtractor;
use platforms_parser::media::{MediaInfo, StreamInfo};

use super::connection::{
    ConnectionRateLimitConfig, PlatformConnectionResolver, ResolvedPlatformConnection,
    rate_limit_retry_after,
};

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Probes live status and resolves playback URLs through `platforms-parser`.
#[derive(Clone)]
pub struct MultiPlatformLiveProbe {
    http: reqwest::Client,
    cookie: Option<String>,
    extras: Option<serde_json::Value>,
    timeout: Duration,
    configuration: Option<Arc<ConfigurationService>>,
    notifications: Option<Arc<NotificationService>>,
    connection: Option<Arc<PlatformConnectionResolver>>,
    rate_limit_config: ConnectionRateLimitConfig,
}

impl MultiPlatformLiveProbe {
    /// Create a probe with optional cookies and platform-specific extractor extras.
    pub fn new(
        http: reqwest::Client,
        cookie: Option<String>,
        extras: Option<serde_json::Value>,
    ) -> Self {
        Self {
            http,
            cookie,
            extras,
            timeout: DEFAULT_REQUEST_TIMEOUT,
            configuration: None,
            notifications: None,
            connection: None,
            rate_limit_config: ConnectionRateLimitConfig::default(),
        }
    }

    /// Create a probe with platform extras expressed as a string map.
    pub fn with_extras_map(
        http: reqwest::Client,
        cookie: Option<String>,
        extras: Option<HashMap<String, String>>,
    ) -> Self {
        let extras = extras.map(|extras| {
            serde_json::Value::Object(
                extras
                    .into_iter()
                    .map(|(key, value)| (key, serde_json::Value::String(value)))
                    .collect(),
            )
        });
        Self::new(http, cookie, extras)
    }

    /// Override the bounded timeout used for extraction and URL resolution.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Attach configuration so checks resolve selected accounts, proxies, and route rate limits.
    pub fn with_configuration(mut self, configuration: Arc<ConfigurationService>) -> Self {
        self.configuration = Some(configuration);
        self.rebuild_connection_resolver();
        self
    }

    /// Attach the notification service used for platform rate-limit alerts.
    pub fn with_notifications(mut self, notifications: Arc<NotificationService>) -> Self {
        self.notifications = Some(notifications);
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
                PlatformConnectionResolver::new(configuration.clone(), self.notifications.clone())
                    .with_rate_limit_config(self.rate_limit_config),
            ));
        }
    }

    async fn resolve_request_connection(
        &self,
        room: &MonitorRoom,
        usage: AccountUsage,
    ) -> Result<Option<ResolvedPlatformConnection>, LiveStatusProbeError> {
        let Some(connection) = &self.connection else {
            return Ok(None);
        };
        let resolved = connection
            .resolve_connection(room, usage, self.cookie.as_deref())
            .await
            .map_err(|error| LiveStatusProbeError::RequestFailed(error.to_string()))?;
        if let Err(active) = connection.wait_for_turn(&resolved.route_label).await {
            return Err(LiveStatusProbeError::RequestFailed(active.message()));
        }
        Ok(Some(resolved))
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

    fn extractor_for(
        &self,
        room: &MonitorRoom,
        url: &str,
        connection: Option<&ResolvedPlatformConnection>,
    ) -> Result<Box<dyn PlatformExtractor>, LiveStatusProbeError> {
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
        factory
            .create_extractor(url, cookie, self.extras.clone(), selection)
            .map_err(|error| map_extractor_error(room.platform, &error))
    }
}

#[async_trait]
impl LiveStatusProbe for MultiPlatformLiveProbe {
    async fn probe(&self, room: &MonitorRoom) -> Result<LiveRoomObservation, LiveStatusProbeError> {
        let url = resolve_room_url(room)?;
        let connection = self
            .resolve_request_connection(room, AccountUsage::Check)
            .await?;
        let extractor = self.extractor_for(room, &url, connection.as_ref())?;
        let media = match tokio::time::timeout(self.timeout, extractor.extract()).await {
            Ok(Ok(media)) => media,
            Ok(Err(error)) if is_offline_error(&error) => {
                return Ok(LiveRoomObservation {
                    status: LiveStatus::Offline,
                    viewer_count: None,
                });
            }
            Ok(Err(error)) => {
                self.note_rate_limit(connection.as_ref(), room.platform, &error)
                    .await;
                return Err(map_extractor_error(room.platform, &error));
            }
            Err(_) => {
                return Err(LiveStatusProbeError::RequestFailed(format!(
                    "{} live status request timed out",
                    room.platform
                )));
            }
        };
        let is_live = !media.streams.is_empty();
        Ok(LiveRoomObservation {
            status: if is_live {
                LiveStatus::Live
            } else {
                LiveStatus::Offline
            },
            viewer_count: if is_live { viewer_count(&media) } else { None },
        })
    }
}

#[async_trait]
impl LiveStreamProvider for MultiPlatformLiveProbe {
    async fn resolve_stream_url(
        &self,
        room: &MonitorRoom,
    ) -> Result<Option<String>, LiveStatusProbeError> {
        let url = resolve_room_url(room)?;
        let connection = self
            .resolve_request_connection(room, AccountUsage::Record)
            .await?;
        let extractor = self.extractor_for(room, &url, connection.as_ref())?;
        let media = match tokio::time::timeout(self.timeout, extractor.extract()).await {
            Ok(Ok(media)) => media,
            Ok(Err(error)) if is_offline_error(&error) => return Ok(None),
            Ok(Err(error)) => {
                self.note_rate_limit(connection.as_ref(), room.platform, &error)
                    .await;
                return Err(map_extractor_error(room.platform, &error));
            }
            Err(_) => {
                return Err(LiveStatusProbeError::RequestFailed(format!(
                    "{} stream lookup timed out",
                    room.platform
                )));
            }
        };
        if media.streams.is_empty() {
            return Ok(None);
        }
        let mut last_error = None;
        for candidate in select_stream_candidates(&media.streams) {
            let mut stream = candidate.clone();
            match tokio::time::timeout(self.timeout, extractor.get_url(&mut stream)).await {
                Ok(Ok(())) => {
                    if let Some(url) = playable_url(&stream) {
                        return Ok(Some(url));
                    }
                    last_error = Some(LiveStatusProbeError::InvalidResponse(
                        "platform returned an empty or invalid stream URL".to_string(),
                    ));
                }
                Ok(Err(error)) if is_offline_error(&error) => return Ok(None),
                Ok(Err(error)) => {
                    self.note_rate_limit(connection.as_ref(), room.platform, &error)
                        .await;
                    let mapped = map_extractor_error(room.platform, &error);
                    if matches!(
                        error,
                        ExtractorError::RateLimited { .. } | ExtractorError::Authentication { .. }
                    ) || rate_limit_retry_after(&error).is_some()
                    {
                        return Err(mapped);
                    }
                    last_error = Some(mapped);
                }
                Err(_) => {
                    last_error = Some(LiveStatusProbeError::RequestFailed(format!(
                        "{} stream URL resolution timed out",
                        room.platform
                    )));
                }
            }
        }
        match last_error {
            Some(error) => Err(error),
            None => Ok(None),
        }
    }
}

fn resolve_room_url(room: &MonitorRoom) -> Result<String, LiveStatusProbeError> {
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
            LiveStatusProbeError::InvalidResponse(format!(
                "room has no URL and platform `{}` cannot derive one",
                room.platform
            ))
        })
}

fn viewer_count(media: &MediaInfo) -> Option<u32> {
    media
        .viewer_count
        .and_then(|count| u32::try_from(count).ok())
        .or_else(|| {
            let extras = media.extras.as_ref()?;
            ["viewer_count", "viewers", "online", "online_count"]
                .iter()
                .find_map(|key| {
                    extras
                        .get(*key)
                        .and_then(|value| value.trim().parse::<u64>().ok())
                })
                .and_then(|count| u32::try_from(count).ok())
        })
}

fn is_offline_error(error: &ExtractorError) -> bool {
    matches!(
        error,
        ExtractorError::NoStreamsFound
            | ExtractorError::LiveStreamNotSupported
            | ExtractorError::AgeRestrictedContent
            | ExtractorError::PrivateContent
            | ExtractorError::RegionLockedContent
            | ExtractorError::StreamerNotFound
            | ExtractorError::StreamerBanned
    )
}

fn map_extractor_error(platform: Platform, error: &ExtractorError) -> LiveStatusProbeError {
    match error {
        ExtractorError::UnsupportedExtractor => LiveStatusProbeError::UnsupportedPlatform(platform),
        ExtractorError::RateLimited { code, retry_after } => {
            let mut message = String::from("platform rate limited");
            if let Some(code) = code {
                message.push_str(&format!(" (code {code})"));
            }
            if let Some(retry_after) = retry_after {
                message.push_str(&format!("; retry after {}s", retry_after.as_secs()));
            }
            LiveStatusProbeError::RequestFailed(message)
        }
        ExtractorError::Authentication { code } => LiveStatusProbeError::RequestFailed(format!(
            "platform authentication required ({code})"
        )),
        ExtractorError::HttpError(error) => {
            LiveStatusProbeError::RequestFailed(safe_http_error(error))
        }
        ExtractorError::InvalidUrl(_) => {
            LiveStatusProbeError::InvalidResponse("room URL is invalid".to_string())
        }
        ExtractorError::JsonError(_) => LiveStatusProbeError::InvalidResponse(
            "platform returned an invalid JSON response".to_string(),
        ),
        ExtractorError::ValidationError(message) => LiveStatusProbeError::InvalidResponse(format!(
            "platform rejected the room URL: {message}"
        )),
        ExtractorError::NoStreamsFound
        | ExtractorError::LiveStreamNotSupported
        | ExtractorError::AgeRestrictedContent
        | ExtractorError::PrivateContent
        | ExtractorError::RegionLockedContent
        | ExtractorError::StreamerNotFound
        | ExtractorError::StreamerBanned
        | ExtractorError::JsError(_)
        | ExtractorError::HlsPlaylistError(_)
        | ExtractorError::Other(_) => LiveStatusProbeError::RequestFailed(format!(
            "platform extraction failed ({})",
            error.category()
        )),
    }
}

fn safe_http_error(error: &reqwest::Error) -> String {
    if let Some(status) = error.status() {
        format!("platform returned HTTP {status}")
    } else if error.is_timeout() {
        "platform request timed out".to_string()
    } else if error.is_connect() {
        "could not connect to platform".to_string()
    } else if error.is_decode() {
        "platform response could not be decoded".to_string()
    } else {
        "platform request failed".to_string()
    }
}

fn is_auto_selectable(stream: &StreamInfo) -> bool {
    !stream.is_audio_only && !stream.format_opt_in
}

fn select_stream_candidates(streams: &[StreamInfo]) -> Vec<&StreamInfo> {
    let has_default = streams.iter().any(is_auto_selectable);
    let mut candidates: Vec<&StreamInfo> = streams
        .iter()
        .filter(|stream| {
            if has_default {
                is_auto_selectable(stream)
            } else {
                !stream.is_audio_only
            }
        })
        .collect();
    if candidates.is_empty() {
        candidates = streams.iter().collect();
    }
    candidates.sort_by_key(|stream| (stream.priority, std::cmp::Reverse(stream.bitrate)));
    candidates
}

fn playable_url(stream: &StreamInfo) -> Option<String> {
    std::iter::once(&stream.url)
        .chain(stream.fallback_urls.iter())
        .find(|url| is_http_url(url))
        .cloned()
}

fn is_http_url(url: &str) -> bool {
    reqwest::Url::parse(url.trim())
        .ok()
        .is_some_and(|url| matches!(url.scheme(), "http" | "https"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::room::NewMonitorRoom;
    use platforms_parser::media::{MediaFormat, StreamFormat};

    fn room(platform: Platform, id: &str, room_url: Option<&str>) -> MonitorRoom {
        let mut input = NewMonitorRoom::new(platform, id, 30);
        if let Some(room_url) = room_url {
            input = input.with_room_url(room_url);
        }
        MonitorRoom::create(
            input,
            chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap(),
        )
        .unwrap()
    }

    fn stream(url: &str, priority: u32, bitrate: u64) -> StreamInfo {
        StreamInfo::builder(url, StreamFormat::Flv, MediaFormat::Flv)
            .priority(priority)
            .bitrate(bitrate)
            .build()
    }

    #[test]
    fn resolves_room_url_from_explicit_url_or_platform_default() {
        assert_eq!(
            resolve_room_url(&room(
                Platform::Twitch,
                "channel",
                Some("https://www.twitch.tv/channel")
            ))
            .unwrap(),
            "https://www.twitch.tv/channel"
        );
        assert_eq!(
            resolve_room_url(&room(Platform::Bilibili, "12345", None)).unwrap(),
            "https://live.bilibili.com/12345"
        );
        assert!(matches!(
            resolve_room_url(&room(Platform::Streamlink, "not-a-url", None)),
            Err(LiveStatusProbeError::InvalidResponse(_))
        ));
    }

    #[test]
    fn selects_preferred_stream_candidates_deterministically() {
        let opt_in = {
            let mut value = stream("https://cdn.example/opt-in.flv", 0, 9_000_000);
            value.format_opt_in = true;
            value
        };
        let high = stream("https://cdn.example/high.flv", 0, 5_000_000);
        let low = stream("https://cdn.example/low.flv", 0, 1_000_000);
        let prioritized = stream("https://cdn.example/priority.flv", 1, 9_000_000);
        let streams = vec![opt_in, low, prioritized, high];
        let selected = select_stream_candidates(&streams);
        assert_eq!(selected.len(), 3);
        assert_eq!(selected[0].url, "https://cdn.example/high.flv");
        assert_eq!(selected[1].url, "https://cdn.example/low.flv");
        assert_eq!(selected[2].url, "https://cdn.example/priority.flv");
    }

    #[test]
    fn prefers_fallback_urls_when_primary_is_invalid() {
        let mut value = stream("not a url", 0, 0);
        value.fallback_urls = vec!["https://cdn.example/backup.flv".to_string()];
        assert_eq!(
            playable_url(&value).as_deref(),
            Some("https://cdn.example/backup.flv")
        );
        assert_eq!(playable_url(&stream("", 0, 0)), None);
    }

    #[test]
    fn reads_viewer_count_from_media_or_string_extras() {
        let mut media = MediaInfo::empty();
        assert_eq!(viewer_count(&media), None);
        media.viewer_count = Some(1234);
        assert_eq!(viewer_count(&media), Some(1234));
        let media = MediaInfo::from_value(serde_json::json!({
            "site_url": "",
            "title": "",
            "artist": "",
            "is_live": true,
            "streams": [],
            "extras": {"viewers": "99"}
        }))
        .unwrap();
        assert_eq!(viewer_count(&media), Some(99));
    }

    #[test]
    fn maps_rate_limit_and_auth_errors_without_upstream_urls() {
        let rate_limited = ExtractorError::RateLimited {
            code: Some("429".to_string()),
            retry_after: Some(Duration::from_secs(12)),
        };
        let message = map_extractor_error(Platform::Twitch, &rate_limited).to_string();
        assert!(message.contains("rate limited"));
        assert!(message.contains("429"));
        assert!(message.contains("12s"));

        let auth = ExtractorError::Authentication {
            code: "expired".to_string(),
        };
        let message = map_extractor_error(Platform::Bilibili, &auth).to_string();
        assert!(message.contains("authentication required"));
        assert!(message.contains("expired"));
    }
}
