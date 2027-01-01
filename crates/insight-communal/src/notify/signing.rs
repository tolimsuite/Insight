//! HMAC-SHA256 signing helpers for Feishu and DingTalk webhooks.

use sha2::{Digest, Sha256};

const BASE64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(super) fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0_u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let digest = Sha256::digest(key);
        key_block[..digest.len()].copy_from_slice(&digest);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }
    let mut inner_pad = [0x36_u8; BLOCK_SIZE];
    let mut outer_pad = [0x5c_u8; BLOCK_SIZE];
    for index in 0..BLOCK_SIZE {
        inner_pad[index] ^= key_block[index];
        outer_pad[index] ^= key_block[index];
    }
    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner_digest = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_digest);
    let outer_digest = outer.finalize();
    let mut output = [0_u8; 32];
    output.copy_from_slice(&outer_digest);
    output
}

pub(super) fn base64_encode(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = chunk[0];
        let second = chunk.get(1).copied().unwrap_or(0);
        let third = chunk.get(2).copied().unwrap_or(0);
        let triple = (u32::from(first) << 16) | (u32::from(second) << 8) | u32::from(third);
        output.push(BASE64_TABLE[((triple >> 18) & 0x3f) as usize] as char);
        output.push(BASE64_TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            output.push(BASE64_TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            output.push('=');
        }
        if chunk.len() > 2 {
            output.push(BASE64_TABLE[(triple & 0x3f) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}

fn percent_encode(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

/// Feishu custom-bot signature: HMAC-SHA256 with key `timestamp + "\n" + secret`
/// over an empty message, base64 encoded.
pub(super) fn feishu_signature(secret: &str, timestamp_secs: i64) -> String {
    let key = format!("{timestamp_secs}\n{secret}");
    let digest = hmac_sha256(key.as_bytes(), b"");
    base64_encode(&digest)
}

/// DingTalk custom-robot signed URL: HMAC-SHA256 with key `secret` over
/// `timestamp_ms + "\n" + secret`, base64 and URL encoded.
pub(super) fn dingtalk_signed_url(
    webhook_url: &str,
    secret: &str,
    timestamp_millis: i64,
) -> String {
    let message = format!("{timestamp_millis}\n{secret}");
    let digest = hmac_sha256(secret.as_bytes(), message.as_bytes());
    let signature = percent_encode(&base64_encode(&digest));
    let separator = if webhook_url.contains('?') { '&' } else { '?' };
    format!("{webhook_url}{separator}timestamp={timestamp_millis}&sign={signature}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn hmac_matches_rfc4231_test_vector() {
        let digest = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            hex(&digest),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn base64_encodes_padding_correctly() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
    }

    #[test]
    fn signed_urls_append_timestamp_and_signature() {
        let feishu = feishu_signature("test-secret", 1_800_000_000);
        assert!(!feishu.is_empty());
        assert!(
            feishu
                .chars()
                .all(|character| character.is_ascii_alphanumeric()
                    || matches!(character, '+' | '/' | '='))
        );
        let url = dingtalk_signed_url(
            "https://oapi.dingtalk.com/robot/send?access_token=abc",
            "test-secret",
            1_800_000_000_000,
        );
        assert!(url.contains("access_token=abc&timestamp=1800000000000&sign="));
        let signature = url.split_once("&sign=").unwrap().1;
        assert!(!signature.is_empty());
        assert!(!signature.contains('+'));
        assert!(!signature.contains('/'));
        assert!(!signature.contains('='));
        let simple = dingtalk_signed_url("https://oapi.dingtalk.com/robot/send", "s", 1);
        assert!(simple.contains("?timestamp=1&sign="));
    }
}
