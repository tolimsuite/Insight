//! Translation from domain engine configuration to Mesio engine settings.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::BoxFuture;
use insight_domain::engine::{
    CdnSettings, DrmKeyProviderConfig, EngineConfig, HttpRequestSettings, HttpVersionPreference,
    Protocol, detect_protocol_from_url,
};
use mesio_engine::dash::{DashConfig, DashSelectionConfig};
use mesio_engine::drm::{
    ContentKey, DrmConfig, KeyProvider, KeyRequest, StaticKeyProvider, format_kid,
};
use mesio_engine::flv::FlvConfig;
use mesio_engine::hls::{HlsConfig, HlsSourceRefresh, SourceRefresher};
use mesio_engine::{
    ContentSource, DEFAULT_USER_AGENT, DownloadError, DownloaderConfig, HlsRequestOptions,
    MesioConfig, ProtocolSelection, ProxyEndpoint, ProxyTarget,
};
use reqwest::header::{COOKIE, HeaderMap, HeaderName, HeaderValue};

/// Build a Mesio configuration from validated domain settings.
pub(crate) fn build_mesio_config(config: &EngineConfig) -> Result<MesioConfig, String> {
    let base = build_downloader_config(&config.http)?;
    let drm = build_drm_config(&config.drm)?;

    let flv = FlvConfig {
        base: base.clone(),
        buffer_size: config.mesio.flv_buffer_size_bytes,
        media_stall_timeout: config
            .mesio
            .flv_media_stall_timeout_secs
            .and_then(nonzero_duration),
        ..FlvConfig::default()
    };
    flv.validate()
        .map_err(|error| format!("invalid Mesio FLV settings: {}", error.summary()))?;

    let mut hls = HlsConfig {
        base: base.clone(),
        drm: drm.clone(),
        ..HlsConfig::default()
    };
    hls.scheduler.download_concurrency = config.mesio.hls_concurrency.max(1) as usize;
    hls.playlist.initial_playlist_fetch_timeout =
        Duration::from_secs(config.mesio.hls_playlist_fetch_timeout_secs);
    hls.playlist.live_refresh_interval =
        Duration::from_secs(config.mesio.hls_playlist_refresh_interval_secs);
    hls.playlist.live_max_refresh_retries = config.mesio.hls_playlist_retries;
    if config.url_refresh.enabled {
        hls.playlist.source_refresh_lead = Duration::from_secs(config.url_refresh.lead_secs.max(1));
        hls.playlist.source_refresh_retry_interval =
            Duration::from_secs(config.url_refresh.retry_interval_secs.max(1));
    }
    hls.fetcher.max_segment_retries = config.mesio.hls_segment_retries;
    hls.fetcher.segment_download_timeout =
        Duration::from_secs(config.mesio.hls_segment_timeout_secs);
    hls.fetcher.segment_retry_deadline = config
        .mesio
        .hls_segment_retry_deadline_secs
        .and_then(nonzero_duration);
    hls.fetcher.segment_retry_delay_base = Duration::from_millis(config.mesio.retry_delay_base_ms);
    hls.fetcher.max_segment_retry_delay = Duration::from_millis(config.mesio.max_retry_delay_ms);
    hls.output.live_max_overall_stall_duration =
        config.mesio.hls_max_stall_secs.and_then(nonzero_duration);
    hls.validate()
        .map_err(|error| format!("invalid Mesio HLS settings: {}", error.summary()))?;

    let mut dash = DashConfig {
        base,
        drm,
        ..DashConfig::default()
    };
    dash.scheduler.download_concurrency = config.mesio.dash_concurrency.max(1) as usize;
    dash.manifest.fetch_timeout = Duration::from_secs(config.mesio.dash_manifest_timeout_secs);
    dash.manifest.min_refresh_interval =
        Duration::from_secs(config.mesio.dash_min_refresh_interval_secs);
    dash.manifest.max_refresh_retries = config.mesio.dash_manifest_retries;
    dash.fetcher.segment_download_timeout =
        Duration::from_secs(config.mesio.dash_segment_timeout_secs);
    dash.fetcher.max_segment_retries = config.mesio.dash_segment_retries;
    dash.fetcher.segment_retry_deadline = config
        .mesio
        .hls_segment_retry_deadline_secs
        .and_then(nonzero_duration);
    dash.fetcher.segment_retry_delay_base = Duration::from_millis(config.mesio.retry_delay_base_ms);
    dash.fetcher.max_segment_retry_delay = Duration::from_millis(config.mesio.max_retry_delay_ms);
    dash.selection = DashSelectionConfig {
        include_video: config.mesio.dash_include_video,
        include_audio: config.mesio.dash_include_audio,
        audio_language: config.mesio.dash_audio_language.clone(),
        ..DashSelectionConfig::default()
    };
    dash.validate()
        .map_err(|error| format!("invalid Mesio DASH settings: {}", error.summary()))?;

    Ok(MesioConfig { flv, hls, dash })
}

fn nonzero_duration(seconds: u64) -> Option<Duration> {
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

fn build_downloader_config(settings: &HttpRequestSettings) -> Result<DownloaderConfig, String> {
    let mut headers = HeaderMap::new();
    for (name, value) in &settings.headers {
        let header_name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| "invalid HTTP header name".to_string())?;
        let header_value =
            HeaderValue::from_str(value).map_err(|_| "invalid HTTP header value".to_string())?;
        headers.insert(header_name, header_value);
    }
    if let Some(cookies) = &settings.cookies
        && !cookies.is_empty()
    {
        let value = HeaderValue::from_str(cookies)
            .map_err(|_| "invalid Cookie header value".to_string())?;
        headers.insert(COOKIE, value);
    }
    let proxy = if let Some(proxy) = settings
        .proxy
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        ProxyTarget::Explicit(ProxyEndpoint::from_url(proxy))
    } else if settings.use_system_proxy {
        ProxyTarget::System
    } else {
        ProxyTarget::Direct
    };
    let http_version = match settings.http_version {
        HttpVersionPreference::Auto => mesio_engine::HttpVersionPreference::Auto,
        HttpVersionPreference::Http1Only => mesio_engine::HttpVersionPreference::Http1Only,
        HttpVersionPreference::Http2Only => mesio_engine::HttpVersionPreference::Http2Only,
    };
    let user_agent = settings
        .user_agent
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| DEFAULT_USER_AGENT.to_string());
    Ok(DownloaderConfig {
        timeout: Duration::from_secs(settings.timeout_secs),
        connect_timeout: Duration::from_secs(settings.connect_timeout_secs),
        read_timeout: Duration::from_secs(settings.read_timeout_secs),
        follow_redirects: settings.follow_redirects,
        user_agent,
        headers,
        params: settings.params.clone(),
        proxy,
        force_ipv4: settings.force_ipv4,
        force_ipv6: settings.force_ipv6,
        http_version,
        ..DownloaderConfig::default()
    })
}

/// Build a Mesio DRM configuration from domain key provider settings.
pub(crate) fn build_drm_config(config: &DrmKeyProviderConfig) -> Result<DrmConfig, String> {
    match config {
        DrmKeyProviderConfig::Disabled => Ok(DrmConfig::disabled()),
        DrmKeyProviderConfig::Static {
            key_specs,
            key_file,
        } => {
            let mut provider = match key_file
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
            {
                Some(path) => StaticKeyProvider::from_key_file(path)
                    .map_err(|error| format!("invalid DRM key file: {}", error.summary()))?,
                None => StaticKeyProvider::new(),
            };
            for spec in key_specs {
                provider.add_key_spec(spec).map_err(|error| {
                    format!("invalid DRM key specification: {}", error.summary())
                })?;
            }
            Ok(DrmConfig::with_static_keys(provider))
        }
        DrmKeyProviderConfig::Http {
            url,
            headers,
            timeout_secs,
        } => {
            let client = reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs((*timeout_secs).max(1)))
                .build()
                .map_err(|_| "failed to build DRM key HTTP client".to_string())?;
            let provider = HttpKeyProvider {
                client,
                url: url.clone(),
                headers: headers.clone(),
                timeout: Duration::from_secs((*timeout_secs).max(1)),
            };
            Ok(DrmConfig::with_provider(Arc::new(provider)))
        }
    }
}

#[derive(Clone)]
struct HttpKeyProvider {
    client: reqwest::Client,
    url: String,
    headers: BTreeMap<String, String>,
    timeout: Duration,
}

impl std::fmt::Debug for HttpKeyProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HttpKeyProvider")
            .field("configured", &true)
            .field("header_count", &self.headers.len())
            .finish_non_exhaustive()
    }
}

impl KeyProvider for HttpKeyProvider {
    fn resolve_key<'a>(
        &'a self,
        request: &'a KeyRequest,
    ) -> BoxFuture<'a, Result<Option<ContentKey>, DownloadError>> {
        Box::pin(async move {
            let kid = format_kid(&request.kid);
            let target = if self.url.contains("{kid}") {
                self.url.replace("{kid}", &kid)
            } else if self.url.contains('?') {
                format!("{}&kid={kid}", self.url)
            } else {
                format!("{}?kid={kid}", self.url)
            };
            let mut builder = self.client.get(&target).timeout(self.timeout);
            for (name, value) in &self.headers {
                builder = builder.header(name.as_str(), value.as_str());
            }
            let response = builder
                .send()
                .await
                .map_err(|_| DownloadError::Decryption {
                    reason: "DRM key service request failed".to_string(),
                })?;
            let status = response.status();
            if !status.is_success() {
                return Err(DownloadError::Decryption {
                    reason: format!("DRM key service returned HTTP {}", status.as_u16()),
                });
            }
            let bytes = response
                .bytes()
                .await
                .map_err(|_| DownloadError::Decryption {
                    reason: "DRM key service response could not be read".to_string(),
                })?;
            parse_key_response(&bytes, &kid)
                .map(Some)
                .ok_or_else(|| DownloadError::Decryption {
                    reason: "DRM key service response did not contain a valid content key"
                        .to_string(),
                })
        })
    }
}

fn parse_key_response(bytes: &[u8], kid: &str) -> Option<ContentKey> {
    if bytes.len() == 16 {
        let mut key = [0u8; 16];
        key.copy_from_slice(bytes);
        return Some(key);
    }
    let text = std::str::from_utf8(bytes).ok()?.trim();
    if let Some(key) = parse_hex_key(text) {
        return Some(key);
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        return extract_key_from_json(&value, kid);
    }
    None
}

fn extract_key_from_json(value: &serde_json::Value, kid: &str) -> Option<ContentKey> {
    match value {
        serde_json::Value::String(text) => parse_hex_key(text),
        serde_json::Value::Array(items) => items
            .iter()
            .find_map(|item| extract_key_from_json(item, kid)),
        serde_json::Value::Object(map) => {
            if let Some(key) = map.get("key")
                && let Some(parsed) = extract_key_from_json(key, kid)
            {
                return Some(parsed);
            }
            if let Some(keys) = map.get("keys") {
                if let Some(object) = keys.as_object() {
                    if let Some(entry) = object.get(kid).or_else(|| object.values().next())
                        && let Some(parsed) = extract_key_from_json(entry, kid)
                    {
                        return Some(parsed);
                    }
                } else if let Some(parsed) = extract_key_from_json(keys, kid) {
                    return Some(parsed);
                }
            }
            for entry in map.values() {
                if let Some(parsed) = parse_key_string_value(entry) {
                    return Some(parsed);
                }
            }
            None
        }
        _ => None,
    }
}

fn parse_key_string_value(value: &serde_json::Value) -> Option<ContentKey> {
    let text = value.as_str()?;
    parse_hex_key(text)
}

fn parse_hex_key(text: &str) -> Option<ContentKey> {
    let trimmed = text.trim().trim_matches('"');
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if hex.len() != 32 || !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = [0u8; 16];
    for index in 0..16 {
        key[index] = u8::from_str_radix(&hex[index * 2..index * 2 + 2], 16).ok()?;
    }
    Some(key)
}

/// Resolve the effective protocol for a request URL.
pub(crate) fn effective_protocol(config: &EngineConfig, url: &str) -> Protocol {
    if config.protocol.is_explicit() {
        config.protocol
    } else {
        detect_protocol_from_url(url).unwrap_or(Protocol::Auto)
    }
}

/// Build a Mesio protocol selection for an already resolved protocol.
pub(crate) fn protocol_selection_for(
    protocol: Protocol,
    config: &EngineConfig,
    refresher: Option<Arc<dyn SourceRefresher>>,
) -> ProtocolSelection {
    match protocol {
        Protocol::Auto => ProtocolSelection::Auto,
        Protocol::Hls => {
            let source_refresh = if config.url_refresh.enabled {
                refresher.map(|refresher| HlsSourceRefresh {
                    refresher,
                    expires_at: None,
                })
            } else {
                None
            };
            ProtocolSelection::Hls(HlsRequestOptions {
                variant_selection_policy: None,
                source_refresh,
            })
        }
        Protocol::Flv => ProtocolSelection::Flv,
        Protocol::Dash => ProtocolSelection::Dash(Default::default()),
    }
}

/// Build prioritized CDN content sources for a primary URL.
pub(crate) fn build_sources(
    cdn: &CdnSettings,
    primary_url: &str,
) -> Result<Vec<ContentSource>, String> {
    let mut candidates = Vec::with_capacity(1 + cdn.candidate_urls.len());
    candidates.push(primary_url.to_string());
    candidates.extend(cdn.candidate_urls.iter().cloned());
    let mut ordered = cdn.order_sources(&candidates);
    if !cdn.failover_enabled {
        ordered.truncate(1);
    }
    if ordered.is_empty() {
        return Err(
            "all download source URLs are blacklisted or unavailable after CDN filtering"
                .to_string(),
        );
    }
    if ordered.len() == 1 && ordered[0] == primary_url {
        return Ok(Vec::new());
    }
    Ok(ordered
        .into_iter()
        .take(255)
        .enumerate()
        .map(|(index, url)| ContentSource::new(url, u8::try_from(index).unwrap_or(u8::MAX)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use insight_domain::engine::{DrmKeyProviderConfig, HttpRequestSettings};

    #[test]
    fn config_translation_sets_http_and_protocol_fields() {
        let mut config = EngineConfig::default();
        config.mesio.hls_concurrency = 4;
        config.mesio.hls_segment_retries = 7;
        config.http.headers.insert("X-Test".into(), "value".into());
        config.http.cookies = Some("a=b".into());
        config.http.proxy = Some("http://127.0.0.1:8080".into());
        config.http.http_version = HttpVersionPreference::Http1Only;
        let mesio = build_mesio_config(&config).unwrap();
        assert_eq!(mesio.hls.scheduler.download_concurrency, 4);
        assert_eq!(mesio.hls.fetcher.max_segment_retries, 7);
        assert_eq!(mesio.hls.base.headers.get("X-Test").unwrap(), "value");
        assert!(mesio.hls.base.headers.get(COOKIE).is_some());
        assert!(matches!(mesio.hls.base.proxy, ProxyTarget::Explicit(_)));
        assert_eq!(
            mesio.hls.base.http_version,
            mesio_engine::HttpVersionPreference::Http1Only
        );
    }

    #[test]
    fn drm_translation_handles_static_keys_and_disabled() {
        let disabled = build_drm_config(&DrmKeyProviderConfig::Disabled).unwrap();
        assert!(!disabled.is_enabled());
        let kid = "00112233445566778899aabbccddeeff";
        let key = "ffeeddccbbaa99887766554433221100";
        let drm = DrmKeyProviderConfig::Static {
            key_specs: vec![format!("{kid}:{key}")],
            key_file: None,
        };
        let built = build_drm_config(&drm).unwrap();
        assert!(built.is_enabled());
        let _ = HttpRequestSettings::default();
    }

    #[test]
    fn protocol_and_sources_selection() {
        let mut config = EngineConfig::default();
        assert_eq!(
            effective_protocol(&config, "https://e/x.flv"),
            Protocol::Flv
        );
        config.protocol = Protocol::Dash;
        assert_eq!(
            effective_protocol(&config, "https://e/x.flv"),
            Protocol::Dash
        );
        let selection = protocol_selection_for(
            effective_protocol(&config, "https://e/x.flv"),
            &config,
            None,
        );
        assert!(matches!(selection, ProtocolSelection::Dash(_)));

        let mut cdn = CdnSettings::default();
        cdn.blacklisted_hosts.push("bad.example".into());
        cdn.candidate_urls = vec![
            "https://good.example/live.m3u8".into(),
            "https://bad.example/live.m3u8".into(),
        ];
        let sources = build_sources(&cdn, "https://bad.example/live.m3u8").unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].url, "https://good.example/live.m3u8");
        assert_eq!(sources[0].priority, 0);
        assert!(build_sources(&cdn, "https://bad.example/live.m3u8").is_ok());
        let mut only_bad = cdn.clone();
        only_bad.candidate_urls.clear();
        assert!(build_sources(&only_bad, "https://bad.example/live.m3u8").is_err());
    }

    #[test]
    fn parses_key_service_responses() {
        let key = "ffeeddccbbaa99887766554433221100";
        let expected = parse_hex_key(key).unwrap();
        assert_eq!(parse_key_response(key.as_bytes(), "kid"), Some(expected));
        assert_eq!(
            parse_key_response(format!("{{\"key\":\"{key}\"}}").as_bytes(), "kid"),
            Some(expected)
        );
        assert_eq!(
            parse_key_response(
                format!("{{\"keys\":{{\"kid\":\"{key}\"}}}}").as_bytes(),
                "kid"
            ),
            Some(expected)
        );
        assert_eq!(parse_key_response(b"not a key", "kid"), None);
    }
}
