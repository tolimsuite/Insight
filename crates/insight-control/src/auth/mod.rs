//! BrainID OpenID Connect login and server-side session identity.

use openidconnect::core::{
    CoreAuthDisplay, CoreAuthPrompt, CoreErrorResponseType, CoreGenderClaim, CoreJsonWebKey,
    CoreJweContentEncryptionAlgorithm, CoreJwsSigningAlgorithm, CoreRevocableToken,
    CoreRevocationErrorResponse, CoreTokenIntrospectionResponse, CoreTokenType,
};
use openidconnect::{
    AccessTokenHash, AdditionalClaims, AuthorizationCode, Client, ClientId, ClientSecret,
    CsrfToken, EmptyExtraTokenFields, EndSessionUrl, EndpointMaybeSet, EndpointNotSet, EndpointSet,
    IdTokenClaims, IdTokenFields, IssuerUrl, Nonce, OAuth2TokenResponse, PkceCodeChallenge,
    PkceCodeVerifier, PostLogoutRedirectUrl, ProviderMetadataWithLogout, RedirectUrl, Scope,
    StandardErrorResponse, StandardTokenResponse, TokenResponse,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tower_sessions::Session;

use insight_shared::config::OidcSettings;

pub(crate) const SESSION_IDENTITY_KEY: &str = "insight.identity";
const PENDING_AUTHORIZATION_KEY: &str = "insight.pending_authorization";
pub(crate) const SESSION_ID_TOKEN_KEY: &str = "insight.id_token_hint";
pub(crate) const SESSION_POST_LOGOUT_REDIRECT_URI_KEY: &str = "insight.post_logout_redirect_uri";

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

/// The role granted by the validated `user_type` claim.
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
    /// Parsed role from the validated `user_type` claim.
    pub user_type: Option<UserType>,
}

#[derive(Serialize, Deserialize)]
struct PendingAuthorization {
    audience: Audience,
    state: String,
    nonce: String,
    pkce_verifier: String,
}

/// Additional validated ID token claims supplied by BrainID.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InsightClaims {
    /// The BrainID role claim: `user` or `admin`.
    #[serde(default)]
    pub user_type: Option<String>,
}

impl AdditionalClaims for InsightClaims {}

type InsightIdTokenFields = IdTokenFields<
    InsightClaims,
    EmptyExtraTokenFields,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJwsSigningAlgorithm,
>;
type InsightTokenResponse = StandardTokenResponse<InsightIdTokenFields, CoreTokenType>;
type InsightIdTokenClaims = IdTokenClaims<InsightClaims, CoreGenderClaim>;

type ConfiguredOidcClient = Client<
    InsightClaims,
    CoreAuthDisplay,
    CoreGenderClaim,
    CoreJweContentEncryptionAlgorithm,
    CoreJsonWebKey,
    CoreAuthPrompt,
    StandardErrorResponse<CoreErrorResponseType>,
    InsightTokenResponse,
    CoreTokenIntrospectionResponse,
    CoreRevocableToken,
    CoreRevocationErrorResponse,
    EndpointSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointNotSet,
    EndpointMaybeSet,
    EndpointMaybeSet,
>;

/// Shared OIDC clients and state used by the authentication handlers.
#[derive(Clone)]
pub struct AuthState {
    user_client: ConfiguredOidcClient,
    admin_client: ConfiguredOidcClient,
    http_client: openidconnect::reqwest::Client,
    scopes: Vec<Scope>,
    end_session_endpoint: EndSessionUrl,
    client_id: String,
    user_post_logout_redirect_uri: PostLogoutRedirectUrl,
    admin_post_logout_redirect_uri: PostLogoutRedirectUrl,
}

/// Errors returned while initializing the OIDC integration.
#[derive(Debug, Error)]
pub enum AuthInitError {
    /// The issuer URL is invalid.
    #[error("invalid OIDC issuer URL: {0}")]
    InvalidIssuer(String),
    /// A redirect URI is invalid.
    #[error("invalid redirect URI: {0}")]
    InvalidRedirectUri(String),
    /// The async HTTP client could not be built.
    #[error("failed to build OIDC HTTP client: {0}")]
    HttpClient(String),
    /// Provider discovery or JWKS retrieval failed.
    #[error("OIDC provider discovery failed: {0}")]
    Discovery(String),
    /// The provider does not expose RP-initiated logout.
    #[error("OIDC provider metadata has no end_session_endpoint")]
    MissingEndSessionEndpoint,
    /// A registered post-logout redirect URI is invalid.
    #[error("invalid post-logout redirect URI: {0}")]
    InvalidPostLogoutRedirectUri(String),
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
    /// Server-side session access failed.
    #[error("server-side session storage failed: {0}")]
    Session(String),
}

impl AuthState {
    /// Discover BrainID metadata and build the audience-specific OIDC clients from one app.
    pub async fn from_settings(settings: &OidcSettings) -> Result<Self, AuthInitError> {
        let http_client = openidconnect::reqwest::ClientBuilder::new()
            .redirect(openidconnect::reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| AuthInitError::HttpClient(error.to_string()))?;
        let metadata = Self::discover_metadata(&settings.issuer_url, &http_client).await?;
        let end_session_endpoint = metadata
            .additional_metadata()
            .end_session_endpoint
            .clone()
            .ok_or(AuthInitError::MissingEndSessionEndpoint)?;
        let user_post_logout_redirect_uri =
            Self::parse_post_logout_redirect_uri(&settings.user_post_logout_redirect_uri)?;
        let admin_post_logout_redirect_uri =
            Self::parse_post_logout_redirect_uri(&settings.admin_post_logout_redirect_uri)?;
        let user_client = Self::build_client(&metadata, settings, &settings.user_redirect_uri)?;
        let admin_client = Self::build_client(&metadata, settings, &settings.admin_redirect_uri)?;

        Ok(Self {
            user_client,
            admin_client,
            http_client,
            scopes: settings.scopes.iter().cloned().map(Scope::new).collect(),
            end_session_endpoint,
            client_id: settings.client_id.clone(),
            user_post_logout_redirect_uri,
            admin_post_logout_redirect_uri,
        })
    }

    async fn discover_metadata(
        issuer_url: &str,
        http_client: &openidconnect::reqwest::Client,
    ) -> Result<ProviderMetadataWithLogout, AuthInitError> {
        let issuer = IssuerUrl::new(issuer_url.to_string())
            .map_err(|error| AuthInitError::InvalidIssuer(error.to_string()))?;
        ProviderMetadataWithLogout::discover_async(issuer, http_client)
            .await
            .map_err(|error| AuthInitError::Discovery(error.to_string()))
    }

    fn build_client(
        metadata: &ProviderMetadataWithLogout,
        settings: &OidcSettings,
        redirect_uri: &str,
    ) -> Result<ConfiguredOidcClient, AuthInitError> {
        let redirect_uri = RedirectUrl::new(redirect_uri.to_string())
            .map_err(|error| AuthInitError::InvalidRedirectUri(error.to_string()))?;
        Ok(ConfiguredOidcClient::from_provider_metadata(
            metadata.clone(),
            ClientId::new(settings.client_id.clone()),
            Some(ClientSecret::new(settings.client_secret.clone())),
        )
        .set_redirect_uri(redirect_uri))
    }

    fn parse_post_logout_redirect_uri(value: &str) -> Result<PostLogoutRedirectUrl, AuthInitError> {
        PostLogoutRedirectUrl::new(value.to_string())
            .map_err(|error| AuthInitError::InvalidPostLogoutRedirectUri(error.to_string()))
    }

    fn client(&self, audience: Audience) -> &ConfiguredOidcClient {
        match audience {
            Audience::User => &self.user_client,
            Audience::Admin => &self.admin_client,
        }
    }

    /// Create a PKCE authorization request and store its one-time state in the session.
    pub async fn begin_login(
        &self,
        session: &Session,
        audience: Audience,
    ) -> Result<String, AuthFlowError> {
        let client = self.client(audience);
        let (pkce_challenge, pkce_verifier) = PkceCodeChallenge::new_random_sha256();
        let request = client.authorize_url(
            openidconnect::core::CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        );
        let request = self
            .scopes
            .iter()
            .fold(request, |request, scope| request.add_scope(scope.clone()))
            .set_pkce_challenge(pkce_challenge);
        let (authorization_url, state, nonce) = request.url();

        let pending = PendingAuthorization {
            audience,
            state: state.secret().to_owned(),
            nonce: nonce.secret().to_owned(),
            pkce_verifier: pkce_verifier.secret().to_owned(),
        };
        session
            .insert(PENDING_AUTHORIZATION_KEY, &pending)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;

        Ok(authorization_url.to_string())
    }

    /// Validate the callback and turn it into a server-side session identity.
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

        let client = self.client(audience);
        let token_response = client
            .exchange_code(AuthorizationCode::new(code))
            .map_err(|error| AuthFlowError::TokenExchange(error.to_string()))?
            .set_pkce_verifier(PkceCodeVerifier::new(pending.pkce_verifier))
            .request_async(&self.http_client)
            .await
            .map_err(|error| AuthFlowError::TokenExchange(error.to_string()))?;

        let id_token = token_response
            .id_token()
            .ok_or(AuthFlowError::MissingIdToken)?;
        let verifier = client.id_token_verifier();
        let claims: &InsightIdTokenClaims = id_token
            .claims(&verifier, &Nonce::new(pending.nonce))
            .map_err(|error| AuthFlowError::InvalidIdToken(error.to_string()))?;

        if let Some(expected_hash) = claims.access_token_hash() {
            let algorithm = id_token
                .signing_alg()
                .map_err(|error| AuthFlowError::InvalidIdToken(error.to_string()))?;
            let key = id_token
                .signing_key(&verifier)
                .map_err(|error| AuthFlowError::InvalidIdToken(error.to_string()))?;
            let actual_hash =
                AccessTokenHash::from_token(token_response.access_token(), algorithm, key)
                    .map_err(|error| AuthFlowError::InvalidIdToken(error.to_string()))?;
            if actual_hash != *expected_hash {
                return Err(AuthFlowError::AccessTokenMismatch);
            }
        }

        let user_type = claims
            .additional_claims()
            .user_type
            .as_deref()
            .and_then(UserType::from_claim);
        let identity = SessionIdentity {
            subject: claims.subject().as_str().to_owned(),
            username: claims
                .preferred_username()
                .map(|username| username.as_str().to_owned()),
            user_type,
        };
        session
            .insert(SESSION_IDENTITY_KEY, &identity)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .insert(SESSION_ID_TOKEN_KEY, &id_token.to_string())
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .insert(
                SESSION_POST_LOGOUT_REDIRECT_URI_KEY,
                self.post_logout_redirect_uri(audience).as_str().to_owned(),
            )
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        session
            .cycle_id()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;

        Ok(identity)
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

    /// Revoke the server-side session and return the BrainID end-session URL.
    pub async fn logout(&self, session: &Session) -> Result<String, AuthFlowError> {
        let id_token_hint = session
            .get::<String>(SESSION_ID_TOKEN_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?
            .ok_or(AuthFlowError::MissingLogoutToken)?;
        let post_logout_redirect_uri = session
            .get::<String>(SESSION_POST_LOGOUT_REDIRECT_URI_KEY)
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        let mut logout_url = self.end_session_endpoint.url().clone();
        {
            let mut query = logout_url.query_pairs_mut();
            query.append_pair("id_token_hint", &id_token_hint);
            query.append_pair("client_id", &self.client_id);
            if let Some(uri) = post_logout_redirect_uri.as_deref() {
                query.append_pair("post_logout_redirect_uri", uri);
            }
        }
        session
            .flush()
            .await
            .map_err(|error| AuthFlowError::Session(error.to_string()))?;
        Ok(logout_url.to_string())
    }

    fn post_logout_redirect_uri(&self, audience: Audience) -> &PostLogoutRedirectUrl {
        match audience {
            Audience::User => &self.user_post_logout_redirect_uri,
            Audience::Admin => &self.admin_post_logout_redirect_uri,
        }
    }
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
        let metadata: ProviderMetadataWithLogout = serde_json::from_value(serde_json::json!({
            "issuer": "https://brainid.test",
            "authorization_endpoint": "https://brainid.test/oauth2/authorize",
            "token_endpoint": "https://brainid.test/oauth2/token",
            "jwks_uri": "https://brainid.test/oauth2/jwks",
            "end_session_endpoint": "https://brainid.test/oauth2/logout",
            "response_types_supported": ["code"],
            "subject_types_supported": ["public"],
            "id_token_signing_alg_values_supported": ["RS256"]
        }))
        .expect("test provider metadata is valid");
        let settings = OidcSettings {
            issuer_url: "https://brainid.test".to_string(),
            client_id: "insight".to_string(),
            client_secret: "client-secret".to_string(),
            user_redirect_uri: "https://insight.test/apis/insight.tolim.cn/v1/auth/callback/user"
                .to_string(),
            admin_redirect_uri: "https://insight.test/apis/insight.tolim.cn/v1/auth/callback/admin"
                .to_string(),
            user_post_logout_redirect_uri: "https://insight.test/".to_string(),
            admin_post_logout_redirect_uri: "https://insight.test/".to_string(),
            scopes: vec!["profile".to_string()],
        };
        Self {
            user_client: Self::build_client(&metadata, &settings, &settings.user_redirect_uri)
                .expect("test user client builds"),
            admin_client: Self::build_client(&metadata, &settings, &settings.admin_redirect_uri)
                .expect("test admin client builds"),
            http_client: openidconnect::reqwest::Client::new(),
            scopes: vec![Scope::new("profile".to_string())],
            end_session_endpoint: metadata
                .additional_metadata()
                .end_session_endpoint
                .clone()
                .expect("test metadata has an end-session endpoint"),
            client_id: settings.client_id,
            user_post_logout_redirect_uri: Self::parse_post_logout_redirect_uri(
                &settings.user_post_logout_redirect_uri,
            )
            .expect("test user post-logout URI is valid"),
            admin_post_logout_redirect_uri: Self::parse_post_logout_redirect_uri(
                &settings.admin_post_logout_redirect_uri,
            )
            .expect("test admin post-logout URI is valid"),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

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
}
