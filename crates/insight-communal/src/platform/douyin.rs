//! Douyin live-room status probe.

use std::num::NonZeroU32;
use std::sync::Arc;

use async_trait::async_trait;
use governor::{DefaultDirectRateLimiter, Quota};
use insight_domain::platform::Platform;
use insight_domain::ports::{LiveStatusProbe, LiveStatusProbeError, LiveStreamProvider};
use insight_domain::room::MonitorRoom;
use insight_domain::session::{LiveRoomObservation, LiveStatus};
use reqwest::Url;
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, COOKIE, REFERER, SET_COOKIE, USER_AGENT};
use serde_json::Value;

const ENTER_PATH: &str = "/webcast/room/web/enter/";
const USER_AGENT_VALUE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// Probes Douyin's public web room endpoint for live status and viewer count.
#[derive(Clone)]
pub struct DouyinLiveProbe {
    http: reqwest::Client,
    base_url: Url,
    cookie: Option<String>,
    anonymous_cookie: Arc<tokio::sync::Mutex<Option<String>>>,
    limiter: Arc<DefaultDirectRateLimiter>,
}

impl DouyinLiveProbe {
    /// Create a probe with a platform-scoped request rate limit.
    pub fn new(
        http: reqwest::Client,
        base_url: Url,
        cookie: Option<String>,
        requests_per_second: NonZeroU32,
    ) -> Self {
        Self {
            http,
            base_url,
            cookie,
            anonymous_cookie: Arc::new(tokio::sync::Mutex::new(None)),
            limiter: Arc::new(DefaultDirectRateLimiter::direct(Quota::per_second(
                requests_per_second,
            ))),
        }
    }

    async fn cookie_for(&self, web_rid: &str) -> Result<Option<String>, LiveStatusProbeError> {
        if let Some(cookie) = &self.cookie {
            return Ok(Some(cookie.clone()));
        }
        let mut cookie = self.anonymous_cookie.lock().await;
        if cookie.is_none() {
            *cookie = Some(self.fetch_anonymous_cookie(web_rid).await?);
        }
        Ok(cookie.clone())
    }

    async fn fetch_anonymous_cookie(&self, web_rid: &str) -> Result<String, LiveStatusProbeError> {
        let mut page_url = self.base_url.clone();
        page_url
            .path_segments_mut()
            .map_err(|()| LiveStatusProbeError::RequestFailed("invalid base URL".to_string()))?
            .pop_if_empty()
            .push(web_rid);
        self.limiter.until_ready().await;
        let response = self
            .http
            .get(page_url)
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .header(ACCEPT_LANGUAGE, "zh-CN,zh;q=0.9")
            .header(USER_AGENT, USER_AGENT_VALUE)
            .send()
            .await
            .map_err(|error| LiveStatusProbeError::RequestFailed(error.to_string()))?;
        if !response.status().is_success() {
            return Err(LiveStatusProbeError::RequestFailed(format!(
                "Douyin page returned HTTP {}",
                response.status()
            )));
        }
        let cookies = response
            .headers()
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .filter_map(|value| value.split(';').next())
            .map(str::trim)
            .filter(|pair| pair.contains('='))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        if cookies.is_empty() {
            return Err(LiveStatusProbeError::InvalidResponse(
                "Douyin live page did not provide an anonymous session cookie".to_string(),
            ));
        }
        Ok(cookies.join("; "))
    }

    async fn fetch(&self, web_rid: &str) -> Result<LiveRoomObservation, LiveStatusProbeError> {
        let payload = self.fetch_payload(web_rid).await?;
        parse_enter_response(&payload)
    }

    async fn fetch_payload(&self, web_rid: &str) -> Result<Value, LiveStatusProbeError> {
        let mut cookie = self.cookie_for(web_rid).await?;
        let mut body = self.request_enter(web_rid, cookie.as_deref()).await?;
        if body.is_empty() && self.cookie.is_none() {
            self.anonymous_cookie.lock().await.take();
            cookie = self.cookie_for(web_rid).await?;
            body = self.request_enter(web_rid, cookie.as_deref()).await?;
        }
        if body.is_empty() {
            return Err(LiveStatusProbeError::InvalidResponse(
                "Douyin returned an empty response body".to_string(),
            ));
        }
        let payload: Value = serde_json::from_slice(&body)
            .map_err(|error| LiveStatusProbeError::InvalidResponse(error.to_string()))?;
        Ok(payload)
    }

    async fn request_enter(
        &self,
        web_rid: &str,
        cookie: Option<&str>,
    ) -> Result<Vec<u8>, LiveStatusProbeError> {
        self.limiter.until_ready().await;
        let mut url = self
            .base_url
            .join(ENTER_PATH)
            .map_err(|error| LiveStatusProbeError::RequestFailed(error.to_string()))?;
        url.query_pairs_mut()
            .append_pair("aid", "6383")
            .append_pair("app_name", "douyin_web")
            .append_pair("live_id", "1")
            .append_pair("device_platform", "web")
            .append_pair("language", "zh-CN")
            .append_pair("browser_language", "zh-CN")
            .append_pair("browser_platform", "Win32")
            .append_pair("browser_name", "Chrome")
            .append_pair("browser_version", "116.0.0.0")
            .append_pair("web_rid", web_rid)
            .append_pair("msToken", "");

        let mut request = self
            .http
            .get(url)
            .header(ACCEPT, "application/json, text/plain, */*")
            .header(USER_AGENT, USER_AGENT_VALUE)
            .header(REFERER, format!("https://live.douyin.com/{web_rid}"));
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }

        let response = request
            .send()
            .await
            .map_err(|error| LiveStatusProbeError::RequestFailed(error.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(LiveStatusProbeError::RequestFailed(format!(
                "Douyin returned HTTP {status}"
            )));
        }
        response
            .bytes()
            .await
            .map(|bytes| bytes.to_vec())
            .map_err(|error| LiveStatusProbeError::RequestFailed(error.to_string()))
    }
}

#[async_trait]
impl LiveStatusProbe for DouyinLiveProbe {
    async fn probe(&self, room: &MonitorRoom) -> Result<LiveRoomObservation, LiveStatusProbeError> {
        if room.platform != Platform::Douyin {
            return Err(LiveStatusProbeError::UnsupportedPlatform(room.platform));
        }
        self.fetch(&room.platform_room_id).await
    }
}

#[async_trait]
impl LiveStreamProvider for DouyinLiveProbe {
    async fn resolve_stream_url(
        &self,
        room: &MonitorRoom,
    ) -> Result<Option<String>, LiveStatusProbeError> {
        if room.platform != Platform::Douyin {
            return Err(LiveStatusProbeError::UnsupportedPlatform(room.platform));
        }
        let payload = self.fetch_payload(&room.platform_room_id).await?;
        extract_stream_url(&payload)
    }
}

fn room_from_payload(payload: &Value) -> Result<&Value, LiveStatusProbeError> {
    if let Some(code) = payload.get("status_code").and_then(Value::as_i64)
        && code != 0
    {
        return Err(LiveStatusProbeError::InvalidResponse(format!(
            "Douyin status_code {code}"
        )));
    }
    payload
        .pointer("/data/data/0")
        .ok_or_else(|| LiveStatusProbeError::InvalidResponse("missing data.data[0]".to_string()))
}

fn parse_enter_response(payload: &Value) -> Result<LiveRoomObservation, LiveStatusProbeError> {
    let room = room_from_payload(payload)?;
    let status_code = room
        .get("status")
        .and_then(Value::as_i64)
        .ok_or_else(|| LiveStatusProbeError::InvalidResponse("missing room status".to_string()))?;
    let status = if status_code == 2 {
        LiveStatus::Live
    } else {
        LiveStatus::Offline
    };
    Ok(LiveRoomObservation {
        status,
        viewer_count: viewer_count(room),
    })
}

fn extract_stream_url(payload: &Value) -> Result<Option<String>, LiveStatusProbeError> {
    let room = room_from_payload(payload)?;
    if room.get("status").and_then(Value::as_i64) != Some(2) {
        return Ok(None);
    }
    let from_sdk = room
        .pointer("/stream_url/live_core_sdk_data/pull_data/stream_data")
        .and_then(Value::as_str)
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|data| {
            data.pointer("/data/origin/main/flv")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
    if let Some(url) = from_sdk.filter(|url| valid_stream_url(url)) {
        return Ok(Some(url));
    }
    let stream = room.get("stream_url");
    if let Some(urls) = stream.and_then(|value| value.get("flv_pull_url")) {
        let default = stream
            .and_then(|value| value.get("default_resolution"))
            .and_then(Value::as_str)
            .and_then(|key| urls.get(key))
            .and_then(Value::as_str);
        if let Some(url) = default.filter(|url| valid_stream_url(url)) {
            return Ok(Some(url.to_string()));
        }
        if let Some(url) = urls
            .as_object()
            .and_then(|map| map.values().find_map(Value::as_str))
            .filter(|url| valid_stream_url(url))
        {
            return Ok(Some(url.to_string()));
        }
    }
    if let Some(url) = stream
        .and_then(|value| value.get("hls_pull_url"))
        .and_then(Value::as_str)
        .filter(|url| valid_stream_url(url))
    {
        return Ok(Some(url.to_string()));
    }
    Ok(None)
}

fn valid_stream_url(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .is_some_and(|url| matches!(url.scheme(), "http" | "https"))
}

fn viewer_count(room: &Value) -> Option<u32> {
    room.pointer("/stats/total_user")
        .and_then(parse_viewer_count)
        .or_else(|| {
            room.pointer("/room_view_stats/display_short")
                .and_then(parse_viewer_count)
        })
        .or_else(|| {
            room.pointer("/room_view_stats/display_value")
                .and_then(parse_viewer_count)
        })
}

fn parse_viewer_count(value: &Value) -> Option<u32> {
    match value {
        Value::Number(number) => number.as_u64().and_then(|count| u32::try_from(count).ok()),
        Value::String(text) => parse_count_text(text),
        _ => None,
    }
}

fn parse_count_text(value: &str) -> Option<u32> {
    let text = value.trim().trim_end_matches('+').trim();
    let (number, multiplier) = if let Some(number) = text.strip_suffix('万') {
        (number, 10_000.0)
    } else if let Some(number) = text.strip_suffix('亿') {
        (number, 100_000_000.0)
    } else {
        (text, 1.0)
    };
    let amount: f64 = number.trim().parse().ok()?;
    let count = amount * multiplier;
    if count.is_finite() && count >= 0.0 && count <= f64::from(u32::MAX) {
        Some(count.round() as u32)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use insight_domain::room::NewMonitorRoom;

    fn room(room_id: &str) -> MonitorRoom {
        MonitorRoom::create(
            NewMonitorRoom::new(Platform::Douyin, room_id, 30),
            chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap(),
        )
        .unwrap()
    }

    fn probe(server: &MockServer) -> DouyinLiveProbe {
        DouyinLiveProbe::new(
            reqwest::Client::new(),
            Url::parse(&server.uri()).unwrap(),
            Some("session=test".to_string()),
            NonZeroU32::new(1_000).unwrap(),
        )
    }

    #[tokio::test]
    async fn reads_live_status_and_viewer_count_from_the_enter_endpoint() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/webcast/room/web/enter/"))
            .and(query_param("web_rid", "12345"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status_code": 0,
                "data": {
                    "data": [{
                        "status": 2,
                        "stats": { "total_user": 1234 },
                        "room_view_stats": { "display_short": "1.2万" }
                    }]
                }
            })))
            .mount(&server)
            .await;

        let observation = probe(&server).probe(&room("12345")).await.unwrap();

        assert_eq!(observation.status, LiveStatus::Live);
        assert_eq!(observation.viewer_count, Some(1234));
    }

    #[tokio::test]
    async fn reads_an_offline_room() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/webcast/room/web/enter/"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"status_code": 0, "data": {"data": [{"status": 4}]}})),
            )
            .mount(&server)
            .await;

        let observation = probe(&server).probe(&room("12345")).await.unwrap();

        assert_eq!(observation.status, LiveStatus::Offline);
        assert_eq!(observation.viewer_count, None);
    }

    #[tokio::test]
    async fn bootstraps_anonymous_cookie_from_the_public_page() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/12345"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("set-cookie", "ttwid=anon-session; Path=/; HttpOnly"),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/webcast/room/web/enter/"))
            .and(header("cookie", "ttwid=anon-session"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "status_code": 0,
                "data": {"data": [{"status": 2, "room_view_stats": {"display_short": "99"}}]}
            })))
            .expect(1)
            .mount(&server)
            .await;
        let probe = DouyinLiveProbe::new(
            reqwest::Client::new(),
            Url::parse(&server.uri()).unwrap(),
            None,
            NonZeroU32::new(1_000).unwrap(),
        );

        let observation = probe.probe(&room("12345")).await.unwrap();

        assert_eq!(observation.status, LiveStatus::Live);
        assert_eq!(observation.viewer_count, Some(99));
        server.verify().await;
    }

    #[tokio::test]
    async fn rejects_an_empty_response_after_retrying_anonymous_cookie() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/12345"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("set-cookie", "ttwid=anon-session; Path=/"),
            )
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/webcast/room/web/enter/"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;
        let probe = DouyinLiveProbe::new(
            reqwest::Client::new(),
            Url::parse(&server.uri()).unwrap(),
            None,
            NonZeroU32::new(1_000).unwrap(),
        );

        let error = probe.probe(&room("12345")).await.unwrap_err();

        assert!(matches!(error, LiveStatusProbeError::InvalidResponse(_)));
    }

    #[tokio::test]
    async fn rejects_a_response_without_room_data() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"status_code": 0, "data": {"data": []}})),
            )
            .mount(&server)
            .await;

        let error = probe(&server).probe(&room("12345")).await.unwrap_err();

        assert!(matches!(error, LiveStatusProbeError::InvalidResponse(_)));
    }

    #[tokio::test]
    async fn rejects_a_non_success_http_status() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .mount(&server)
            .await;

        let error = probe(&server).probe(&room("12345")).await.unwrap_err();

        assert!(matches!(error, LiveStatusProbeError::RequestFailed(_)));
    }

    #[test]
    fn parses_compact_viewer_counts() {
        assert_eq!(parse_count_text("3456"), Some(3_456));
        assert_eq!(parse_count_text("1.2万"), Some(12_000));
        assert_eq!(parse_count_text("2.5亿+"), Some(250_000_000));
        assert_eq!(parse_count_text("not a number"), None);
    }
}
