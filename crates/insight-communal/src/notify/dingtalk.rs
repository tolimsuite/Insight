//! DingTalk robot webhook sender (markdown and actionCard).

use insight_domain::notification::{
    DingTalkConfig, NotificationEvent, NotificationLanguage, build_dingtalk_payload,
};
use serde_json::Value;

use super::http::{build_client, transport_error};
use super::signing::dingtalk_signed_url;

pub(super) async fn send(
    config: &DingTalkConfig,
    event: &NotificationEvent,
    language: NotificationLanguage,
) -> Result<(), String> {
    let url = config.webhook_url.trim();
    if url.is_empty() {
        return Err("DingTalk webhook URL is empty".to_string());
    }
    let client = build_client(&config.proxy, config.timeout_secs)?;
    let mut payload = build_dingtalk_payload(event, language, config.format);
    ensure_keyword(&mut payload, config.keyword.as_deref());
    let target_url = match config.secret.as_deref().filter(|secret| !secret.is_empty()) {
        Some(secret) => {
            let timestamp = chrono::Utc::now().timestamp_millis();
            dingtalk_signed_url(url, secret, timestamp)
        }
        None => url.to_string(),
    };

    let response = client
        .post(target_url)
        .json(&payload)
        .send()
        .await
        .map_err(|error| transport_error(&error, "DingTalk"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "DingTalk webhook returned HTTP {}",
            status.as_u16()
        ));
    }
    if let Ok(body) = response.json::<Value>().await
        && let Some(errcode) = body.get("errcode").and_then(Value::as_i64)
        && errcode != 0
    {
        return Err(format!(
            "DingTalk webhook rejected the message (errcode {errcode})"
        ));
    }
    Ok(())
}

fn ensure_keyword(payload: &mut Value, keyword: Option<&str>) {
    let Some(keyword) = keyword.map(str::trim).filter(|keyword| !keyword.is_empty()) else {
        return;
    };
    let section_name = match payload.get("msgtype").and_then(Value::as_str) {
        Some("markdown") => "markdown",
        Some("actionCard") => "actionCard",
        _ => return,
    };
    let Some(section) = payload.get_mut(section_name).and_then(Value::as_object_mut) else {
        return;
    };
    for field in ["title", "text"] {
        let Some(Value::String(text)) = section.get_mut(field) else {
            continue;
        };
        if !text.contains(keyword) {
            if field == "title" {
                *text = format!("{keyword} {text}");
            } else {
                *text = format!("{keyword}\n{text}");
            }
        }
    }
}
