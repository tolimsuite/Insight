use chrono::{DateTime, Utc};
use serde_json::json;

use super::formatting::localized_kind_label;
use super::*;

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap()
}

fn live_event(priority: NotificationPriority) -> NotificationEvent {
    NotificationEvent::new(
        NotificationEventKind::LiveStarted,
        priority,
        "Alice is live",
        "Streaming now: ranked matches",
        NotificationLanguage::En,
        now(),
    )
    .with_data(json!({
        "room": "Alice",
        "url": "https://insight.example.com/rooms/1",
        "viewers": 1234,
        "api_token": "must-not-appear",
    }))
}

fn channel_with(
    config: NotificationChannelConfig,
    min_priority: NotificationPriority,
    subscriptions: NotificationSubscriptions,
) -> NotificationChannel {
    NotificationChannel::new("test", config, now())
        .with_min_priority(min_priority)
        .with_subscriptions(subscriptions)
}

#[test]
fn priority_values_and_compatibility_parsing() {
    assert_eq!(NotificationPriority::Low.as_int(), 2);
    assert_eq!(NotificationPriority::Normal.as_int(), 5);
    assert_eq!(NotificationPriority::High.as_int(), 8);
    assert_eq!(NotificationPriority::Critical.as_int(), 10);
    assert_eq!(
        NotificationPriority::from_int(0),
        Some(NotificationPriority::Low)
    );
    assert_eq!(
        NotificationPriority::from_int(2),
        Some(NotificationPriority::Low)
    );
    assert_eq!(
        NotificationPriority::from_int(5),
        Some(NotificationPriority::Normal)
    );
    assert_eq!(
        NotificationPriority::from_int(8),
        Some(NotificationPriority::High)
    );
    assert_eq!(
        NotificationPriority::from_int(10),
        Some(NotificationPriority::Critical)
    );
    assert_eq!(NotificationPriority::from_int(11), None);
    assert_eq!(
        serde_json::to_value(NotificationPriority::High).unwrap(),
        json!(8)
    );
    assert_eq!(
        serde_json::from_value::<NotificationPriority>(json!(5)).unwrap(),
        NotificationPriority::Normal
    );
    assert_eq!(
        serde_json::from_value::<NotificationPriority>(json!("critical")).unwrap(),
        NotificationPriority::Critical
    );
    assert!(serde_json::from_value::<NotificationPriority>(json!(11)).is_err());
    assert!(serde_json::from_value::<NotificationPriority>(json!("info")).is_err());
}

#[test]
fn priority_and_subscription_filters_are_pure_and_independent() {
    let event = live_event(NotificationPriority::High);
    assert!(passes_priority_filter(
        NotificationPriority::High,
        NotificationPriority::High
    ));
    assert!(!passes_priority_filter(
        NotificationPriority::Critical,
        NotificationPriority::High
    ));

    let empty = NotificationSubscriptions::default();
    assert!(!passes_subscription_filter(&empty, &event));

    let by_kind = NotificationSubscriptions::new(vec![NotificationEventKind::LiveStarted], vec![]);
    assert!(passes_subscription_filter(&by_kind, &event));

    let wrong_kind = NotificationSubscriptions::new(vec![NotificationEventKind::LiveEnded], vec![]);
    assert!(!passes_subscription_filter(&wrong_kind, &event));

    let by_category = NotificationSubscriptions::new(vec![], vec![NotificationCategory::Live]);
    assert!(passes_subscription_filter(&by_category, &event));

    let webhook = NotificationChannelConfig::Webhook(WebhookConfig::new("https://hook.example"));
    let accepted = channel_with(
        webhook.clone(),
        NotificationPriority::Normal,
        by_category.clone(),
    );
    assert!(channel_accepts_event(&accepted, &event));

    let too_high = channel_with(
        webhook.clone(),
        NotificationPriority::Critical,
        by_category.clone(),
    );
    assert!(!channel_accepts_event(&too_high, &event));

    let disabled = accepted.clone().with_enabled(false);
    assert!(!channel_accepts_event(&disabled, &event));

    let channels = vec![accepted.clone(), too_high, disabled];
    let ids: Vec<_> = matching_channels(&channels, &event)
        .into_iter()
        .map(|matched| matched.id)
        .collect();
    assert_eq!(ids, vec![accepted.id]);
}

#[test]
fn language_resolution_follows_server_default_when_auto() {
    let config = NotificationChannelConfig::Webhook(WebhookConfig::new("https://hook.example"));
    let auto = NotificationChannel::new("auto", config.clone(), now());
    assert_eq!(
        auto.resolved_language(NotificationLanguage::ZhCn),
        NotificationLanguage::ZhCn
    );
    let pinned = auto.with_language(ChannelLanguage::En);
    assert_eq!(
        pinned.resolved_language(NotificationLanguage::ZhCn),
        NotificationLanguage::En
    );
    assert_eq!(
        NotificationLanguage::parse("zh-cn"),
        Some(NotificationLanguage::ZhCn)
    );
    assert_eq!(ChannelLanguage::parse("auto"), Some(ChannelLanguage::Auto));
    assert_eq!(
        serde_json::to_value(NotificationLanguage::ZhCn).unwrap(),
        json!("zh-CN")
    );
}

#[test]
fn bilingual_formatting_uses_requested_language_and_bounds_length() {
    let event = live_event(NotificationPriority::Critical);

    let english = render(&event, NotificationLanguage::En);
    assert!(english.plain_text.contains("**") || english.plain_text.contains("Alice is live"));
    assert!(english.plain_text.contains("Alice is live"));
    assert!(english.plain_text.contains("Priority: Critical"));
    assert!(
        english
            .plain_text
            .contains("Category: Live · Event: Live started")
    );
    assert!(english.markdown.contains("**Alice is live**"));
    assert!(english.markdown.contains("> Priority: **Critical**"));
    assert!(english.html.contains("Alice is live"));
    assert_eq!(english.priority_label, "Critical");
    assert_eq!(english.kind_label, "Live started");
    assert_eq!(english.category_label, "Live");
    // Sensitive data keys are never rendered as fields.
    assert!(!english.plain_text.contains("must-not-appear"));
    assert!(english.plain_text.contains("room: Alice"));

    let chinese = render(&event, NotificationLanguage::ZhCn);
    assert!(chinese.plain_text.contains("Alice is live"));
    assert!(chinese.plain_text.contains("优先级: 紧急"));
    assert!(chinese.plain_text.contains("分类: 直播 · 事件: 开播"));
    assert!(chinese.plain_text.contains("时间: "));
    assert!(chinese.markdown.contains("> 优先级: **紧急**"));
    assert_eq!(chinese.priority_label, "紧急");
    assert_eq!(chinese.kind_label, "开播");
    assert_eq!(chinese.category_label, "直播");

    let huge_title = "标".repeat(MAX_TITLE_CHARS * 2);
    let huge_body = "📹".repeat(MAX_BODY_CHARS * 2);
    let huge = NotificationEvent::new(
        NotificationEventKind::DetectionError,
        NotificationPriority::High,
        huge_title,
        huge_body,
        NotificationLanguage::ZhCn,
        now(),
    )
    .with_data(json!({ "detail": "错".repeat(1000) }));
    let rendered = render(&huge, NotificationLanguage::ZhCn);
    assert!(rendered.title.chars().count() <= MAX_TITLE_CHARS);
    assert!(rendered.title.ends_with('…'));
    assert!(rendered.body.chars().count() <= MAX_BODY_CHARS);
    assert!(rendered.plain_text.chars().count() <= MAX_MESSAGE_CHARS);
    assert!(rendered.markdown.chars().count() <= MAX_MESSAGE_CHARS);
    assert!(rendered.fields[0].value.chars().count() <= 180);

    assert_eq!(
        render_plain(&event, NotificationLanguage::En),
        render(&event, NotificationLanguage::En).plain_text
    );
}

#[test]
fn feishu_card_json_has_interactive_shape_and_action_button() {
    let event = live_event(NotificationPriority::Critical);
    let payload = build_feishu_card(&event, NotificationLanguage::ZhCn);
    assert_eq!(payload["msg_type"], "interactive");
    assert_eq!(payload["card"]["header"]["template"], "red");
    assert_eq!(payload["card"]["header"]["title"]["tag"], "plain_text");
    assert_eq!(
        payload["card"]["header"]["title"]["content"],
        "Alice is live"
    );
    assert_eq!(payload["card"]["config"]["wide_screen_mode"], true);
    let elements = payload["card"]["elements"].as_array().unwrap();
    assert_eq!(elements[0]["tag"], "div");
    assert_eq!(elements[0]["text"]["tag"], "lark_md");
    let content = elements[0]["text"]["content"].as_str().unwrap();
    assert!(content.contains("优先级"));
    assert!(!content.contains("must-not-appear"));
    let action = elements
        .iter()
        .find(|element| element["tag"] == "action")
        .expect("action element is present for url data");
    assert_eq!(
        action["actions"][0]["url"],
        "https://insight.example.com/rooms/1"
    );
    assert_eq!(action["actions"][0]["text"]["content"], "查看详情");
    assert!(elements.iter().any(|element| element["tag"] == "note"));

    let low = NotificationEvent::new(
        NotificationEventKind::Test,
        NotificationPriority::Low,
        "Ping",
        "ok",
        NotificationLanguage::En,
        now(),
    );
    let low_payload = build_feishu_card(&low, NotificationLanguage::En);
    assert_eq!(low_payload["card"]["header"]["template"], "grey");
}

#[test]
fn dingtalk_markdown_and_action_card_payloads() {
    let event = live_event(NotificationPriority::High);

    let markdown = build_dingtalk_markdown(&event, NotificationLanguage::En);
    assert_eq!(markdown["msgtype"], "markdown");
    assert_eq!(markdown["markdown"]["title"], "Alice is live");
    let text = markdown["markdown"]["text"].as_str().unwrap();
    assert!(text.contains("**Alice is live**"));
    assert!(text.contains("Priority"));
    assert!(!text.contains("must-not-appear"));

    let action = build_dingtalk_action_card(&event, NotificationLanguage::En);
    assert_eq!(action["msgtype"], "actionCard");
    assert_eq!(action["actionCard"]["title"], "Alice is live");
    assert_eq!(action["actionCard"]["btnOrientation"], "0");
    assert_eq!(action["actionCard"]["singleTitle"], "View details");
    assert_eq!(
        action["actionCard"]["singleURL"],
        "https://insight.example.com/rooms/1"
    );
    assert!(
        action["actionCard"]["text"]
            .as_str()
            .unwrap()
            .contains("Priority")
    );

    let selected =
        build_dingtalk_payload(&event, NotificationLanguage::En, DingTalkFormat::ActionCard);
    assert_eq!(selected["msgtype"], "actionCard");
    let default_payload =
        build_dingtalk_payload(&event, NotificationLanguage::En, DingTalkFormat::Markdown);
    assert_eq!(default_payload["msgtype"], "markdown");
}

#[test]
fn webhook_payload_contains_event_metadata_and_rendered_text() {
    let event = live_event(NotificationPriority::High);
    let payload = build_webhook_payload(&event, NotificationLanguage::ZhCn);
    assert_eq!(payload["id"], event.id.to_string());
    assert_eq!(payload["event"], "live_started");
    assert_eq!(payload["priority"], 8);
    assert_eq!(payload["priorityLabel"], "高");
    assert_eq!(payload["language"], "zh-CN");
    assert_eq!(payload["title"], "Alice is live");
    assert_eq!(payload["data"]["room"], "Alice");
    assert!(payload["text"].as_str().unwrap().contains("优先级: 高"));
}

#[test]
fn config_debug_output_redacts_all_secrets() {
    let webhook = NotificationChannelConfig::Webhook(WebhookConfig {
        url: "https://hooks.example/secret-token".to_string(),
        method: "POST".to_string(),
        headers: vec![WebhookHeader {
            name: "X-Api-Key".to_string(),
            value: "header-secret".to_string(),
        }],
        auth: Some(WebhookAuth::Bearer {
            token: "bearer-secret".to_string(),
        }),
        timeout_secs: 15,
        proxy: ProxyConfig::Explicit {
            url: "http://user:proxy-secret@proxy.example:8080".to_string(),
        },
    });
    let debug = format!("{webhook:?}");
    assert!(debug.contains("<redacted>"));
    assert!(!debug.contains("secret-token"));
    assert!(!debug.contains("header-secret"));
    assert!(!debug.contains("bearer-secret"));
    assert!(!debug.contains("proxy-secret"));

    let basic = format!(
        "{:?}",
        WebhookAuth::Basic {
            username: "user-secret".to_string(),
            password: "password-secret".to_string(),
        }
    );
    assert!(!basic.contains("user-secret"));
    assert!(!basic.contains("password-secret"));

    let email = EmailConfig {
        host: "smtp.example".to_string(),
        port: 587,
        username: Some("smtp-user-secret".to_string()),
        password: Some("smtp-password-secret".to_string()),
        from: "sender-secret@example.com".to_string(),
        to: vec!["recipient-secret@example.com".to_string()],
        tls: EmailTlsMode::StartTls,
        timeout_secs: 20,
    };
    let debug = format!("{email:?}");
    assert!(!debug.contains("smtp-user-secret"));
    assert!(!debug.contains("smtp-password-secret"));
    assert!(!debug.contains("sender-secret"));
    assert!(!debug.contains("recipient-secret"));
    assert!(debug.contains("recipient_count: 1"));

    let feishu = FeishuConfig {
        webhook_url: "https://open.feishu.cn/hook/feishu-secret".to_string(),
        secret: Some("feishu-sign-secret".to_string()),
        timeout_secs: 30,
        proxy: ProxyConfig::Inherit,
    };
    let debug = format!("{feishu:?}");
    assert!(!debug.contains("feishu-secret"));
    assert!(!debug.contains("feishu-sign-secret"));

    let dingtalk = DingTalkConfig {
        webhook_url: "https://oapi.dingtalk.com/robot/send?access_token=ding-secret".to_string(),
        secret: Some("ding-sign-secret".to_string()),
        format: DingTalkFormat::Markdown,
        keyword: Some("Insight".to_string()),
        timeout_secs: 30,
        proxy: ProxyConfig::Direct,
    };
    let debug = format!("{dingtalk:?}");
    assert!(!debug.contains("ding-secret"));
    assert!(!debug.contains("ding-sign-secret"));

    let channel =
        NotificationChannel::new("alerts", NotificationChannelConfig::Feishu(feishu), now());
    let debug = format!("{channel:?}");
    assert!(!debug.contains("feishu-secret"));
    assert!(!debug.contains("feishu-sign-secret"));
    assert!(debug.contains("alerts"));
}

#[test]
fn channel_config_serde_round_trip_includes_discriminator() {
    let configs = vec![
        NotificationChannelConfig::Webhook(WebhookConfig::new("https://hook.example")),
        NotificationChannelConfig::Email(EmailConfig::new(
            "smtp.example",
            587,
            "from@example.com",
            vec!["to@example.com".to_string()],
        )),
        NotificationChannelConfig::Feishu(FeishuConfig::new("https://feishu.example/hook")),
        NotificationChannelConfig::DingTalk(DingTalkConfig::new("https://dingtalk.example/hook")),
    ];
    for config in configs {
        let value = serde_json::to_value(&config).unwrap();
        assert!(value["type"].is_string());
        let decoded: NotificationChannelConfig = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, config);
        assert_eq!(decoded.kind(), config.kind());
    }
}

#[test]
fn custom_kinds_and_categories_remain_extensible() {
    let event = NotificationEvent::new(
        NotificationEventKind::Custom("credential_expired".to_string()),
        NotificationPriority::High,
        "Credential expired",
        "Re-login required",
        NotificationLanguage::En,
        now(),
    );
    assert_eq!(event.kind.as_str(), "credential_expired");
    assert_eq!(event.category.as_str(), "credential_expired");
    assert_eq!(
        serde_json::from_str::<NotificationEventKind>("\"credential_expired\"").unwrap(),
        event.kind
    );
    assert!(localized_kind_label(&event.kind, NotificationLanguage::ZhCn).contains("credential"));
    let test_event = NotificationEvent::test(NotificationLanguage::ZhCn, now());
    assert_eq!(test_event.priority, NotificationPriority::Normal);
    assert_eq!(test_event.kind, NotificationEventKind::Test);
    assert!(test_event.title.contains("测试"));
}
