//! BrainID login through the official Rust SDK and server-side session identity.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use brainid_oapi_sdk::{
    BrainIDAuth, BrainIDConfig, BrainIDError, InMemoryLogoutStore, InMemoryPendingLoginStore,
    LogoutTokenOutcome, Session as SdkSession, SessionStore as SdkSessionStore,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use tower_sessions::Session;

use insight_domain::ports::BrainIdSessionLinkRepository;
use insight_shared::config::OidcSettings;

pub(crate) const SESSION_IDENTITY_KEY: &str = "insight.identity";
const PENDING_AUTHORIZATION_KEY: &str = "insight.pending_authorization";
pub(crate) const SESSION_ID_TOKEN_KEY: &str = "insight.id_token_hint";
pub(crate) const SESSION_POST_LOGOUT_REDIRECT_URI_KEY: &str = "insight.post_logout_redirect_uri";
pub(crate) const SESSION_TOKENS_KEY: &str = "insight.tokens";
#[cfg(test)]
const BACKCHANNEL_LOGOUT_EVENT: &str = "http://schemas.openid.net/event/backchannel-logout";
const LOGOUT_NOTIFICATION_MAX_AGE_SECS: i64 = 300;
const LOGOUT_NOTIFICATION_FUTURE_SKEW_SECS: i64 = 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SessionTokens {
    pub(crate) access_token: String,
    pub(crate) refresh_token: Option<String>,
}

/// The two configured BrainID login flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Audience {
    /// User-facing login.
    User,
    /// Admin console login.
    Admin,
}

impl Audience {
    /// Parse an audience path segment.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }
}

/// The role granted by the validated user_type claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserType {
    /// Regular user.
    User,
    /// Administrator.
    Admin,
}

impl UserType {
    /// Convert the BrainID claim; unknown values grant no role.
    pub fn from_claim(value: &str) -> Option<Self> {
        match value {
            "user" => Some(Self::User),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }

    /// Return the claim value.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Admin => "admin",
        }
    }
}

/// Identity fields kept in the server-side session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionIdentity {
    /// Stable subject identifier from the ID token.
    pub subject: String,
    /// Preferred username from the ID token, when present.
    pub username: Option<String>,
    /// Parsed role from the validated user_type claim.
    pub user_type: Option<UserType>,
}

#[derive(Serialize, Deserialize)]
struct PendingAuthorization {
    audience: Audience,
    state: String,
}

/// The SDK stores its own session copy; Insight keeps the durable session in tower-sessions.
struct DiscardSdkSessionStore;

#[async_trait]
impl SdkSessionStore for DiscardSdkSessionStore {
    async fn save_session(&self, _session: SdkSession) -> Result<(), BrainIDError> {
        Ok(())
    }

    async fn get_session(&self, _session_id: &str) -> Result<Option<SdkSession>, BrainIDError> {
        Ok(None)
    }

    async fn delete_session(&self, _session_id: &str) -> Result<bool, BrainIDError> {
        Ok(false)
    }

    async fn delete_sessions_by_sid(&self, _sid: &str) -> Result<usize, BrainIDError> {
        Ok(0)
    }

    async fn delete_sessions_by_subject(&self, _subject: &str) -> Result<usize, BrainIDError> {
        Ok(0)
    }
}

/// Shared SDK clients and state used by the authentication handlers.
#[derive(Clone)]
pub struct AuthState {
    user_sdk: Arc<BrainIDAuth>,
    admin_sdk: Arc<BrainIDAuth>,
    http_client: reqwest::Client,
    session_validation_lock: Arc<tokio::sync::Mutex<()>>,
    logout_session_links: Option<Arc<dyn BrainIdSessionLinkRepository>>,
}

/// Errors returned while initializing the BrainID SDK integration.
#[derive(Debug, Error)]
pub enum AuthInitError {
    /// The issuer URL is invalid or is not a BrainID /connect application issuer.
    #[error("invalid OIDC issuer URL: {0}")]
    InvalidIssuer(String),
    /// The SDK configuration could not be built.
    #[error("failed to load BrainID SDK configuration: {0}")]
    SdkConfig(String),
    /// The async HTTP client could not be built.
    #[error("failed to build OIDC HTTP client: {0}")]
    HttpClient(String),
}

/// Errors returned while completing the authorization code flow.
#[derive(Debug, Error)]
pub enum AuthFlowError {
    /// The session has no pending authorization request.
    #[error("no sign-in request is pending")]
    MissingState,
    /// The state parameter does not match the pending request.
    #[error("sign-in state does not match")]
    StateMismatch,
    /// The callback audience does not match the pending request.
    #[error("sign-in audience does not match the pending request")]
    AudienceMismatch,
    /// The authorization code was missing.
    #[error("authorization code is missing")]
    MissingCode,
    /// The provider returned an authorization error.
    #[error("the authorization server rejected the sign-in")]
    ProviderError,
    /// The token endpoint exchange failed.
    #[error("authorization code exchange failed: {0}")]
    TokenExchange(String),
    /// No ID token was returned.
    #[error("token response has no ID token")]
    MissingIdToken,
    /// The session has no ID token to identify the user at logout.
    #[error("server-side session has no ID token hint")]
    MissingLogoutToken,
    /// ID token validation failed.
    #[error("ID token validation failed: {0}")]
    InvalidIdToken(String),
    /// The ID token's access token hash did not match.
    #[error("access token hash does not match the ID token")]
    AccessTokenMismatch,
    /// Access token introspection failed.
    #[error("BrainID access token introspection failed: {0}")]
    TokenIntrospection(String),
    /// Refresh token exchange failed.
    #[error("BrainID token refresh failed: {0}")]
    TokenRefresh(String),
    /// Server-side session access failed.
    #[error("server-side session storage failed: {0}")]
    Session(String),
    /// The BrainID logout notification JWT is invalid.
    #[error("invalid logout notification: {0}")]
    InvalidLogoutNotification(String),
    /// BrainID logout notification signing keys could not be fetched or parsed.
    #[error("BrainID logout notification keys failed: {0}")]
    LogoutNotificationKeys(String),
}

impl AuthState {
    /// Build the official SDK clients for both frontend callbacks from one BrainID application.
    pub fn from_settings(settings: &OidcSettings) -> Result<Self, AuthInitError> {
        let (auth_base_url, app_code) = parse_brainid_issuer(&settings.issuer_url)?;
        let user_sdk = build_sdk(
            settings,
            &auth_base_url,
            &app_code,
            &settings.user_redirect_uri,
            &settings.user_post_logout_redirect_uri,
            None,
            None,
        )?;
        let admin_sdk = build_sdk(
            settings,
            &auth_base_url,
            &app_code,
            &settings.admin_redirect_uri,
            &settings.admin_post_logout_redirect_uri,
            None,
            None,
        )?;
        let http_client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| AuthInitError::HttpClient(error.to_string()))?;
        Ok(Self {
            user_sdk,
            admin_sdk,
            http_client,
            session_validation_lock: Arc::new(tokio::sync::Mutex::new(())),
            logout_session_links: None,
        })
    }

    /// Attach the repository that links Insight sessions to BrainID sessions.
    pub fn with_logout_session_links(
        mut self,
        links: Arc<dyn BrainIdSessionLinkRepository>,
    ) -> Self {
        self.logout_session_links = Some(links);
        self
    }

    fn sdk(&self, audience: Audience) -> &Arc<BrainIDAuth> {
        match audience {
            Audience::User => &self.user_sdk,
            Audience::Admin => &self.admin_sdk,
        }
    }

    /// Start a PKCE authorization-code flow through the official SDK.
    pub async fn begin_login(
        &self,
        session: &Session,
        audience: Audience,
    ) -> Result<String, AuthFlowError> {
        let start = self
            .sdk(audience)
            .start_login(None)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let pending = PendingAuthorization {
            audience,
            state: start.state,
        };
        session
            .insert(PENDING_AUTHORIZATION_KEY, &pending)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        Ok(start.url)
    }

    /// Validate the callback through the SDK and turn it into a server-side session identity.
    pub async fn finish_login(
        &self,
        session: &Session,
        audience: Audience,
        code: Option<String>,
        state: Option<String>,
        provider_error: bool,
    ) -> Result<SessionIdentity, AuthFlowError> {
        let pending = session
            .remove::<PendingAuthorization>(PENDING_AUTHORIZATION_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?
            .ok_or(AuthFlowError::MissingState)?;

        if pending.audience != audience {
            return Err(AuthFlowError::AudienceMismatch);
        }
        if provider_error {
            return Err(AuthFlowError::ProviderError);
        }
        let state = state.ok_or(AuthFlowError::StateMismatch)?;
        if !constant_time_eq(&pending.state, &state) {
            return Err(AuthFlowError::StateMismatch);
        }
        let code = code.ok_or(AuthFlowError::MissingCode)?;

        let mut params = HashMap::new();
        params.insert("code".to_string(), code);
        params.insert("state".to_string(), state);
        let callback = self
            .sdk(audience)
            .handle_callback(&params)
            .await
            .map_err(map_callback_error)?;
        let identity = SessionIdentity {
            subject: callback.session.subject.clone(),
            username: callback
                .session
                .claims
                .get("preferred_username")
                .and_then(Value::as_str)
                .map(str::to_owned),
            user_type: callback
                .session
                .claims
                .get("user_type")
                .and_then(Value::as_str)
                .and_then(UserType::from_claim),
        };
        let brainid_sid = callback.session.sid.clone().or_else(|| {
            callback
                .session
                .claims
                .get("sid")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });
        if callback.session.id_token.trim().is_empty() {
            return Err(AuthFlowError::MissingIdToken);
        }
        session
            .insert(SESSION_IDENTITY_KEY, &identity)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .insert(SESSION_ID_TOKEN_KEY, &callback.session.id_token)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let session_tokens = SessionTokens {
            access_token: callback.session.access_token,
            refresh_token: callback.session.refresh_token,
        };
        session
            .insert(SESSION_TOKENS_KEY, &session_tokens)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .insert(
                SESSION_POST_LOGOUT_REDIRECT_URI_KEY,
                self.sdk(audience).config().post_logout_redirect_uri.clone(),
            )
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .cycle_id()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        self.link_logout_session(session, brainid_sid.as_deref(), &identity.subject)
            .await?;

        Ok(identity)
    }

    async fn link_logout_session(
        &self,
        session: &Session,
        brainid_sid: Option<&str>,
        subject: &str,
    ) -> Result<(), AuthFlowError> {
        let (Some(links), Some(brainid_sid)) = (&self.logout_session_links, brainid_sid) else {
            return Ok(());
        };
        session
            .save()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let Some(session_id) = session.id() else {
            return Err(AuthFlowError::Session(
                "the rotated session has no identifier".to_string(),
            ));
        };
        links
            .link_session(&session_id.to_string(), brainid_sid, subject)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))
    }

    /// Read the identity stored in the server-side session.
    pub async fn identity(session: &Session) -> Result<Option<SessionIdentity>, AuthFlowError> {
        let identity = session
            .get::<SessionIdentity>(SESSION_IDENTITY_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        if identity.is_none() {
            return Ok(None);
        }
        let id_token = session
            .get::<String>(SESSION_ID_TOKEN_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        Ok(if id_token.is_some() { identity } else { None })
    }

    async fn session_tokens(session: &Session) -> Result<Option<SessionTokens>, AuthFlowError> {
        session
            .get::<SessionTokens>(SESSION_TOKENS_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))
    }

    async fn discard_session(session: &Session) -> Result<(), AuthFlowError> {
        session
            .flush()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))
    }

    async fn is_access_token_active(&self, access_token: &str) -> Result<bool, AuthFlowError> {
        let introspection = self
            .user_sdk
            .introspect_token(access_token)
            .await
            .map_err(|error| AuthFlowError::TokenIntrospection(error.to_string()))?;
        Ok(introspection.get("active").and_then(Value::as_bool) == Some(true))
    }

    async fn refresh_session_tokens(
        &self,
        refresh_token: &str,
    ) -> Result<Option<SessionTokens>, AuthFlowError> {
        let config = self.user_sdk.config();
        let response = self
            .http_client
            .post(config.token_endpoint())
            .basic_auth(&config.client_id, Some(&config.client_secret))
            .header(reqwest::header::ACCEPT, "application/json")
            .form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ])
            .send()
            .await
            .map_err(|error| AuthFlowError::TokenRefresh(error.to_string()))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|error| AuthFlowError::TokenRefresh(error.to_string()))?;
        let body: Value = serde_json::from_str(&text).map_err(|_| {
            AuthFlowError::TokenRefresh("token endpoint returned invalid JSON".to_string())
        })?;
        if !status.is_success() {
            if status == reqwest::StatusCode::BAD_REQUEST
                && body.get("error").and_then(Value::as_str) == Some("invalid_grant")
            {
                return Ok(None);
            }
            return Err(AuthFlowError::TokenRefresh(format!(
                "token endpoint returned HTTP {}",
                status.as_u16()
            )));
        }
        let access_token = body
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                AuthFlowError::TokenRefresh("token response has no access token".to_string())
            })?
            .to_string();
        let refresh_token = body
            .get("refresh_token")
            .and_then(Value::as_str)
            .filter(|token| !token.is_empty())
            .map(str::to_owned)
            .or_else(|| Some(refresh_token.to_owned()));
        Ok(Some(SessionTokens {
            access_token,
            refresh_token,
        }))
    }

    /// Revalidate the session with BrainID, refreshing its tokens or clearing the session.
    pub async fn revalidate_session(
        &self,
        session: &Session,
    ) -> Result<Option<SessionIdentity>, AuthFlowError> {
        let Some(identity) = Self::identity(session).await? else {
            return Ok(None);
        };
        let Some(tokens) = Self::session_tokens(session).await? else {
            Self::discard_session(session).await?;
            return Ok(None);
        };
        let original_access_token = tokens.access_token.clone();
        if self.is_access_token_active(&original_access_token).await? {
            return Ok(Some(identity));
        }

        let _validation_guard = self.session_validation_lock.lock().await;
        session
            .load()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let Some(identity) = Self::identity(session).await? else {
            return Ok(None);
        };
        let Some(tokens) = Self::session_tokens(session).await? else {
            Self::discard_session(session).await?;
            return Ok(None);
        };
        if tokens.access_token != original_access_token
            && self.is_access_token_active(&tokens.access_token).await?
        {
            return Ok(Some(identity));
        }
        let Some(refresh_token) = tokens.refresh_token.as_deref() else {
            Self::discard_session(session).await?;
            return Ok(None);
        };
        let Some(tokens) = self.refresh_session_tokens(refresh_token).await? else {
            Self::discard_session(session).await?;
            return Ok(None);
        };
        session
            .insert(SESSION_TOKENS_KEY, &tokens)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .save()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        Ok(Some(identity))
    }

    /// Revoke the server-side session and return the BrainID end-session URL.
    pub async fn logout(
        &self,
        session: &Session,
        request_host: Option<&str>,
    ) -> Result<String, AuthFlowError> {
        let _validation_guard = self.session_validation_lock.lock().await;
        let id_token_hint = session
            .get::<String>(SESSION_ID_TOKEN_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?
            .ok_or(AuthFlowError::MissingLogoutToken)?;
        let stored_post_logout_redirect_uri = session
            .get::<String>(SESSION_POST_LOGOUT_REDIRECT_URI_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let identity = session
            .get::<SessionIdentity>(SESSION_IDENTITY_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let sdk = self.select_logout_sdk(
            stored_post_logout_redirect_uri.as_deref(),
            request_host,
            identity.and_then(|identity| identity.user_type),
        );
        let logout_url = sdk.logout_redirect_url(Some(&id_token_hint));
        session
            .flush()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        Ok(logout_url)
    }

    fn select_logout_sdk(
        &self,
        stored_redirect_uri: Option<&str>,
        request_host: Option<&str>,
        user_type: Option<UserType>,
    ) -> &Arc<BrainIDAuth> {
        let user_redirect_uri = self.user_sdk.config().post_logout_redirect_uri.as_str();
        let admin_redirect_uri = self.admin_sdk.config().post_logout_redirect_uri.as_str();
        if let Some(stored) = stored_redirect_uri {
            if stored == user_redirect_uri {
                return &self.user_sdk;
            }
            if stored == admin_redirect_uri {
                return &self.admin_sdk;
            }
        }
        if let Some(host) = request_host {
            if request_host_matches_redirect_uri(host, user_redirect_uri) {
                return &self.user_sdk;
            }
            if request_host_matches_redirect_uri(host, admin_redirect_uri) {
                return &self.admin_sdk;
            }
        }
        if user_type == Some(UserType::Admin) {
            &self.admin_sdk
        } else {
            &self.user_sdk
        }
    }

    /// Verify a BrainID logout notification JWT with the official SDK.
    pub async fn verify_logout_notification(
        &self,
        token: &str,
    ) -> Result<LogoutNotification, AuthFlowError> {
        let outcome = self
            .user_sdk
            .process_logout_token(token, None)
            .await
            .map_err(|error| match error {
                BrainIDError::ServerError(message) => {
                    AuthFlowError::LogoutNotificationKeys(message)
                }
                BrainIDError::StorageError(message) => AuthFlowError::Session(message),
                other => AuthFlowError::InvalidLogoutNotification(other.public_reason()),
            })?;
        match outcome {
            LogoutTokenOutcome::Ok { .. } | LogoutTokenOutcome::Duplicate => {}
            LogoutTokenOutcome::TestChallenge { .. } => {
                return Err(AuthFlowError::InvalidLogoutNotification(
                    "logout test challenges are not accepted by this endpoint".to_string(),
                ));
            }
        }
        let claims = decode_logout_claims(token)?;
        if claims.jti.trim().is_empty()
            || claims.sid.trim().is_empty()
            || claims.sub.trim().is_empty()
        {
            return Err(AuthFlowError::InvalidLogoutNotification(
                "the logout notification has an empty identifier".to_string(),
            ));
        }
        let now = chrono::Utc::now().timestamp();
        if claims.iat > now + LOGOUT_NOTIFICATION_FUTURE_SKEW_SECS
            || claims.iat < now - LOGOUT_NOTIFICATION_MAX_AGE_SECS
        {
            return Err(AuthFlowError::InvalidLogoutNotification(
                "the logout notification is outside its validity window".to_string(),
            ));
        }
        Ok(LogoutNotification {
            jti: claims.jti,
            sid: claims.sid,
            subject: claims.sub,
        })
    }

    /// Verify a BrainID logout notification and revoke the linked Insight sessions.
    pub async fn accept_logout_notification(&self, token: &str) -> Result<u64, AuthFlowError> {
        let notification = self.verify_logout_notification(token).await?;
        let Some(links) = &self.logout_session_links else {
            return Err(AuthFlowError::Session(
                "logout session links are not configured".to_string(),
            ));
        };
        links
            .revoke_sessions(&notification.sid, &notification.jti, &notification.subject)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))
    }
}

fn build_sdk(
    settings: &OidcSettings,
    auth_base_url: &str,
    app_code: &str,
    redirect_uri: &str,
    post_logout_redirect_uri: &str,
    logout_jwks_uri: Option<&str>,
    auth_internal_base_url: Option<&str>,
) -> Result<Arc<BrainIDAuth>, AuthInitError> {
    let mut config = BrainIDConfig::new(
        auth_base_url,
        app_code,
        &settings.client_id,
        &settings.client_secret,
        redirect_uri,
        post_logout_redirect_uri,
    );
    config.scopes = vec!["openid".to_string()];
    for scope in &settings.scopes {
        let scope = scope.trim();
        if !scope.is_empty() && !config.scopes.iter().any(|existing| existing == scope) {
            config.scopes.push(scope.to_string());
        }
    }
    config.protocol = "oidc".to_string();
    if let Some(jwks_uri) = logout_jwks_uri {
        config.logout_jwks_uri = jwks_uri.to_string();
    }
    if let Some(internal_base_url) = auth_internal_base_url {
        config.auth_internal_base_url = internal_base_url.to_string();
    }
    BrainIDAuth::with_stores(
        config,
        Arc::new(DiscardSdkSessionStore),
        Arc::new(InMemoryPendingLoginStore::new()),
        Arc::new(InMemoryLogoutStore::new()),
    )
    .map(Arc::new)
    .map_err(|error| AuthInitError::SdkConfig(error.to_string()))
}

fn parse_brainid_issuer(issuer_url: &str) -> Result<(String, String), AuthInitError> {
    let url = reqwest::Url::parse(issuer_url.trim())
        .map_err(|error| AuthInitError::InvalidIssuer(error.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(AuthInitError::InvalidIssuer(
            "the issuer must be an http(s) URL".to_string(),
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(AuthInitError::InvalidIssuer(
            "the issuer must not contain a query or fragment".to_string(),
        ));
    }
    let segments: Vec<&str> = url
        .path_segments()
        .map(|segments| segments.filter(|segment| !segment.is_empty()).collect())
        .unwrap_or_default();
    let [connect, app_code] = segments.as_slice() else {
        return Err(AuthInitError::InvalidIssuer(
            "the issuer must end with /connect/{app_code}".to_string(),
        ));
    };
    if *connect != "connect" || app_code.is_empty() {
        return Err(AuthInitError::InvalidIssuer(
            "the issuer must end with /connect/{app_code}".to_string(),
        ));
    }
    let app_code = (*app_code).to_string();
    let mut base = url;
    base.set_path("");
    let auth_base_url = base.as_str().trim_end_matches('/').to_string();
    Ok((auth_base_url, app_code))
}

fn map_callback_error(error: BrainIDError) -> AuthFlowError {
    match error {
        BrainIDError::InvalidRequest(_) => AuthFlowError::ProviderError,
        BrainIDError::InvalidToken(message) => AuthFlowError::InvalidIdToken(message),
        BrainIDError::StorageError(message) => AuthFlowError::Session(message),
        BrainIDError::TokenExchangeError(message)
        | BrainIDError::ServerError(message)
        | BrainIDError::ConfigError(message)
        | BrainIDError::InvalidMessage(message) => AuthFlowError::TokenExchange(message),
        BrainIDError::OpenApiError(error) => AuthFlowError::TokenExchange(error.to_string()),
    }
}

/// Verified claims from a BrainID logout notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogoutNotification {
    /// Unique notification identifier used for idempotent delivery.
    pub jti: String,
    /// BrainID hashed central session identifier.
    pub sid: String,
    /// BrainID user identifier.
    pub subject: String,
}

#[derive(Debug, Deserialize)]
struct VerifiedLogoutClaims {
    iat: i64,
    jti: String,
    sid: String,
    sub: String,
}

fn decode_logout_claims(token: &str) -> Result<VerifiedLogoutClaims, AuthFlowError> {
    let invalid = |message: &str| AuthFlowError::InvalidLogoutNotification(message.to_string());
    let mut parts = token.split('.');
    let (Some(_header), Some(payload), Some(_signature), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid("the logout notification is not a JWS"));
    };
    let payload = URL_SAFE_NO_PAD
        .decode(payload.as_bytes())
        .map_err(|_| invalid("the logout notification payload is not base64url"))?;
    serde_json::from_slice(&payload)
        .map_err(|_| invalid("the logout notification claims are invalid"))
}

fn request_host_matches_redirect_uri(host: &str, redirect_uri: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(redirect_uri) else {
        return false;
    };
    let Ok(request_url) = reqwest::Url::parse(&format!("{}://{host}", url.scheme())) else {
        return false;
    };
    request_url.host_str() == url.host_str()
        && request_url.port_or_known_default() == url.port_or_known_default()
}

fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    let difference = left
        .iter()
        .zip(right)
        .fold(0_u8, |difference, (a, b)| difference | (a ^ b));
    difference == 0
}

#[cfg(test)]
impl AuthState {
    pub(crate) fn test_state() -> Self {
        Self::test_state_for(
            "https://brainid.test",
            None,
            None,
            "https://insight.test/",
            "https://insight.test/",
        )
    }

    pub(crate) fn test_state_with_endpoints(
        introspection_endpoint: &str,
        _token_endpoint: &str,
    ) -> Self {
        let base = test_origin(introspection_endpoint);
        Self::test_state_for(
            "https://brainid.test",
            Some(&base),
            None,
            "https://insight.test/",
            "https://insight.test/",
        )
    }

    pub(crate) fn test_state_with_jwks(
        introspection_endpoint: &str,
        _token_endpoint: &str,
        jwks_uri: &str,
    ) -> Self {
        let base = test_origin(introspection_endpoint);
        Self::test_state_for(
            "https://brainid.test",
            Some(&base),
            Some(jwks_uri),
            "https://insight.test/",
            "https://insight.test/",
        )
    }

    pub(crate) fn test_state_with_post_logout_uris(
        user_post_logout_uri: &str,
        admin_post_logout_uri: &str,
    ) -> Self {
        Self::test_state_for(
            "https://brainid.test",
            None,
            None,
            user_post_logout_uri,
            admin_post_logout_uri,
        )
    }

    fn test_state_for(
        base: &str,
        auth_internal_base_url: Option<&str>,
        logout_jwks_uri: Option<&str>,
        user_post_logout_uri: &str,
        admin_post_logout_uri: &str,
    ) -> Self {
        let settings = OidcSettings {
            issuer_url: format!("{base}/connect/insight"),
            client_id: "insight".to_string(),
            client_secret: "client-secret".to_string(),
            user_redirect_uri: "https://insight.test/apis/insight.tolim.cn/v1/auth/callback/user"
                .to_string(),
            admin_redirect_uri: "https://insight.test/apis/insight.tolim.cn/v1/auth/callback/admin"
                .to_string(),
            user_post_logout_redirect_uri: user_post_logout_uri.to_string(),
            admin_post_logout_redirect_uri: admin_post_logout_uri.to_string(),
            scopes: vec!["profile".to_string()],
        };
        let (auth_base_url, app_code) =
            parse_brainid_issuer(&settings.issuer_url).expect("test issuer parses");
        let user_sdk = build_sdk(
            &settings,
            &auth_base_url,
            &app_code,
            &settings.user_redirect_uri,
            &settings.user_post_logout_redirect_uri,
            logout_jwks_uri,
            auth_internal_base_url,
        )
        .expect("test user sdk builds");
        let admin_sdk = build_sdk(
            &settings,
            &auth_base_url,
            &app_code,
            &settings.admin_redirect_uri,
            &settings.admin_post_logout_redirect_uri,
            logout_jwks_uri,
            auth_internal_base_url,
        )
        .expect("test admin sdk builds");
        Self {
            user_sdk,
            admin_sdk,
            http_client: reqwest::Client::new(),
            session_validation_lock: Arc::new(tokio::sync::Mutex::new(())),
            logout_session_links: None,
        }
    }
}

#[cfg(test)]
fn test_origin(endpoint: &str) -> String {
    let mut url = reqwest::Url::parse(endpoint).expect("test endpoint is a valid URL");
    url.set_path("");
    url.as_str().trim_end_matches('/').to_string()
}

#[cfg(test)]
pub(crate) mod test_support {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use openidconnect::PrivateSigningKey;
    use openidconnect::core::{CoreJwsSigningAlgorithm, CoreRsaPrivateSigningKey};
    use openidconnect::{JsonWebKeyId, JsonWebKeySet};

    const TEST_RSA_PRIVATE_KEY_PEM: &str = "-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEA3dU8pByOXzS25v0rjx23o4EQtV3aeDYW741azrPNMi93pS4k\n04RD3uj3AoNxWwaWdyLIUif98hyNl5KfiPYoq9Oa9usMAvGTP5DZKpMlC462frP9\nqv1oQv/AlQClDfznAB1eDSntTLDErGwtY0iGFyrBsJ6xE804ZsZIPSqxEEeJg2fe\np3QVa1XpgLgbTyIGFzmugGb/IzgyjahyFo2p6JXMi4716lKWiXwa9+6Pea8nAEAN\nfB4zcMiXd/mu2AsOJQ/paagBUQeVZlzdms7T2MVWFmTcnkZ9KcZ92HOe9O2b5LNc\nolzEPhPBp1jR0+lonWQp3kuz6pCfE4LGMCrkBwIDAQABAoIBAG5GaZ3fgDr91oqf\ngj7j8/041NiELm2h3eb56xFkOnZfOGgJt07aqm6uetRqCTjJ3pSc2t5UeR4ZaZ3W\nyq3oSLGaQKfMkq0H8D4iQIK0oS7MpBX6XfjZfjIIN3Ea3/JDLYZWEwISPJ/qI+re\n3/VCAT6VB7JIQRjp5MbafODDT0Aakq7tOcTy1Zayz/CbXKzMKNjwwp4FqmhBfr6c\nO93CmO/C+g6WXoqjitIqLbAd4Ud99qTuchU+C3oJFCsJQHgQ3KddTklbU2GjzbTx\n4tPTguGytaIBFpKNolmotbd6oJBREZTc36G45LEHPIJGXZX/1zO9nTLlkdIn16VA\nPRNbI6kCgYEA+OizaYkINnTzXwwnGBmbDkF7q2otOUPsDTMnbGRXVXxowV0psyAJ\nUV1cEnNi+3dmxDciNuddCQrYi7ONUXcIxINuhijBt2NCjA+tBsWvj0AJ1AcXnuFs\nVLiY1YxJZNao4N7sfmFO6OG/xaPZrmrQPWp1SFueUCZSs+vv7CHL670CgYEA5CcR\n5bJNBFR+ssE7nIueayvX7j3hww9NOPE3mlWyzNE6bU4nTQtpQ347RQdNg5NF/Pj+\nWg+ELOd6NV2duUAG7Qp2QkTe7ZV8T0JuvyzEAGulwUc4XcLam0wu6WXpjosKEp0/\nnY5U6XNKCD6Ij5oesvY7nvFdSg7Uujsl/KhFyRMCgYEAxFF1QGXOTnVLhsnlA8Me\nYs4PJpHl/WavBXI1Q+6YW1p2nRxHyXoZH02NUxgjF8eDDHuXxsoQvRMK3JTPf1Nt\nXOF1COeYcnYdhK7Qf6jn4QpXNh4p6SxO7ztxf+zX7mrIZCQvTzacsF1tjgq/pCum\n9unCe0GXyguP60zJvOqjFdkCgYAGYnmDvgudtWeeRP4QEXAre5ydVCn/NWxpzYZK\n0V8hkDFcYbWD2G/nrZ6m/d9TcUmiHK2xg4GlaAzpdWc2ie4nsAVDMX4zk91Ysnk6\n7FvHzztiP0X6ibtoYSdm7K0uigGMJ85h8Fu79Lf7pxRXQG7ffziH6CU+L1AQrhsQ\nCP169QKBgBdc+qV4f4V147lZFpVWz/xiw3H14ptigaulhbKI+fQ5oPJ21mPAfKzT\nQwQRPUxTb+zKe6KSjn4g6ma5cqm8UkV9u4lXR49jxuGVJihGWRhFBdIxguWAWEI+\nBGVkcu/1bvH72Ki+CY7pAwgnFu0XfpcQKEZ7c0mjYJ3AT320mUrS\n-----END RSA PRIVATE KEY-----\n";

    pub(crate) const TEST_KID: &str = "brainid-logout-test-key";

    pub(crate) fn signing_key() -> CoreRsaPrivateSigningKey {
        CoreRsaPrivateSigningKey::from_pem(
            TEST_RSA_PRIVATE_KEY_PEM,
            Some(JsonWebKeyId::new(TEST_KID.to_string())),
        )
        .expect("test RSA signing key is valid")
    }

    pub(crate) fn jwks_json(key: &CoreRsaPrivateSigningKey) -> serde_json::Value {
        serde_json::to_value(JsonWebKeySet::new(vec![key.as_verification_key()]))
            .expect("test JWKS serializes")
    }

    pub(crate) fn sign_logout_token(
        key: &CoreRsaPrivateSigningKey,
        claims: &serde_json::Value,
    ) -> String {
        let header = serde_json::json!({"alg": "RS256", "typ": "logout+jwt", "kid": TEST_KID});
        sign_jwt(key, &header, claims)
    }

    pub(crate) fn sign_jwt(
        key: &CoreRsaPrivateSigningKey,
        header: &serde_json::Value,
        claims: &serde_json::Value,
    ) -> String {
        let header_part =
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(header).expect("header encodes"));
        let payload_part =
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(claims).expect("claims encode"));
        let signing_input = format!("{header_part}.{payload_part}");
        let signature = key
            .sign(
                &CoreJwsSigningAlgorithm::RsaSsaPkcs1V15Sha256,
                signing_input.as_bytes(),
            )
            .expect("test signing succeeds");
        format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(signature))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use insight_domain::ports::RepositoryError;
    use serde_json::json;
    use tower_sessions::MemoryStore;
    use wiremock::matchers::{body_string_contains, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    fn auth_for(server: &MockServer) -> AuthState {
        AuthState::test_state_with_endpoints(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
        )
    }

    fn introspection_mock(token: &str, active: bool) -> Mock {
        Mock::given(method("POST"))
            .and(path("/connect/insight/introspect"))
            .and(body_string_contains(token))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"active": active})))
    }

    fn refresh_mock(refresh_token: &str, status: u16, body: serde_json::Value) -> Mock {
        Mock::given(method("POST"))
            .and(path("/connect/insight/token"))
            .and(body_string_contains(refresh_token))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
    }

    async fn insert_test_session(
        session: &Session,
        access_token: &str,
        refresh_token: Option<&str>,
    ) {
        session
            .insert(
                SESSION_IDENTITY_KEY,
                SessionIdentity {
                    subject: "subject-1".to_string(),
                    username: Some("tester".to_string()),
                    user_type: Some(UserType::Admin),
                },
            )
            .await
            .expect("test session stores identity");
        session
            .insert(SESSION_ID_TOKEN_KEY, "test-id-token".to_string())
            .await
            .expect("test session stores logout token hint");
        session
            .insert(
                SESSION_TOKENS_KEY,
                &SessionTokens {
                    access_token: access_token.to_string(),
                    refresh_token: refresh_token.map(str::to_owned),
                },
            )
            .await
            .expect("test session stores BrainID tokens");
    }

    async fn session_with_tokens(access_token: &str, refresh_token: Option<&str>) -> Session {
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        insert_test_session(&session, access_token, refresh_token).await;
        session.save().await.expect("test session is saved");
        session
    }

    #[test]
    fn parses_known_user_types_and_grants_nothing_for_unknown_claims() {
        assert_eq!(UserType::from_claim("user"), Some(UserType::User));
        assert_eq!(UserType::from_claim("admin"), Some(UserType::Admin));
        assert_eq!(UserType::from_claim("ADMIN"), None);
        assert_eq!(UserType::from_claim(""), None);
    }

    #[test]
    fn parses_known_audiences_only() {
        assert_eq!(Audience::parse("user"), Some(Audience::User));
        assert_eq!(Audience::parse("admin"), Some(Audience::Admin));
        assert_eq!(Audience::parse("other"), None);
    }

    #[test]
    fn compares_state_without_early_exit() {
        assert!(constant_time_eq("same-state", "same-state"));
        assert!(!constant_time_eq("same-state", "other-state"));
        assert!(!constant_time_eq("short", "longer"));
    }

    #[tokio::test]
    async fn revalidation_keeps_identity_when_brainid_reports_access_token_active() {
        let server = MockServer::start().await;
        introspection_mock("active-access-token", true)
            .expect(1)
            .mount(&server)
            .await;
        let session = session_with_tokens("active-access-token", Some("refresh-token")).await;

        let identity = auth_for(&server)
            .revalidate_session(&session)
            .await
            .expect("revalidation succeeds")
            .expect("active token is authenticated");

        assert_eq!(identity.subject, "subject-1");
        assert_eq!(identity.user_type, Some(UserType::Admin));
        let tokens = session
            .get::<SessionTokens>(SESSION_TOKENS_KEY)
            .await
            .expect("test session is readable")
            .expect("tokens remain in the session");
        assert_eq!(tokens.access_token, "active-access-token");
        server.verify().await;
    }

    #[tokio::test]
    async fn revalidation_flushes_the_session_when_brainid_rejects_refresh() {
        let server = MockServer::start().await;
        introspection_mock("expired-access-token", false)
            .expect(1)
            .mount(&server)
            .await;
        refresh_mock(
            "revoked-refresh-token",
            400,
            json!({"error": "invalid_grant"}),
        )
        .expect(1)
        .mount(&server)
        .await;
        let session =
            session_with_tokens("expired-access-token", Some("revoked-refresh-token")).await;

        let identity = auth_for(&server)
            .revalidate_session(&session)
            .await
            .expect("a rejected refresh is a completed revalidation");

        assert!(identity.is_none());
        assert!(session.id().is_none());
        assert!(session.is_empty().await);
        server.verify().await;
    }

    #[tokio::test]
    async fn revalidation_rotates_tokens_when_brainid_reports_access_token_inactive() {
        let server = MockServer::start().await;
        introspection_mock("expired-access-token", false)
            .expect(1)
            .mount(&server)
            .await;
        refresh_mock(
            "refresh-token-from-login",
            200,
            json!({
                "access_token": "refreshed-access-token",
                "token_type": "Bearer",
                "expires_in": 600,
                "refresh_token": "rotated-refresh-token"
            }),
        )
        .expect(1)
        .mount(&server)
        .await;
        introspection_mock("refreshed-access-token", true)
            .expect(1)
            .mount(&server)
            .await;
        let auth = auth_for(&server);
        let session =
            session_with_tokens("expired-access-token", Some("refresh-token-from-login")).await;

        auth.revalidate_session(&session)
            .await
            .expect("refreshing succeeds")
            .expect("the refreshed session is authenticated");
        let tokens = session
            .get::<SessionTokens>(SESSION_TOKENS_KEY)
            .await
            .expect("test session is readable")
            .expect("tokens remain in the session");
        assert_eq!(tokens.access_token, "refreshed-access-token");
        assert_eq!(
            tokens.refresh_token.as_deref(),
            Some("rotated-refresh-token")
        );

        auth.revalidate_session(&session)
            .await
            .expect("the refreshed token is checked")
            .expect("the refreshed token is active");
        server.verify().await;
    }

    #[tokio::test]
    async fn revalidation_keeps_the_session_when_brainid_is_unavailable() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/introspect"))
            .respond_with(ResponseTemplate::new(500))
            .expect(1)
            .mount(&server)
            .await;
        let session = session_with_tokens("active-access-token", Some("refresh-token")).await;

        let error = auth_for(&server)
            .revalidate_session(&session)
            .await
            .expect_err("provider failure is not a logout");

        assert!(matches!(error, AuthFlowError::TokenIntrospection(_)));
        assert!(session.id().is_some());
        assert!(
            session
                .get::<SessionIdentity>(SESSION_IDENTITY_KEY)
                .await
                .unwrap()
                .is_some()
        );
        let tokens = session
            .get::<SessionTokens>(SESSION_TOKENS_KEY)
            .await
            .unwrap()
            .expect("tokens remain after a transient failure");
        assert_eq!(tokens.access_token, "active-access-token");
        server.verify().await;
    }

    #[tokio::test]
    async fn revalidation_flushes_sessions_created_before_tokens_were_stored() {
        let server = MockServer::start().await;
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        session
            .insert(
                SESSION_IDENTITY_KEY,
                SessionIdentity {
                    subject: "subject-1".to_string(),
                    username: Some("tester".to_string()),
                    user_type: Some(UserType::Admin),
                },
            )
            .await
            .unwrap();
        session
            .insert(SESSION_ID_TOKEN_KEY, "test-id-token".to_string())
            .await
            .unwrap();
        session.save().await.unwrap();

        let identity = auth_for(&server)
            .revalidate_session(&session)
            .await
            .expect("a missing access token is a completed revalidation");

        assert!(identity.is_none());
        assert!(session.id().is_none());
    }

    #[tokio::test]
    async fn concurrent_revalidations_refresh_the_rotating_token_only_once() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/introspect"))
            .and(body_string_contains("expired-access-token"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({"active": false}))
                    .set_delay(Duration::from_millis(50)),
            )
            .expect(2)
            .mount(&server)
            .await;
        refresh_mock(
            "refresh-token-from-login",
            200,
            json!({
                "access_token": "refreshed-access-token",
                "token_type": "Bearer",
                "expires_in": 600,
                "refresh_token": "rotated-refresh-token"
            }),
        )
        .expect(1)
        .mount(&server)
        .await;
        introspection_mock("refreshed-access-token", true)
            .expect(1)
            .mount(&server)
            .await;
        let auth = auth_for(&server);
        let store = Arc::new(MemoryStore::default());
        let first = Session::new(None, store.clone(), None);
        insert_test_session(
            &first,
            "expired-access-token",
            Some("refresh-token-from-login"),
        )
        .await;
        first.save().await.expect("test session is saved");
        let second = Session::new(first.id(), store, None);

        let (first_result, second_result) = tokio::join!(
            auth.revalidate_session(&first),
            auth.revalidate_session(&second),
        );

        assert!(first_result.expect("first revalidation succeeds").is_some());
        assert!(
            second_result
                .expect("second revalidation succeeds")
                .is_some()
        );
        server.verify().await;
    }

    fn logout_redirect_uri(logout_url: &str) -> Option<String> {
        openidconnect::url::Url::parse(logout_url)
            .expect("logout URL is valid")
            .query_pairs()
            .find(|(name, _)| name == "post_logout_redirect_uri")
            .map(|(_, value)| value.into_owned())
    }

    fn auth_with_distinct_post_logout_uris() -> AuthState {
        AuthState::test_state_with_post_logout_uris(
            "https://visual.insight.test/",
            "https://mgt.insight.test/",
        )
    }

    #[tokio::test]
    async fn logout_replaces_a_stored_redirect_uri_that_no_longer_matches_settings() {
        let auth = auth_with_distinct_post_logout_uris();
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        insert_test_session(&session, "access-token", Some("refresh-token")).await;
        session
            .insert(
                SESSION_POST_LOGOUT_REDIRECT_URI_KEY,
                "http://mgt.localhost:18080/",
            )
            .await
            .expect("stale redirect URI is stored");
        session.save().await.expect("test session is saved");

        let logout_url = auth
            .logout(&session, None)
            .await
            .expect("logout URL is built");

        assert_eq!(
            logout_redirect_uri(&logout_url).as_deref(),
            Some("https://mgt.insight.test/")
        );
    }

    #[tokio::test]
    async fn logout_uses_the_request_host_to_choose_the_current_redirect_uri() {
        let auth = auth_with_distinct_post_logout_uris();
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        insert_test_session(&session, "access-token", Some("refresh-token")).await;
        session
            .insert(
                SESSION_POST_LOGOUT_REDIRECT_URI_KEY,
                "http://visual.localhost:18080/",
            )
            .await
            .expect("stale redirect URI is stored");
        session.save().await.expect("test session is saved");

        let logout_url = auth
            .logout(&session, Some("visual.insight.test"))
            .await
            .expect("logout URL is built");

        assert_eq!(
            logout_redirect_uri(&logout_url).as_deref(),
            Some("https://visual.insight.test/")
        );
    }

    #[tokio::test]
    async fn logout_keeps_a_stored_redirect_uri_that_still_matches_settings() {
        let auth = auth_with_distinct_post_logout_uris();
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        insert_test_session(&session, "access-token", Some("refresh-token")).await;
        session
            .insert(
                SESSION_POST_LOGOUT_REDIRECT_URI_KEY,
                "https://visual.insight.test/",
            )
            .await
            .expect("current redirect URI is stored");
        session.save().await.expect("test session is saved");

        let logout_url = auth
            .logout(&session, None)
            .await
            .expect("logout URL is built");

        assert_eq!(
            logout_redirect_uri(&logout_url).as_deref(),
            Some("https://visual.insight.test/")
        );
    }

    fn logout_notification_claims(iat: i64) -> serde_json::Value {
        json!({
            "iss": "https://brainid.test/connect/insight",
            "aud": ["brainid-app-1", "insight"],
            "iat": iat,
            "jti": "notification-1",
            "event": "logout",
            "sub": "subject-1",
            "sid": "brainid-session-hash",
            "events": { BACKCHANNEL_LOGOUT_EVENT: {} }
        })
    }

    async fn auth_with_logout_jwks(server: &MockServer) -> AuthState {
        Mock::given(method("GET"))
            .and(path("/oauth2/jwks"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(test_support::jwks_json(&test_support::signing_key())),
            )
            .mount(server)
            .await;
        AuthState::test_state_with_jwks(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
            &format!("{}/oauth2/jwks", server.uri()),
        )
    }

    #[derive(Default)]
    struct RecordingLogoutRepository {
        links: Mutex<Vec<(String, String, String)>>,
        revocations: Mutex<Vec<(String, String, String)>>,
    }

    #[async_trait::async_trait]
    impl BrainIdSessionLinkRepository for RecordingLogoutRepository {
        async fn link_session(
            &self,
            insight_session_id: &str,
            brainid_sid: &str,
            subject: &str,
        ) -> Result<(), RepositoryError> {
            let mut links = self.links.lock().unwrap();
            links.push((
                insight_session_id.to_string(),
                brainid_sid.to_string(),
                subject.to_string(),
            ));
            Ok(())
        }

        async fn revoke_sessions(
            &self,
            brainid_sid: &str,
            notification_id: &str,
            subject: &str,
        ) -> Result<u64, RepositoryError> {
            let mut revocations = self.revocations.lock().unwrap();
            revocations.push((
                brainid_sid.to_string(),
                notification_id.to_string(),
                subject.to_string(),
            ));
            Ok(1)
        }
    }

    #[test]
    fn brainid_issuer_must_be_an_application_connect_url() {
        assert_eq!(
            parse_brainid_issuer("http://sso.localhost:8080/connect/insight-admin")
                .expect("connect issuer parses"),
            (
                "http://sso.localhost:8080".to_string(),
                "insight-admin".to_string()
            )
        );
        assert!(
            parse_brainid_issuer(
                "https://brainid.example.com/apis/brainid.tolim.cn/v1/authorize/insight/oidc"
            )
            .is_err()
        );
    }

    #[test]
    fn sdk_session_claims_capture_the_brainid_session_identifier() {
        let session: SdkSession = serde_json::from_value(json!({
            "session_id": "session-1",
            "subject": "subject-1",
            "sid": "sid-1",
            "id_token": "id-token",
            "access_token": "access-token",
            "refresh_token": null,
            "claims": {"user_type": "admin", "sid": "sid-1"},
            "created_at": 1,
            "last_accessed_at": 1,
            "expires_at": 2
        }))
        .expect("SDK session deserializes");
        assert_eq!(session.sid.as_deref(), Some("sid-1"));
        assert_eq!(
            session.claims.get("user_type").and_then(Value::as_str),
            Some("admin")
        );
    }

    #[tokio::test]
    async fn logout_notification_verifies_a_signed_token() {
        let server = MockServer::start().await;
        let auth = auth_with_logout_jwks(&server).await;
        let token = test_support::sign_logout_token(
            &test_support::signing_key(),
            &logout_notification_claims(chrono::Utc::now().timestamp()),
        );

        let notification = auth
            .verify_logout_notification(&token)
            .await
            .expect("signed notification is accepted");

        assert_eq!(notification.jti, "notification-1");
        assert_eq!(notification.sid, "brainid-session-hash");
        assert_eq!(notification.subject, "subject-1");
        server.verify().await;
    }

    #[tokio::test]
    async fn logout_notification_rejects_tampered_or_untrusted_tokens() {
        let server = MockServer::start().await;
        let auth = auth_with_logout_jwks(&server).await;
        let key = test_support::signing_key();
        let now = chrono::Utc::now().timestamp();

        let token = test_support::sign_logout_token(&key, &logout_notification_claims(now));
        let mut parts: Vec<&str> = token.split('.').collect();
        let payload = URL_SAFE_NO_PAD
            .decode(parts[1].as_bytes())
            .expect("payload decodes");
        let tampered_payload = String::from_utf8(payload)
            .expect("payload is text")
            .replace("brainid-session-hash", "another-session-hash");
        parts[1] = Box::leak(URL_SAFE_NO_PAD.encode(tampered_payload).into_boxed_str());
        let tampered = parts.join(".");
        assert!(matches!(
            auth.verify_logout_notification(&tampered).await,
            Err(AuthFlowError::InvalidLogoutNotification(_))
        ));

        let mut wrong_issuer = logout_notification_claims(now);
        wrong_issuer["iss"] = json!("https://attacker.test");
        assert!(matches!(
            auth.verify_logout_notification(&test_support::sign_logout_token(&key, &wrong_issuer))
                .await,
            Err(AuthFlowError::InvalidLogoutNotification(_))
        ));

        let mut wrong_audience = logout_notification_claims(now);
        wrong_audience["aud"] = json!(["another-client"]);
        assert!(matches!(
            auth.verify_logout_notification(&test_support::sign_logout_token(
                &key,
                &wrong_audience
            ))
            .await,
            Err(AuthFlowError::InvalidLogoutNotification(_))
        ));

        let mut missing_event = logout_notification_claims(now);
        missing_event
            .as_object_mut()
            .expect("claims are an object")
            .remove("events");
        assert!(matches!(
            auth.verify_logout_notification(&test_support::sign_logout_token(&key, &missing_event))
                .await,
            Err(AuthFlowError::InvalidLogoutNotification(_))
        ));

        let stale = logout_notification_claims(now - LOGOUT_NOTIFICATION_MAX_AGE_SECS - 1);
        assert!(matches!(
            auth.verify_logout_notification(&test_support::sign_logout_token(&key, &stale))
                .await,
            Err(AuthFlowError::InvalidLogoutNotification(_))
        ));
    }

    #[tokio::test]
    async fn logout_notification_revokes_sessions_for_the_verified_brainid_session() {
        let server = MockServer::start().await;
        let repository = Arc::new(RecordingLogoutRepository::default());
        let auth = auth_with_logout_jwks(&server)
            .await
            .with_logout_session_links(repository.clone());
        let token = test_support::sign_logout_token(
            &test_support::signing_key(),
            &logout_notification_claims(chrono::Utc::now().timestamp()),
        );

        let revoked = auth
            .accept_logout_notification(&token)
            .await
            .expect("notification is accepted");

        assert_eq!(revoked, 1);
        assert_eq!(
            *repository.revocations.lock().unwrap(),
            vec![(
                "brainid-session-hash".to_string(),
                "notification-1".to_string(),
                "subject-1".to_string(),
            )]
        );
        assert!(repository.links.lock().unwrap().is_empty());
        server.verify().await;
    }

    #[tokio::test]
    async fn login_links_the_rotated_insight_session_to_the_brainid_session() {
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        session.insert("pending", 1).await.expect("value stored");
        session.save().await.expect("session saved");
        session.cycle_id().await.expect("session id rotated");
        let repository = Arc::new(RecordingLogoutRepository::default());
        let auth = AuthState::test_state().with_logout_session_links(repository.clone());

        auth.link_logout_session(&session, Some("brainid-session-hash"), "subject-1")
            .await
            .expect("link succeeds");

        let links = repository.links.lock().unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(
            links[0].0,
            session.id().expect("rotated session id").to_string()
        );
        assert_eq!(links[0].1, "brainid-session-hash");
        assert_eq!(links[0].2, "subject-1");
    }

    #[tokio::test]
    async fn login_callback_uses_the_official_sdk_and_verifies_the_id_token() {
        use wiremock::matchers::{body_string_contains, method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        let server = MockServer::start().await;
        let repository = Arc::new(RecordingLogoutRepository::default());
        let auth = AuthState::test_state_with_endpoints(
            &format!("{}/connect/insight/introspect", server.uri()),
            &format!("{}/connect/insight/token", server.uri()),
        )
        .with_logout_session_links(repository.clone());
        let session = Session::new(None, Arc::new(MemoryStore::default()), None);
        let login_url = auth
            .begin_login(&session, Audience::Admin)
            .await
            .expect("login starts");
        session.save().await.expect("session saved");
        let parsed = reqwest::Url::parse(&login_url).expect("login URL parses");
        assert_eq!(parsed.path(), "/connect/insight/authorize");
        let query: std::collections::HashMap<_, _> = parsed.query_pairs().collect();
        assert_eq!(
            query.get("redirect_uri").map(|value| value.as_ref()),
            Some("https://insight.test/apis/insight.tolim.cn/v1/auth/callback/admin")
        );
        let state = query.get("state").expect("state present").to_string();
        let nonce = query.get("nonce").expect("nonce present").to_string();
        let now = chrono::Utc::now().timestamp();
        let id_token = test_support::sign_jwt(
            &test_support::signing_key(),
            &json!({
                "alg": "RS256",
                "typ": "JWT",
                "kid": test_support::TEST_KID
            }),
            &json!({
                "iss": "https://brainid.test/connect/insight",
                "aud": "insight",
                "sub": "subject-1",
                "exp": now + 600,
                "iat": now,
                "nonce": nonce,
                "user_type": "admin",
                "preferred_username": "tester",
                "sid": "brainid-session-hash"
            }),
        );
        Mock::given(method("GET"))
            .and(path("/connect/insight/jwks"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(test_support::jwks_json(&test_support::signing_key())),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/connect/insight/token"))
            .and(body_string_contains("code-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id_token": id_token,
                "access_token": "access-1",
                "refresh_token": "refresh-1",
                "token_type": "Bearer",
                "expires_in": 600
            })))
            .expect(1)
            .mount(&server)
            .await;

        let identity = auth
            .finish_login(
                &session,
                Audience::Admin,
                Some("code-1".to_string()),
                Some(state),
                false,
            )
            .await
            .expect("callback succeeds");

        assert_eq!(identity.subject, "subject-1");
        assert_eq!(identity.username.as_deref(), Some("tester"));
        assert_eq!(identity.user_type, Some(UserType::Admin));
        let tokens = session
            .get::<SessionTokens>(SESSION_TOKENS_KEY)
            .await
            .expect("session is readable")
            .expect("tokens were stored");
        assert_eq!(tokens.access_token, "access-1");
        assert_eq!(tokens.refresh_token.as_deref(), Some("refresh-1"));
        assert_eq!(
            session
                .get::<String>(SESSION_ID_TOKEN_KEY)
                .await
                .expect("session is readable")
                .as_deref(),
            Some(id_token.as_str())
        );
        {
            let links = repository.links.lock().unwrap();
            assert_eq!(links.len(), 1);
            assert_eq!(links[0].1, "brainid-session-hash");
            assert_eq!(links[0].2, "subject-1");
        }
        server.verify().await;
    }
}
