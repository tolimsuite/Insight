# Encryption Rules

These rules apply whenever code performs encryption, decryption, hashing, message
authentication, digital signatures, random-number generation, key generation, or key storage.

## Approved Facade

- Use the project's approved cryptography library or facade for every cryptographic operation.
- A single repository-owned module is the only place allowed to declare the underlying
  cryptography dependencies; it exposes facades, and every other module uses those facades.
  Other modules must not import the underlying cryptography types.
- `insight-shared::crypto::CredentialCipher` is the approved credential-at-rest facade and the
  only module allowed to import `chacha20poly1305` 0.11.0. It uses XChaCha20-Poly1305 with a
  fresh random nonce and profile-bound associated data. The 64-character hexadecimal master
  key comes from `INSIGHT_CREDENTIALS__MASTER_KEY`; an absent key disables settings writes and
  prevents decrypting saved profiles, while an invalid key fails startup validation. Never log
  or return the key or plaintext.
- Declare the cryptography version once in the single dependency management location; build
  files reference it through that declaration.

## Prohibited

- Do not implement or copy cryptographic algorithms, modes, or padding.
- Do not call low-level cryptography provider APIs directly from application code. Use the
  approved facade; only the facade module may touch the provider API it wraps.
- Do not add another general-purpose cryptography library.
- Do not use ECB mode, DES, 3DES, RC4, MD5, or SHA-1 for any security purpose.
- Do not catch a cryptographic failure and continue with a fallback value or a weaker
  algorithm.
- Do not hardcode keys, passwords, or secrets in source code or configuration files.
- Do not compare secrets, tags, or digests with ordinary equality; use a constant-time
  comparison from the approved facade.

## TLS and Certificates

- Configure TLS trust through the approved client library or protocol SDK; do not manage key
  stores or trust managers directly in application code.
- Parsing a certificate to extract public key material is allowed only in the integration
  adapter that needs it, and signature verification must still go through the approved facade.

## Required

- Use AEAD algorithms for symmetric encryption, such as AES-256-GCM or ChaCha20-Poly1305.
- Use a unique, never-reused nonce or IV per encryption operation.
- Obtain keys through the approved key-management facade; do not generate or store them ad hoc.
- Treat plaintext and key material as sensitive: never log them or include them in error
  messages.
- When the approved facade lacks a required capability, stop and report it instead of building a
  workaround.

## Review

For every change that touches cryptography, confirm:

- the operation goes through the approved facade;
- no direct low-level cryptography import was introduced outside the facade module;
- no prohibited algorithm, hardcoded secret, or insecure fallback was added.