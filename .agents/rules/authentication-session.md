# Authentication and Session Rules

These rules apply whenever code touches authentication, sessions, tokens, permissions, or SSO
flows.

> Insight has not chosen an authentication or session mechanism yet. Record the choice in
> `AGENTS.md` before implementing login, sessions, or SSO. The rules below apply once it exists.

## Framework Ownership

- Use one approved authentication and session framework for login state, session and token
  lifecycle, permission checks, and SSO flows. Do not hand-roll parallel session, cookie, or
  token mechanisms.
- Integrate through the framework's official adapter for the project's platform. Do not add a
  second authentication, session, or SSO framework.
- Keep every artifact of that framework on the same version, declared once in the single
  dependency management location.

## Sessions and Tokens

- Configure token name, timeout, activity timeout, concurrency policy, and token style through
  the framework's configuration. Do not scatter these values as constants in code.
- Persist sessions through the framework's session store abstraction. Production uses the
  approved server-side store; local runs and tests may use an in-memory implementation.
- Do not put long-lived personal data in session values or token payloads; store identifiers and
  resolve details server-side.
- Logout and kick-out must revoke server-side state, not only clear the client cookie.

## Authorization

- Register one interceptor, filter, or equivalent at the transport boundary for route-level
  rules, and use the framework's authorization annotations or checks on handlers.
- Permission and role data comes from the project's own authorization model; never trust
  authorization claims supplied by clients.
- Deny by default: a protected route must carry an explicit check.

## SSO

- One component owns login state and sessions. Protocol endpoints authenticate by reading or
  terminating the existing session through dedicated bridges; they never perform a second
  password login.
- Protocol tickets and assertions are owned by their protocol modules. Do not enable a second
  SSO mechanism on top of the session framework without an explicit decision.
- All redirect, callback, and logout targets are validated against configuration or a client
  registration allowlist; never echo an unvalidated target back to the client.
- When cross-system tickets, assertions, or messages are signed or encrypted, use the approved
  cryptography facade described in `.agents/rules/encryption.md`.

## Review

- Confirm no parallel token or session mechanism was introduced.
- Confirm protected routes carry an explicit authorization check.
- Confirm SSO redirect and callback targets are allowlisted.
- Confirm session storage and timeouts are configuration, not code paths.
