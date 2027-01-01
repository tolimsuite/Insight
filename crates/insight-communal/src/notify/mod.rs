//! Notification delivery adapters.

mod dingtalk;
mod email;
mod feishu;
mod http;
mod sender;
mod signing;
mod webhook;

pub use sender::NotificationSender;

use async_trait::async_trait;
use insight_application::alerts::AlertNotifier;
use insight_domain::alert::{HostLiveAlert, HostLiveAlertKind};
use std::time::Duration;

/// Generic JSON webhook notifier for host-live transition alerts.
#[derive(Clone)]
pub struct WebhookNotifier {
    client: reqwest::Client,
    url: String,
}

impl WebhookNotifier {
    /// Build a webhook client with a bounded request timeout.
    pub fn new(url: String, timeout: Duration) -> Result<Self, reqwest::Error> {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self { client, url })
    }
}

#[async_trait]
impl AlertNotifier for WebhookNotifier {
    async fn notify(&self, alert: &HostLiveAlert) -> Result<(), String> {
        let payload = serde_json::json!({
            "event": alert.kind.as_str(),
            "alertId": alert.id,
            "roomId": alert.room_id,
            "liveSessionId": alert.live_session_id,
            "occurredAt": alert.occurred_at,
            "hostPresent": matches!(alert.kind, HostLiveAlertKind::HostLiveStarted),
            "reason": alert.reason,
            "evidence": {
                "personDetections": alert.person_detections,
                "matchedFaces": alert.matched_faces,
            },
        });
        let response = self
            .client
            .post(&self.url)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header("X-Insight-Event", alert.kind.as_str())
            .json(&payload)
            .send()
            .await
            .map_err(|error| {
                if error.is_timeout() {
                    "webhook request timed out".to_string()
                } else if error.is_connect() {
                    "webhook connection failed".to_string()
                } else {
                    "webhook request failed".to_string()
                }
            })?;
        if !response.status().is_success() {
            return Err(format!("webhook returned HTTP {}", response.status()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use uuid::Uuid;

    #[tokio::test]
    async fn webhook_posts_host_live_alert_json() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut header_end = None;
            let mut content_length = 0_usize;
            loop {
                let mut buffer = [0_u8; 4096];
                let read = socket.read(&mut buffer).await.unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if header_end.is_none()
                    && let Some(position) =
                        request.windows(4).position(|window| window == b"\r\n\r\n")
                {
                    header_end = Some(position + 4);
                    let headers = String::from_utf8_lossy(&request[..position]);
                    for line in headers.lines() {
                        if let Some(value) =
                            line.to_ascii_lowercase().strip_prefix("content-length:")
                        {
                            content_length = value.trim().parse().unwrap();
                        }
                    }
                }
                if let Some(end) = header_end
                    && request.len() >= end + content_length
                {
                    break;
                }
            }
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            request
        });
        let notifier = WebhookNotifier::new(
            format!("http://{address}/hook?token=secret"),
            Duration::from_secs(2),
        )
        .unwrap();
        let alert = HostLiveAlert::new(
            Uuid::now_v7(),
            Uuid::now_v7(),
            HostLiveAlertKind::HostLiveStarted,
            chrono::Utc::now(),
            "face box detected".to_string(),
            2,
            1,
            None,
        );
        notifier.notify(&alert).await.unwrap();
        let request = server.await.unwrap();
        let text = String::from_utf8_lossy(&request);
        assert!(text.starts_with("POST /hook?token=secret HTTP/1.1"));
        assert!(text.contains("\"event\":\"host_live_started\""));
        assert!(text.contains(&format!("\"alertId\":\"{}\"", alert.id)));
        assert!(text.contains("\"hostPresent\":true"));
        assert!(text.contains("\"matchedFaces\":1"));
    }
}
