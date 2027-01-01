//! Bilingual plain/rich message rendering and channel payload builders.

use chrono::SecondsFormat;
use serde_json::{Map, Value, json};

use super::{
    DingTalkFormat, NotificationCategory, NotificationEvent, NotificationEventKind,
    NotificationLanguage, NotificationPriority,
};

/// Maximum rendered title length in characters.
pub const MAX_TITLE_CHARS: usize = 200;
/// Maximum rendered body length in characters.
pub const MAX_BODY_CHARS: usize = 3_000;
/// Maximum rendered plain/rich message length in characters.
pub const MAX_MESSAGE_CHARS: usize = 4_096;

const MAX_FIELDS: usize = 8;
const MAX_FIELD_LABEL_CHARS: usize = 40;
const MAX_FIELD_VALUE_CHARS: usize = 180;
const MAX_ACTION_URL_CHARS: usize = 2_048;

/// One structured key-value row shown in a rendered notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedField {
    /// Field label.
    pub label: String,
    /// Field value.
    pub value: String,
}

/// Fully rendered notification in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedNotification {
    /// Rendering language.
    pub language: NotificationLanguage,
    /// Bounded single-line title.
    pub title: String,
    /// Bounded body text.
    pub body: String,
    /// Structured scalar fields extracted from `event.data`.
    pub fields: Vec<RenderedField>,
    /// Full plain-text message, bounded to [`MAX_MESSAGE_CHARS`].
    pub plain_text: String,
    /// Full rich Markdown message, bounded to [`MAX_MESSAGE_CHARS`].
    pub markdown: String,
    /// HTML email body.
    pub html: String,
    /// Localized priority label.
    pub priority_label: String,
    /// Localized event kind label.
    pub kind_label: String,
    /// Localized category label.
    pub category_label: String,
    /// RFC 3339 UTC timestamp.
    pub timestamp: String,
    /// Event occurrence timestamp.
    pub occurred_at: chrono::DateTime<chrono::Utc>,
}

/// Localized label for a priority.
pub fn localized_priority_label(
    priority: NotificationPriority,
    language: NotificationLanguage,
) -> &'static str {
    match (priority, language) {
        (NotificationPriority::Low, NotificationLanguage::En) => "Low",
        (NotificationPriority::Normal, NotificationLanguage::En) => "Normal",
        (NotificationPriority::High, NotificationLanguage::En) => "High",
        (NotificationPriority::Critical, NotificationLanguage::En) => "Critical",
        (NotificationPriority::Low, NotificationLanguage::ZhCn) => "低",
        (NotificationPriority::Normal, NotificationLanguage::ZhCn) => "普通",
        (NotificationPriority::High, NotificationLanguage::ZhCn) => "高",
        (NotificationPriority::Critical, NotificationLanguage::ZhCn) => "紧急",
    }
}

/// Localized label for an event kind.
pub fn localized_kind_label(
    kind: &NotificationEventKind,
    language: NotificationLanguage,
) -> String {
    let label = match (kind, language) {
        (NotificationEventKind::LiveStarted, NotificationLanguage::En) => "Live started",
        (NotificationEventKind::LiveEnded, NotificationLanguage::En) => "Live ended",
        (NotificationEventKind::RecordingStarted, NotificationLanguage::En) => "Recording started",
        (NotificationEventKind::RecordingSegmentCompleted, NotificationLanguage::En) => {
            "Segment completed"
        }
        (NotificationEventKind::RecordingError, NotificationLanguage::En) => "Recording error",
        (NotificationEventKind::PostprocessStarted, NotificationLanguage::En) => {
            "Post-processing started"
        }
        (NotificationEventKind::PostprocessCompleted, NotificationLanguage::En) => {
            "Post-processing completed"
        }
        (NotificationEventKind::PostprocessFailed, NotificationLanguage::En) => {
            "Post-processing failed"
        }
        (NotificationEventKind::SystemHealth, NotificationLanguage::En) => "System health",
        (NotificationEventKind::SystemStartup, NotificationLanguage::En) => "System started",
        (NotificationEventKind::SystemShutdown, NotificationLanguage::En) => "System shutdown",
        (NotificationEventKind::DanmakuDisconnected, NotificationLanguage::En) => {
            "Danmaku disconnected"
        }
        (NotificationEventKind::DanmakuRecovered, NotificationLanguage::En) => "Danmaku recovered",
        (NotificationEventKind::DetectionError, NotificationLanguage::En) => "Detection error",
        (NotificationEventKind::DetectionRecovered, NotificationLanguage::En) => {
            "Detection recovered"
        }
        (NotificationEventKind::Test, NotificationLanguage::En) => "Test notification",
        (NotificationEventKind::LiveStarted, NotificationLanguage::ZhCn) => "开播",
        (NotificationEventKind::LiveEnded, NotificationLanguage::ZhCn) => "下播",
        (NotificationEventKind::RecordingStarted, NotificationLanguage::ZhCn) => "开始录制",
        (NotificationEventKind::RecordingSegmentCompleted, NotificationLanguage::ZhCn) => {
            "分段完成"
        }
        (NotificationEventKind::RecordingError, NotificationLanguage::ZhCn) => "录制出错",
        (NotificationEventKind::PostprocessStarted, NotificationLanguage::ZhCn) => "后处理开始",
        (NotificationEventKind::PostprocessCompleted, NotificationLanguage::ZhCn) => "后处理完成",
        (NotificationEventKind::PostprocessFailed, NotificationLanguage::ZhCn) => "后处理失败",
        (NotificationEventKind::SystemHealth, NotificationLanguage::ZhCn) => "系统健康",
        (NotificationEventKind::SystemStartup, NotificationLanguage::ZhCn) => "系统启动",
        (NotificationEventKind::SystemShutdown, NotificationLanguage::ZhCn) => "系统关闭",
        (NotificationEventKind::DanmakuDisconnected, NotificationLanguage::ZhCn) => "弹幕断开",
        (NotificationEventKind::DanmakuRecovered, NotificationLanguage::ZhCn) => "弹幕恢复",
        (NotificationEventKind::DetectionError, NotificationLanguage::ZhCn) => "检测异常",
        (NotificationEventKind::DetectionRecovered, NotificationLanguage::ZhCn) => "检测恢复",
        (NotificationEventKind::Test, NotificationLanguage::ZhCn) => "测试通知",
        (NotificationEventKind::Custom(code), _) => return truncate_chars(code, MAX_TITLE_CHARS),
    };
    label.to_string()
}

/// Localized label for an event category.
pub fn localized_category_label(
    category: &NotificationCategory,
    language: NotificationLanguage,
) -> String {
    let label = match (category, language) {
        (NotificationCategory::Live, NotificationLanguage::En) => "Live",
        (NotificationCategory::Recording, NotificationLanguage::En) => "Recording",
        (NotificationCategory::Postprocess, NotificationLanguage::En) => "Post-processing",
        (NotificationCategory::System, NotificationLanguage::En) => "System",
        (NotificationCategory::Danmaku, NotificationLanguage::En) => "Danmaku",
        (NotificationCategory::Detection, NotificationLanguage::En) => "Detection",
        (NotificationCategory::Live, NotificationLanguage::ZhCn) => "直播",
        (NotificationCategory::Recording, NotificationLanguage::ZhCn) => "录制",
        (NotificationCategory::Postprocess, NotificationLanguage::ZhCn) => "后处理",
        (NotificationCategory::System, NotificationLanguage::ZhCn) => "系统",
        (NotificationCategory::Danmaku, NotificationLanguage::ZhCn) => "弹幕",
        (NotificationCategory::Detection, NotificationLanguage::ZhCn) => "检测",
        (NotificationCategory::Custom(value), _) => return truncate_chars(value, MAX_TITLE_CHARS),
    };
    label.to_string()
}

/// Render a notification in the requested language.
pub fn render(event: &NotificationEvent, language: NotificationLanguage) -> RenderedNotification {
    let fallback_title = localized_kind_label(&event.kind, language);
    let raw_title = event.title.trim();
    let title_source = if raw_title.is_empty() {
        fallback_title.as_str()
    } else {
        raw_title
    };
    let title = truncate_chars(&single_line(title_source), MAX_TITLE_CHARS);
    let body = truncate_chars(&normalize_body(event.body.trim()), MAX_BODY_CHARS);
    let fields = structured_fields(&event.data);
    let priority_label = localized_priority_label(event.priority, language).to_string();
    let kind_label = localized_kind_label(&event.kind, language);
    let category_label = localized_category_label(&event.category, language);
    let timestamp = event.occurred_at.to_rfc3339_opts(SecondsFormat::Secs, true);

    let labels = MetaLabels::for_language(language);

    let plain_text = build_plain(
        &title,
        &body,
        &fields,
        &labels,
        &priority_label,
        &category_label,
        &kind_label,
        &timestamp,
    );
    let markdown = build_markdown(
        &title,
        &body,
        &fields,
        &labels,
        &priority_label,
        &category_label,
        &kind_label,
        &timestamp,
        true,
    );
    let html = build_html(
        &title,
        &body,
        &fields,
        &priority_label,
        &category_label,
        &kind_label,
        &timestamp,
    );

    RenderedNotification {
        language,
        title,
        body,
        fields,
        plain_text,
        markdown,
        html,
        priority_label,
        kind_label,
        category_label,
        timestamp,
        occurred_at: event.occurred_at,
    }
}

/// Render a plain-text notification.
pub fn render_plain(event: &NotificationEvent, language: NotificationLanguage) -> String {
    render(event, language).plain_text
}

/// Render a rich Markdown notification.
pub fn render_rich(event: &NotificationEvent, language: NotificationLanguage) -> String {
    render(event, language).markdown
}

/// Render an HTML email body.
pub fn render_html(event: &NotificationEvent, language: NotificationLanguage) -> String {
    render(event, language).html
}

/// Build the generic JSON webhook payload.
pub fn build_webhook_payload(event: &NotificationEvent, language: NotificationLanguage) -> Value {
    let rendered = render(event, language);
    json!({
        "id": event.id,
        "event": event.kind.as_str(),
        "kind": event.kind.as_str(),
        "category": event.category.as_str(),
        "priority": event.priority.as_int(),
        "priorityLabel": rendered.priority_label,
        "title": rendered.title,
        "body": rendered.body,
        "text": rendered.plain_text,
        "markdown": rendered.markdown,
        "language": language.as_str(),
        "occurredAt": rendered.timestamp,
        "data": event.data,
    })
}

/// Build a Feishu interactive card webhook payload.
pub fn build_feishu_card(event: &NotificationEvent, language: NotificationLanguage) -> Value {
    let rendered = render(event, language);
    let template = match event.priority {
        NotificationPriority::Low => "grey",
        NotificationPriority::Normal => "blue",
        NotificationPriority::High => "orange",
        NotificationPriority::Critical => "red",
    };
    let content = build_markdown(
        &rendered.title,
        &rendered.body,
        &rendered.fields,
        &MetaLabels::for_language(language),
        &rendered.priority_label,
        &rendered.category_label,
        &rendered.kind_label,
        &rendered.timestamp,
        false,
    );
    let mut elements = vec![json!({
        "tag": "div",
        "text": {
            "tag": "lark_md",
            "content": content,
        },
    })];
    if let Some(url) = action_url(event) {
        elements.push(json!({
            "tag": "action",
            "actions": [{
                "tag": "button",
                "text": {
                    "tag": "plain_text",
                    "content": action_label(language),
                },
                "type": "primary",
                "url": url,
            }],
        }));
    }
    elements.push(json!({"tag": "hr"}));
    elements.push(json!({
        "tag": "note",
        "elements": [{
            "tag": "plain_text",
            "content": truncate_chars(
                &format!(
                    "{} · {} · {}",
                    rendered.priority_label, rendered.kind_label, rendered.timestamp
                ),
                MAX_MESSAGE_CHARS,
            ),
        }],
    }));
    json!({
        "msg_type": "interactive",
        "card": {
            "config": {"wide_screen_mode": true},
            "header": {
                "template": template,
                "title": {
                    "tag": "plain_text",
                    "content": rendered.title,
                },
            },
            "elements": elements,
        },
    })
}

/// Build a DingTalk Markdown robot payload.
pub fn build_dingtalk_markdown(event: &NotificationEvent, language: NotificationLanguage) -> Value {
    let rendered = render(event, language);
    json!({
        "msgtype": "markdown",
        "markdown": {
            "title": rendered.title,
            "text": rendered.markdown,
        },
    })
}

/// Build a DingTalk ActionCard robot payload.
pub fn build_dingtalk_action_card(
    event: &NotificationEvent,
    language: NotificationLanguage,
) -> Value {
    let rendered = render(event, language);
    let mut action_card = Map::new();
    action_card.insert("title".to_string(), json!(rendered.title));
    action_card.insert("text".to_string(), json!(rendered.markdown));
    action_card.insert("btnOrientation".to_string(), json!("0"));
    if let Some(url) = action_url(event) {
        action_card.insert("singleTitle".to_string(), json!(action_label(language)));
        action_card.insert("singleURL".to_string(), json!(url));
    }
    json!({
        "msgtype": "actionCard",
        "actionCard": Value::Object(action_card),
    })
}

/// Build the DingTalk payload for the configured message format.
pub fn build_dingtalk_payload(
    event: &NotificationEvent,
    language: NotificationLanguage,
    format: DingTalkFormat,
) -> Value {
    match format {
        DingTalkFormat::Markdown => build_dingtalk_markdown(event, language),
        DingTalkFormat::ActionCard => build_dingtalk_action_card(event, language),
    }
}

struct MetaLabels {
    priority: &'static str,
    category: &'static str,
    event: &'static str,
    time: &'static str,
}

impl MetaLabels {
    fn for_language(language: NotificationLanguage) -> Self {
        match language {
            NotificationLanguage::En => Self {
                priority: "Priority",
                category: "Category",
                event: "Event",
                time: "Time",
            },
            NotificationLanguage::ZhCn => Self {
                priority: "优先级",
                category: "分类",
                event: "事件",
                time: "时间",
            },
        }
    }
}

fn action_label(language: NotificationLanguage) -> &'static str {
    match language {
        NotificationLanguage::En => "View details",
        NotificationLanguage::ZhCn => "查看详情",
    }
}

#[allow(clippy::too_many_arguments)]
fn build_plain(
    title: &str,
    body: &str,
    fields: &[RenderedField],
    labels: &MetaLabels,
    priority_label: &str,
    category_label: &str,
    kind_label: &str,
    timestamp: &str,
) -> String {
    let mut lines = vec![title.to_string()];
    if !body.is_empty() {
        lines.push(String::new());
        lines.push(body.to_string());
    }
    if !fields.is_empty() {
        lines.push(String::new());
        for field in fields {
            lines.push(format!("{}: {}", field.label, field.value));
        }
    }
    lines.push(String::new());
    lines.push(format!("{}: {}", labels.priority, priority_label));
    lines.push(format!(
        "{}: {} · {}: {}",
        labels.category, category_label, labels.event, kind_label
    ));
    lines.push(format!("{}: {}", labels.time, timestamp));
    truncate_chars(&lines.join("\n"), MAX_MESSAGE_CHARS)
}

#[allow(clippy::too_many_arguments)]
fn build_markdown(
    title: &str,
    body: &str,
    fields: &[RenderedField],
    labels: &MetaLabels,
    priority_label: &str,
    category_label: &str,
    kind_label: &str,
    timestamp: &str,
    include_title: bool,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if include_title {
        lines.push(format!("**{}**", escape_markdown(title)));
    }
    if !body.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.push(body.to_string());
    }
    if !fields.is_empty() {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        for field in fields {
            lines.push(format!(
                "- **{}**: {}",
                escape_markdown(&field.label),
                escape_markdown(&field.value)
            ));
        }
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    lines.push(format!(
        "> {}: **{}** · {} · {}",
        labels.priority,
        priority_label,
        escape_markdown(category_label),
        escape_markdown(kind_label)
    ));
    lines.push(format!("> {}: {}", labels.time, timestamp));
    truncate_chars(&lines.join("\n"), MAX_MESSAGE_CHARS)
}

#[allow(clippy::too_many_arguments)]
fn build_html(
    title: &str,
    body: &str,
    fields: &[RenderedField],
    priority_label: &str,
    category_label: &str,
    kind_label: &str,
    timestamp: &str,
) -> String {
    let title = escape_html(title);
    let body_html = if body.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div style="margin:16px 0;white-space:pre-wrap;line-height:1.55;color:#0f172a;">{}</div>"#,
            escape_html(body)
        )
    };
    let fields_html = if fields.is_empty() {
        String::new()
    } else {
        let mut rows = String::new();
        for field in fields {
            rows.push_str(&format!(
                r#"<tr><td style="padding:4px 12px 4px 0;color:#64748b;white-space:nowrap;vertical-align:top;">{}</td><td style="padding:4px 0;color:#0f172a;vertical-align:top;">{}</td></tr>"#,
                escape_html(&field.label),
                escape_html(&field.value)
            ));
        }
        format!(
            r#"<table style="border-collapse:collapse;margin:12px 0;font-size:14px;">{rows}</table>"#
        )
    };
    format!(
        r#"<!DOCTYPE html>
<html>
<body style="margin:0;padding:24px;background:#f1f5f9;font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;">
  <div style="max-width:600px;margin:0 auto;background:#ffffff;border:1px solid #e2e8f0;border-radius:12px;overflow:hidden;">
    <div style="padding:20px 24px;">
      <h2 style="margin:0 0 12px;font-size:18px;line-height:1.35;color:#0f172a;">{title}</h2>
      {body_html}
      {fields_html}
    </div>
    <div style="padding:12px 24px;background:#f8fafc;border-top:1px solid #e2e8f0;color:#64748b;font-size:12px;line-height:1.5;">
      {priority_label} · {category_label} · {kind_label} · {timestamp}
    </div>
  </div>
</body>
</html>"#,
        priority_label = escape_html(priority_label),
        category_label = escape_html(category_label),
        kind_label = escape_html(kind_label),
        timestamp = escape_html(timestamp),
    )
}

fn structured_fields(data: &Value) -> Vec<RenderedField> {
    let Some(object) = data.as_object() else {
        return Vec::new();
    };
    let mut fields = Vec::new();
    for (key, value) in object {
        if fields.len() >= MAX_FIELDS {
            break;
        }
        if is_sensitive_key(key) {
            continue;
        }
        let rendered_value = match value {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            Value::Bool(boolean) => Some(boolean.to_string()),
            Value::Null | Value::Array(_) | Value::Object(_) => None,
        };
        let Some(rendered_value) = rendered_value else {
            continue;
        };
        let value = single_line(&rendered_value);
        if value.is_empty() {
            continue;
        }
        fields.push(RenderedField {
            label: truncate_chars(&single_line(key), MAX_FIELD_LABEL_CHARS),
            value: truncate_chars(&value, MAX_FIELD_VALUE_CHARS),
        });
    }
    fields
}

fn is_sensitive_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    [
        "secret",
        "token",
        "password",
        "passwd",
        "cookie",
        "authorization",
        "credential",
        "api_key",
        "apikey",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn action_url(event: &NotificationEvent) -> Option<String> {
    let object = event.data.as_object()?;
    for key in ["url", "link", "room_url", "action_url"] {
        let Some(value) = object.get(key).and_then(Value::as_str) else {
            continue;
        };
        let value = value.trim();
        if value.is_empty()
            || value.chars().count() > MAX_ACTION_URL_CHARS
            || value.chars().any(char::is_whitespace)
        {
            continue;
        }
        if value.starts_with("https://") || value.starts_with("http://") {
            return Some(value.to_string());
        }
    }
    None
}

fn normalize_body(body: &str) -> String {
    body.replace("\r\n", "\n").replace('\r', "\n")
}

fn single_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(crate) fn truncate_chars(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if input.chars().count() <= max_chars {
        return input.to_string();
    }
    let keep = max_chars.saturating_sub(1);
    let mut output: String = input.chars().take(keep).collect();
    output.push('…');
    output
}

fn escape_markdown(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for character in input.chars() {
        if matches!(
            character,
            '\\' | '*' | '_' | '`' | '[' | ']' | '#' | '>' | '|'
        ) {
            output.push('\\');
        }
        output.push(character);
    }
    output
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
