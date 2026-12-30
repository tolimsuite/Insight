//! Authenticated encryption for administrator-managed credentials at rest.

use std::fmt;

use chacha20poly1305::aead::{Aead, Generate, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use sha2::{Digest, Sha256};

/// Lowercase hexadecimal SHA-256 digest used for device-token lookups.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut encoded = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write;
        write!(encoded, "{byte:02x}").expect("writing to a string cannot fail");
    }
    encoded
}

/// Constant-time byte comparison for enrollment and device tokens.
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0_u8;
    for (left_byte, right_byte) in left.iter().zip(right) {
        difference |= left_byte ^ right_byte;
    }
    difference == 0
}

const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;
const SEALED_VERSION: u8 = 1;

/// Errors from parsing, sealing, or opening administrator-managed credentials.
#[derive(Debug, thiserror::Error)]
pub enum CredentialCipherError {
    /// The configured key is not a 32-byte hexadecimal value.
    #[error("credential encryption key must be 64 hexadecimal characters")]
    InvalidKey,
    /// The ciphertext could not be authenticated or decrypted.
    #[error("stored credential ciphertext is invalid or could not be decrypted")]
    InvalidCiphertext,
}

/// XChaCha20-Poly1305 facade used only for persisted credential values.
#[derive(Clone)]
pub struct CredentialCipher {
    key: [u8; KEY_LEN],
}

impl fmt::Debug for CredentialCipher {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("CredentialCipher(<redacted>)")
    }
}

impl CredentialCipher {
    /// Parse a 64-character hexadecimal 256-bit key.
    pub fn from_hex(encoded: &str) -> Result<Self, CredentialCipherError> {
        let encoded = encoded.trim();
        if encoded.len() != KEY_LEN * 2 {
            return Err(CredentialCipherError::InvalidKey);
        }
        let mut key = [0_u8; KEY_LEN];
        let (pairs, _) = encoded.as_bytes().as_chunks::<2>();
        for (index, pair) in pairs.iter().enumerate() {
            let high = decode_nibble(pair[0]).ok_or(CredentialCipherError::InvalidKey)?;
            let low = decode_nibble(pair[1]).ok_or(CredentialCipherError::InvalidKey)?;
            key[index] = (high << 4) | low;
        }
        Ok(Self { key })
    }

    /// Seal plaintext with a fresh random nonce and bind it to the associated data.
    pub fn seal(
        &self,
        associated_data: &[u8],
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CredentialCipherError> {
        let cipher = XChaCha20Poly1305::new_from_slice(&self.key)
            .map_err(|_| CredentialCipherError::InvalidKey)?;
        let nonce = XNonce::generate();
        let ciphertext = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: associated_data,
                },
            )
            .map_err(|_| CredentialCipherError::InvalidCiphertext)?;
        let mut sealed = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        sealed.push(SEALED_VERSION);
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&ciphertext);
        Ok(sealed)
    }

    /// Open ciphertext produced by [`Self::seal`] with the same associated data.
    pub fn open(
        &self,
        associated_data: &[u8],
        sealed: &[u8],
    ) -> Result<Vec<u8>, CredentialCipherError> {
        if sealed.len() <= 1 + NONCE_LEN || sealed[0] != SEALED_VERSION {
            return Err(CredentialCipherError::InvalidCiphertext);
        }
        let cipher = XChaCha20Poly1305::new_from_slice(&self.key)
            .map_err(|_| CredentialCipherError::InvalidKey)?;
        let nonce = XNonce::try_from(&sealed[1..1 + NONCE_LEN])
            .map_err(|_| CredentialCipherError::InvalidCiphertext)?;
        cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: &sealed[1 + NONCE_LEN..],
                    aad: associated_data,
                },
            )
            .map_err(|_| CredentialCipherError::InvalidCiphertext)
    }
}

fn decode_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cipher() -> CredentialCipher {
        CredentialCipher::from_hex(&"11".repeat(KEY_LEN)).expect("test key parses")
    }

    #[test]
    fn rejects_keys_that_are_not_32_bytes_of_hex() {
        assert!(matches!(
            CredentialCipher::from_hex("abcd"),
            Err(CredentialCipherError::InvalidKey)
        ));
        assert!(matches!(
            CredentialCipher::from_hex(&"zz".repeat(KEY_LEN)),
            Err(CredentialCipherError::InvalidKey)
        ));
        assert!(CredentialCipher::from_hex(&"AB".repeat(KEY_LEN)).is_ok());
    }

    #[test]
    fn seals_and_opens_with_associated_data() {
        let cipher = cipher();
        let sealed = cipher.seal(b"profile-1", b"access-id\nsecret").unwrap();
        assert_eq!(
            cipher.open(b"profile-1", &sealed).unwrap(),
            b"access-id\nsecret"
        );
        assert!(cipher.open(b"profile-2", &sealed).is_err());
    }

    #[test]
    fn rejects_tampering_and_reuses_no_nonce() {
        let cipher = cipher();
        let first = cipher.seal(b"profile", b"secret").unwrap();
        let second = cipher.seal(b"profile", b"secret").unwrap();
        assert_ne!(first, second);
        let mut tampered = first.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 1;
        assert!(cipher.open(b"profile", &tampered).is_err());
        assert!(cipher.open(b"profile", &first[..NONCE_LEN]).is_err());
    }

    #[test]
    fn debug_output_never_contains_the_key() {
        let cipher = cipher();
        let debug = format!("{cipher:?}");
        assert!(debug.contains("redacted"));
        assert!(!debug.contains("1111"));
    }

    #[test]
    fn hashes_tokens_and_compares_without_early_exit() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(constant_time_eq(b"same-secret", b"same-secret"));
        assert!(!constant_time_eq(b"same-secret", b"same-secrex"));
        assert!(!constant_time_eq(b"short", b"longer"));
    }
}
