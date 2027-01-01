//! Generic JSON webhook notification sender.

use insight_domain::notification::{
    NotificationEvent, NotificationLanguage, WebhookAuth, WebhookConfig, build_webhook_payload,
};
use reqwest::Method;
use reqwest::header::{HeaderName, HeaderValue};

use super::http::{build_client, transport_error};

pub(super) async fn send(
    config: &WebhookConfig,
    event: &NotificationEvent,
    language: NotificationLanguage,
) -> Result<(), String> {
    let url = config.url.trim();
    if url.is_empty() {
        return Err("webhook URL is empty".to_string());
    }
    let method_source = if config.method.trim().is_empty() {
        "POST"
    } else {
        config.method.trim()
    };
    let method = Method::from_bytes(method_source.to_ascii_uppercase().as_bytes())
        .map_err(|_| "unsupported webhook HTTP method".to_string())?;
    if !matches!(method, Method::POST | Method::PUT | Method::PATCH) {
        return Err("unsupported webhook HTTP method".to_string());
    }
    let client = build_client(&config.proxy, config.timeout_secs)?;
    let payload = build_webhook_payload(event, language);
    let mut request = client
        .request(method, url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header("X-Insight-Event", event.kind.as_str())
        .json(&payload);

    for header in &config.headers {
        let name = HeaderName::from_bytes(header.name.trim().as_bytes())
            .map_err(|_| "invalid webhook header name".to_string())?;
        let value = HeaderValue::from_str(&header.value)
            .map_err(|_| "invalid webhook header value".to_string())?;
        request = request.header(name, value);
    }
    if let Some(auth) = &config.auth {
        request = match auth {
            WebhookAuth::Bearer { token } => request.bearer_auth(token),
            WebhookAuth::Basic { username, password } => {
                request.basic_auth(username, Some(password))
            }
            WebhookAuth::Header { name, value } => {
                let name = HeaderName::from_bytes(name.trim().as_bytes())
                    .map_err(|_| "invalid webhook header name".to_string())?;
                let value = HeaderValue::from_str(value)
                    .map_err(|_| "invalid webhook header value".to_string())?;
                request.header(name, value)
            }
        };
    }

    let response = request
        .send()
        .await
        .map_err(|error| transport_error(&error, "webhook"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("webhook returned HTTP {}", status.as_u16()));
    }
    Ok(())
}
