//! Feishu interactive-card webhook sender.

use insight_domain::notification::{
    FeishuConfig, NotificationEvent, NotificationLanguage, build_feishu_card,
};
use serde_json::Value;

use super::http::{build_client, transport_error};
use super::signing::feishu_signature;

pub(super) async fn send(
    config: &FeishuConfig,
    event: &NotificationEvent,
    language: NotificationLanguage,
) -> Result<(), String> {
    let url = config.webhook_url.trim();
    if url.is_empty() {
        return Err("Feishu webhook URL is empty".to_string());
    }
    let client = build_client(&config.proxy, config.timeout_secs)?;
    let mut payload = build_feishu_card(event, language);
    if let Some(secret) = config.secret.as_deref().filter(|secret| !secret.is_empty()) {
        let timestamp = chrono::Utc::now().timestamp();
        let sign = feishu_signature(secret, timestamp);
        if let Some(object) = payload.as_object_mut() {
            object.insert(
                "timestamp".to_string(),
                Value::String(timestamp.to_string()),
            );
            object.insert("sign".to_string(), Value::String(sign));
        }
    }

    let response = client
        .post(url)
        .json(&payload)
        .send()
        .await
        .map_err(|error| transport_error(&error, "Feishu"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("Feishu webhook returned HTTP {}", status.as_u16()));
    }
    if let Ok(body) = response.json::<Value>().await {
        if let Some(code) = body.get("code").and_then(Value::as_i64)
            && code != 0
        {
            return Err(format!("Feishu webhook rejected the message (code {code})"));
        }
        if let Some(code) = body.get("StatusCode").and_then(Value::as_i64)
            && code != 0
        {
            return Err(format!("Feishu webhook rejected the message (code {code})"));
        }
    }
    Ok(())
}
