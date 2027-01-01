//! Shared bounded HTTP client construction for notification senders.

use std::time::Duration;

use insight_domain::notification::ProxyConfig;
use reqwest::Client;

const DEFAULT_TIMEOUT_SECS: u64 = 30;
const MAX_TIMEOUT_SECS: u64 = 300;
const MAX_CONNECT_TIMEOUT_SECS: u64 = 10;

pub(super) fn build_client(proxy: &ProxyConfig, timeout_secs: u64) -> Result<Client, String> {
    let timeout_secs = if timeout_secs == 0 {
        DEFAULT_TIMEOUT_SECS
    } else {
        timeout_secs.min(MAX_TIMEOUT_SECS)
    };
    let timeout = Duration::from_secs(timeout_secs);
    let connect_timeout = timeout.min(Duration::from_secs(MAX_CONNECT_TIMEOUT_SECS));
    let builder = Client::builder()
        .timeout(timeout)
        .connect_timeout(connect_timeout)
        .redirect(reqwest::redirect::Policy::none());
    let builder = match proxy {
        ProxyConfig::Inherit => builder,
        ProxyConfig::Direct => builder.no_proxy(),
        ProxyConfig::Explicit { url } => {
            let proxy = reqwest::Proxy::all(url.as_str())
                .map_err(|_| "invalid proxy configuration".to_string())?;
            builder.proxy(proxy)
        }
    };
    builder
        .build()
        .map_err(|_| "HTTP client initialization failed".to_string())
}

/// Classify a request error without exposing URLs, headers, or credentials.
pub(super) fn transport_error(error: &reqwest::Error, label: &str) -> String {
    if error.is_timeout() {
        format!("{label} request timed out")
    } else if error.is_connect() {
        format!("{label} connection failed")
    } else if error.is_builder() {
        format!("{label} request configuration is invalid")
    } else if error.is_redirect() {
        format!("{label} redirect was rejected")
    } else {
        format!("{label} request failed")
    }
}
