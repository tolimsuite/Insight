# Authentication and Session Rules

These rules apply whenever code touches authentication, sessions, tokens, permissions, or SSO
flows.

## Approved flow

- Both the user side and the admin console sign in through BrainID OpenID Connect.
- Use the official `brainid-oapi-sdk` crate, consumed as a Cargo git dependency from
  `https://github.com/tolimsuite/BrainID.git` pinned to an official tag, for Authorization Code
  flow with PKCE, callback token exchange, ID-token validation, token introspection, end-session
  URL construction and logout-token verification. Do not add another OIDC protocol
  implementation. The refresh-token grant remains a thin HTTP adapter in `insight-control`
  because the SDK does not expose token refresh.
- Register one BrainID OIDC application/client for Insight. One issuer URL, client id and
  client secret serve both flows; the application registers explicit redirect URIs for the
  `user` and `admin` frontend callbacks and both post-logout redirect URIs. Validate redirect,
  callback, logout, and post-logout targets against that configuration. The `audience` path
  segment only selects a registered callback URI and never grants a role.
- The only role source is the `user_type` claim in the validated ID token: `user` or `admin`.
  Missing or unknown values grant no admin access. Never trust roles from query parameters,
  headers, request bodies, cookies, or local storage.
- Verify the token signature against BrainID JWKS (cached with bounded refresh), plus issuer,
  audience, expiry, not-before, and nonce before reading claims. Store state, nonce, and PKCE
  verifier in the server-side session and consume them once.
- Use `tower-sessions` 0.15.0 with its PostgreSQL SQLx store 0.16.0 for server-side sessions.
  Set the session cookie HttpOnly, Secure, SameSite=Lax. The admin console is mounted at
  `/mgt` on the same origin as visual, so the default deployment uses a host-only session
  cookie; deployments that add other `visual`/`mgt` hostnames must set `session.cookie_domain`
  to their shared dotted parent (browsers reject `Domain=localhost`). Exchange the code server-side and
  keep access and refresh tokens out of browser code. Store identity fields, access and refresh
  tokens, and the validated ID token in the server-side session. Its only browser exposure is the standard
  `id_token_hint` query parameter on BrainID's end-session URL, which the browser immediately
  visits and which must never be logged or persisted.
- Admin endpoints require `user_type == "admin"`; user endpoints require an authenticated
  session. Enforce this centrally in `insight-control` middleware, not in individual handlers
  or by hiding UI.
- Browser auth helpers live in `@insight/site-authentication`: `/auth/login/{audience}` URLs
  for the BrainID OIDC flow, `/auth/me` session reads, and `/auth/logout` with the HttpOnly
  `insight_session` cookie. Its `isAdmin` flag is a UI convenience only; never store a role
  or token in local storage or treat client state as authorization.
- Unauthenticated route guards navigate directly to the BrainID login URL; never render a
  click-to-login screen. The session is rechecked every 25 seconds and on window
  focus/visibility so a session ended in the other frontend is noticed promptly.
- `/auth/me` revalidates the server-side session with BrainID by introspecting the stored
  access token. If it is inactive, refresh the tokens once under a server-side lock and save
  the rotated pair. A BrainID `invalid_grant` response to that refresh means the authorization
  ended, so flush the session and return 401; a transient provider failure must keep the
  session and be retried on the next check. This also ends Insight after logout at BrainID.
- BrainID's configured `logout_notification_url` points to the public
  `POST /auth/logout-notification` endpoint. It accepts a BrainID `logout+jwt` as
  `application/jwt`, verifies RS256 against the global `/connect/jwks` derived from the
  `/connect/<app-code>` issuer, validates issuer, audience, the back-channel `events` claim
  and iat, then deletes every Insight session linked to the BrainID `sid` idempotently by
  `jti`. Logging in records that link using the ID token `sid`. Do not share the browser
  session cookie with BrainID or another application to propagate logout.
- There is no local password login, registration, password reset, or fallback role mechanism.
- Logout revokes the shared server-side session and navigates the browser to BrainID's
  SDK-derived end-session endpoint with the server-held ID token hint and registered
  post-logout redirect URI. The browser uses `location.replace` for this URL.

## Framework ownership

- Use one approved authentication and session stack for login state, session and token
  lifecycle, permission checks, and SSO flows. Do not add a second authentication, session, or
  SSO framework.
- Keep every artifact of that stack on the same version, declared once in the single dependency
  management location.

## Sessions and tokens

- Configure session cookie settings, lifetime, activity timeout, and concurrency behaviour
  through application configuration. Do not scatter these values as constants in code.
- Persist sessions through the approved server-side store. Local runs and tests may use the
  in-memory store.
- Do not put long-lived personal data in session values or token payloads; store identifiers and
  resolve details server-side.
- Logout and kick-out must revoke server-side state, not only clear the client cookie.

## Authorization

- Apply authorization once at the transport boundary through shared middleware, not through
  ad hoc checks scattered across handlers.
- Permission and role data comes from the validated `user_type` claim via the server-side
  session; never trust authorization data supplied by clients.
- Deny by default: a protected route must carry an explicit check. Admin access requires an
  explicit `admin` role.

## Review

- Confirm no parallel token or session mechanism was introduced.
- Confirm protected routes carry an explicit authorization check.
- Confirm redirect and callback targets are allowlisted.
- Confirm session storage and timeouts are configuration, not code paths.
