//! SMTP email notification sender using lettre.

use std::time::Duration;

use insight_domain::notification::{
    EmailConfig, EmailTlsMode, NotificationEvent, NotificationLanguage, render,
};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const MAX_TIMEOUT_SECS: u64 = 300;

pub(super) async fn send(
    config: &EmailConfig,
    event: &NotificationEvent,
    language: NotificationLanguage,
) -> Result<(), String> {
    let message = build_message(config, event, language)?;
    let transport = build_transport(config)?;
    transport
        .send(message)
        .await
        .map_err(|_| "SMTP delivery failed".to_string())?;
    Ok(())
}

fn build_message(
    config: &EmailConfig,
    event: &NotificationEvent,
    language: NotificationLanguage,
) -> Result<Message, String> {
    if config.to.is_empty() {
        return Err("email recipient list is empty".to_string());
    }
    let rendered = render(event, language);
    let from = parse_mailbox(&config.from, "sender")?;
    let subject = format!("[Insight · {}] {}", rendered.priority_label, rendered.title);
    let mut builder = Message::builder().from(from).subject(subject);
    for address in &config.to {
        builder = builder.to(parse_mailbox(address, "recipient")?);
    }
    builder
        .multipart(MultiPart::alternative_plain_html(
            rendered.plain_text,
            rendered.html,
        ))
        .map_err(|_| "invalid email message".to_string())
}

fn parse_mailbox(address: &str, role: &str) -> Result<Mailbox, String> {
    address
        .trim()
        .parse::<Mailbox>()
        .map_err(|_| format!("invalid email {role} address"))
}

fn build_transport(config: &EmailConfig) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let host = config.host.trim();
    if host.is_empty() {
        return Err("SMTP host is empty".to_string());
    }
    let port = if config.port == 0 {
        match config.tls {
            EmailTlsMode::Tls => 465,
            EmailTlsMode::StartTls => 587,
            EmailTlsMode::None => 25,
        }
    } else {
        config.port
    };
    let timeout_secs = if config.timeout_secs == 0 {
        DEFAULT_TIMEOUT_SECS
    } else {
        config.timeout_secs.min(MAX_TIMEOUT_SECS)
    };
    let timeout = Duration::from_secs(timeout_secs);
    let mut builder = match config.tls {
        EmailTlsMode::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(host),
        EmailTlsMode::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host),
        EmailTlsMode::None => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(
            host,
        )),
    }
    .map_err(|_| "invalid SMTP TLS configuration".to_string())?;
    builder = builder.port(port).timeout(Some(timeout));
    match (&config.username, &config.password) {
        (Some(username), Some(password)) if !username.trim().is_empty() && !password.is_empty() => {
            builder = builder.credentials(Credentials::new(
                username.trim().to_string(),
                password.clone(),
            ));
        }
        (None, None) => {}
        (Some(username), None) if username.trim().is_empty() => {}
        (None, Some(password)) if password.is_empty() => {}
        _ => {
            return Err("SMTP username and password must both be configured".to_string());
        }
    }
    Ok(builder.build())
}
