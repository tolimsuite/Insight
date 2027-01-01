//! Channel-kind dispatch for notification senders.

use async_trait::async_trait;
use insight_application::notification::ChannelSender;
use insight_domain::notification::{
    NotificationChannel, NotificationChannelConfig, NotificationEvent, NotificationLanguage,
};

use super::{dingtalk, email, feishu, webhook};

/// Delivers notification events to Webhook, Email, Feishu, and DingTalk channels.
#[derive(Debug, Clone, Copy, Default)]
pub struct NotificationSender;

impl NotificationSender {
    /// Create a sender.
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ChannelSender for NotificationSender {
    async fn send(
        &self,
        channel: &NotificationChannel,
        event: &NotificationEvent,
        language: NotificationLanguage,
    ) -> Result<(), String> {
        match &channel.config {
            NotificationChannelConfig::Webhook(config) => {
                webhook::send(config, event, language).await
            }
            NotificationChannelConfig::Email(config) => email::send(config, event, language).await,
            NotificationChannelConfig::Feishu(config) => {
                feishu::send(config, event, language).await
            }
            NotificationChannelConfig::DingTalk(config) => {
                dingtalk::send(config, event, language).await
            }
        }
    }
}
