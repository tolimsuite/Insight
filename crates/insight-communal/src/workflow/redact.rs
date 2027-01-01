//! Redaction of credentials and signed URLs in processor logs and errors.

use std::sync::LazyLock;

use regex::Regex;

static URL_USERINFO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)([a-z][a-z0-9+.-]*://)[^/\s:@]+:[^/\s@]+@").expect("valid userinfo regex")
});
static QUERY_SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)([?&](?:access_token|refresh_token|token|sign|signature|sig|api_key|apikey|key|secret|password|auth|auth_key)=)[^&\s"']+"#,
    )
    .expect("valid query secret regex")
});
static BEARER_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(bearer\s+)[A-Za-z0-9._~+/=-]+").expect("valid bearer regex")
});
static KEY_VALUE_SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)((?:access_token|refresh_token|token|secret|password|passwd|api_key|apikey|authorization)\s*[:=]\s*)[^\s,;"']+"#,
    )
    .expect("valid key value regex")
});

/// Applies built-in credential patterns plus configured literal secrets.
#[derive(Debug, Clone, Default)]
pub(crate) struct Redactor {
    literals: Vec<String>,
}

impl Redactor {
    /// Build a redactor that also replaces every non-empty literal in `literals`.
    pub(crate) fn new(literals: impl IntoIterator<Item = String>) -> Self {
        let literals = literals
            .into_iter()
            .filter(|value| !value.is_empty())
            .collect();
        Self { literals }
    }

    /// Return `text` with secrets replaced by `[REDACTED]`.
    pub(crate) fn scrub(&self, text: &str) -> String {
        let mut scrubbed = URL_USERINFO
            .replace_all(text, "${1}[REDACTED]@")
            .into_owned();
        scrubbed = QUERY_SECRET
            .replace_all(&scrubbed, "${1}[REDACTED]")
            .into_owned();
        scrubbed = BEARER_TOKEN
            .replace_all(&scrubbed, "${1}[REDACTED]")
            .into_owned();
        scrubbed = KEY_VALUE_SECRET
            .replace_all(&scrubbed, "${1}[REDACTED]")
            .into_owned();
        for literal in &self.literals {
            if !literal.is_empty() {
                scrubbed = scrubbed.replace(literal, "[REDACTED]");
            }
        }
        scrubbed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrubs_signed_urls_and_bearer_tokens() {
        let redactor = Redactor::new(["super-secret".to_string()]);
        let text = "GET https://user:pass@example.com/a.mp4?token=abc123&sign=deadbeef Bearer xyz.123 password=hunter2 super-secret";
        let scrubbed = redactor.scrub(text);
        assert!(!scrubbed.contains("pass@"));
        assert!(!scrubbed.contains("abc123"));
        assert!(!scrubbed.contains("deadbeef"));
        assert!(!scrubbed.contains("xyz.123"));
        assert!(!scrubbed.contains("hunter2"));
        assert!(!scrubbed.contains("super-secret"));
        assert!(scrubbed.contains("[REDACTED]"));
    }
}
