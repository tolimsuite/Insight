//! BrainID Open API employee directory adapter.

use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use insight_domain::endpoint::{
    DirectoryError, DirectoryUser, DirectoryUserPage, DirectoryUserQuery, EmployeeDirectory,
};
use insight_shared::config::{BrainIdSettings, OidcSettings};
use serde::Deserialize;
use serde_json::json;
use tokio::sync::Mutex;

const API_PREFIX: &str = "/apis/brainid.tolim.cn/v1";
const INVALID_ACCESS_TOKEN_CODE: &str = "10005";
const TOKEN_SAFETY_MARGIN_SECS: i64 = 60;

#[derive(Debug, Clone)]
struct CachedToken {
    access_token: String,
    expires_at: DateTime<Utc>,
}

enum ListAttemptError {
    Unauthorized(String),
    Failed(DirectoryError),
}

/// BrainID Open API client implementing the employee directory port.
pub struct BrainIdDirectoryClient {
    http: reqwest::Client,
    origin: String,
    client_id: String,
    client_secret: String,
    include_administrators: bool,
    token: Mutex<Option<CachedToken>>,
}

impl BrainIdDirectoryClient {
    /// Build a directory client from BrainID directory settings and OIDC fallbacks.
    pub fn new(brainid: &BrainIdSettings, oidc: &OidcSettings) -> Result<Self, reqwest::Error> {
        let resolved = brainid.resolve(oidc);
        let timeout = Duration::from_secs(resolved.timeout_secs.max(1));
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            origin: resolved.openapi_base_url.trim_end_matches('/').to_string(),
            client_id: resolved.client_id,
            client_secret: resolved.client_secret,
            include_administrators: resolved.include_administrators,
            token: Mutex::new(None),
        })
    }

    fn configured_origin(&self) -> Result<&str, DirectoryError> {
        if self.origin.is_empty()
            || self.client_id.trim().is_empty()
            || self.client_secret.trim().is_empty()
        {
            return Err(DirectoryError::NotConfigured);
        }
        Ok(&self.origin)
    }

    async fn access_token(&self, force_refresh: bool) -> Result<String, DirectoryError> {
        let origin = self.configured_origin()?;
        let mut cached = self.token.lock().await;
        if !force_refresh
            && let Some(token) = cached.as_ref()
            && token.expires_at > Utc::now()
        {
            return Ok(token.access_token.clone());
        }
        *cached = None;
        let token = self.fetch_access_token(origin).await?;
        let access_token = token.access_token.clone();
        *cached = Some(token);
        Ok(access_token)
    }

    async fn invalidate_token(&self, used: &str) {
        let mut cached = self.token.lock().await;
        if cached
            .as_ref()
            .is_some_and(|token| token.access_token == used)
        {
            *cached = None;
        }
    }

    async fn fetch_access_token(&self, origin: &str) -> Result<CachedToken, DirectoryError> {
        let url = format!("{origin}{API_PREFIX}/auth/access_token");
        let response = self
            .http
            .post(&url)
            .json(&json!({
                "client_id": self.client_id,
                "client_secret": self.client_secret,
            }))
            .send()
            .await
            .map_err(|error| {
                DirectoryError::Unavailable(describe_transport_error("access token", &error))
            })?;
        let status = response.status();
        let body = response.text().await.map_err(|_| {
            DirectoryError::Unavailable(
                "BrainID access token response could not be read".to_string(),
            )
        })?;
        if !status.is_success() {
            return Err(DirectoryError::Unavailable(with_provider_detail(
                format!(
                    "BrainID access token request returned HTTP {}",
                    status.as_u16()
                ),
                &body,
            )));
        }
        let envelope: TokenEnvelope = serde_json::from_str(&body).map_err(|_| {
            DirectoryError::Unavailable("BrainID access token response is invalid JSON".to_string())
        })?;
        if envelope.code != "0" {
            return Err(DirectoryError::Unavailable(format_provider_error(
                "BrainID access token error",
                &envelope.code,
                &envelope.msg,
            )));
        }
        let access_token = envelope.access_token.unwrap_or_default();
        if access_token.trim().is_empty() {
            return Err(DirectoryError::Unavailable(
                "BrainID access token response is missing access_token".to_string(),
            ));
        }
        let expires_in = envelope.expires_in.unwrap_or(0).max(0);
        let effective_lifetime = (expires_in - TOKEN_SAFETY_MARGIN_SECS).max(0);
        let expires_at = Utc::now() + ChronoDuration::seconds(effective_lifetime);
        Ok(CachedToken {
            access_token,
            expires_at,
        })
    }

    async fn fetch_user_list(
        &self,
        origin: &str,
        token: &str,
        query: &DirectoryUserQuery,
    ) -> Result<DirectoryUserPage, ListAttemptError> {
        let mut url =
            reqwest::Url::parse(&format!("{origin}{API_PREFIX}/user/list")).map_err(|_| {
                ListAttemptError::Failed(DirectoryError::Unavailable(
                    "BrainID user list origin is invalid".to_string(),
                ))
            })?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("current", &query.page.to_string());
            pairs.append_pair("pageSize", &query.size.to_string());
            if let Some(keyword) = query
                .keyword
                .as_deref()
                .map(str::trim)
                .filter(|keyword| !keyword.is_empty())
            {
                pairs.append_pair("keyword", keyword);
            }
            pairs.append_pair(
                "includeAdministrator",
                if self.include_administrators {
                    "true"
                } else {
                    "false"
                },
            );
        }
        let response = self
            .http
            .get(url)
            .header("x-brainid-access-token", token)
            .send()
            .await
            .map_err(|error| {
                ListAttemptError::Failed(DirectoryError::Unavailable(describe_transport_error(
                    "user list",
                    &error,
                )))
            })?;
        let status = response.status();
        let body = response.text().await.map_err(|_| {
            ListAttemptError::Failed(DirectoryError::Unavailable(
                "BrainID user list response could not be read".to_string(),
            ))
        })?;
        if status.as_u16() == 401 {
            return Err(ListAttemptError::Unauthorized(with_provider_detail(
                "BrainID user list rejected the access token".to_string(),
                &body,
            )));
        }
        if !status.is_success() {
            return Err(ListAttemptError::Failed(DirectoryError::Unavailable(
                with_provider_detail(
                    format!(
                        "BrainID user list request returned HTTP {}",
                        status.as_u16()
                    ),
                    &body,
                ),
            )));
        }
        let envelope: UserListEnvelope = serde_json::from_str(&body).map_err(|_| {
            ListAttemptError::Failed(DirectoryError::Unavailable(
                "BrainID user list response is invalid JSON".to_string(),
            ))
        })?;
        let provider_code = envelope.failure_code();
        if provider_code.as_deref() == Some(INVALID_ACCESS_TOKEN_CODE) {
            return Err(ListAttemptError::Unauthorized(format_provider_error(
                "BrainID user list rejected the access token",
                provider_code.as_deref().unwrap_or_default(),
                &envelope.provider_message(),
            )));
        }
        if let Some(code) = provider_code {
            return Err(ListAttemptError::Failed(DirectoryError::Unavailable(
                format_provider_error(
                    "BrainID user list error",
                    &code,
                    &envelope.provider_message(),
                ),
            )));
        }
        let result = envelope.result.ok_or_else(|| {
            ListAttemptError::Failed(DirectoryError::Unavailable(
                "BrainID user list response is missing result".to_string(),
            ))
        })?;
        Ok(map_user_list(result))
    }
}

#[async_trait]
impl EmployeeDirectory for BrainIdDirectoryClient {
    async fn list_users(
        &self,
        query: &DirectoryUserQuery,
    ) -> Result<DirectoryUserPage, DirectoryError> {
        let origin = self.configured_origin()?;
        let token = self.access_token(false).await?;
        match self.fetch_user_list(origin, &token, query).await {
            Ok(page) => Ok(page),
            Err(ListAttemptError::Unauthorized(_)) => {
                self.invalidate_token(&token).await;
                let refreshed = self.access_token(true).await?;
                match self.fetch_user_list(origin, &refreshed, query).await {
                    Ok(page) => Ok(page),
                    Err(ListAttemptError::Unauthorized(detail)) => {
                        Err(DirectoryError::Unavailable(detail))
                    }
                    Err(ListAttemptError::Failed(error)) => Err(error),
                }
            }
            Err(ListAttemptError::Failed(error)) => Err(error),
        }
    }
}

#[derive(Deserialize)]
struct TokenEnvelope {
    #[serde(default)]
    code: String,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct UserListEnvelope {
    code: Option<String>,
    msg: Option<String>,
    message: Option<String>,
    success: Option<bool>,
    status: Option<String>,
    result: Option<UserListResult>,
}

impl UserListEnvelope {
    fn provider_message(&self) -> String {
        self.msg
            .clone()
            .or_else(|| self.message.clone())
            .unwrap_or_default()
    }

    fn failure_code(&self) -> Option<String> {
        if let Some(code) = self.code.as_deref().filter(|code| !code.is_empty())
            && code != "0"
        {
            return Some(code.to_string());
        }
        if self.success == Some(false) {
            return Some(
                self.status
                    .clone()
                    .filter(|status| !status.is_empty() && status != "200")
                    .unwrap_or_else(|| "unknown".to_string()),
            );
        }
        if self.success.is_none() && self.code.is_none() {
            return Some(
                self.status
                    .clone()
                    .filter(|status| !status.is_empty() && status != "200")
                    .unwrap_or_else(|| "unknown".to_string()),
            );
        }
        None
    }
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct UserListResult {
    list: Vec<OpenApiUser>,
    pagination: Pagination,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct Pagination {
    total: u64,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct OpenApiUser {
    id: Option<String>,
    username: Option<String>,
    full_name: Option<String>,
    email: Option<String>,
    phone: Option<String>,
    org_display_path: Option<String>,
    status: Option<String>,
}

fn map_user_list(result: UserListResult) -> DirectoryUserPage {
    let items = result
        .list
        .into_iter()
        .filter_map(|user| {
            let brainid_user_id = user.id.unwrap_or_default().trim().to_string();
            if brainid_user_id.is_empty() {
                return None;
            }
            Some(DirectoryUser {
                brainid_user_id,
                username: user.username.unwrap_or_default(),
                full_name: user.full_name.unwrap_or_default(),
                email: user.email.unwrap_or_default(),
                phone: user.phone.unwrap_or_default(),
                department: user.org_display_path.unwrap_or_default(),
                status: user.status.unwrap_or_default(),
            })
        })
        .collect();
    DirectoryUserPage {
        items,
        total: result.pagination.total,
    }
}

fn describe_transport_error(operation: &str, error: &reqwest::Error) -> String {
    if error.is_timeout() {
        format!("BrainID {operation} request timed out")
    } else if error.is_connect() {
        format!("BrainID {operation} request failed to connect")
    } else {
        format!("BrainID {operation} request failed")
    }
}

fn safe_message(message: &str) -> String {
    message
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(200)
        .collect()
}

fn format_provider_error(prefix: &str, code: &str, message: &str) -> String {
    let message = safe_message(message);
    if message.is_empty() {
        format!("{prefix} code {code}")
    } else {
        format!("{prefix} code {code}: {message}")
    }
}

fn with_provider_detail(prefix: String, body: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return prefix;
    };
    let code = value
        .get("code")
        .or_else(|| value.get("status"))
        .and_then(|code| match code {
            serde_json::Value::String(code) => Some(code.clone()),
            serde_json::Value::Number(code) => Some(code.to_string()),
            _ => None,
        });
    let message = value
        .get("msg")
        .or_else(|| value.get("message"))
        .and_then(serde_json::Value::as_str);
    match (code, message) {
        (Some(code), Some(message)) => format_provider_error(&prefix, &code, message),
        (Some(code), None) => format!("{prefix} code {code}"),
        (None, Some(message)) => format!("{prefix}: {}", safe_message(message)),
        (None, None) => prefix,
    }
}

#[cfg(test)]
mod tests {
    use wiremock::matchers::{
        body_json, header, method, path, query_param, query_param_is_missing,
    };
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    fn token_response(token: &str, expires_in: i64) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(json!({
            "code": "0",
            "msg": "ok",
            "access_token": token,
            "expires_in": expires_in,
        }))
    }

    fn client(server: &MockServer, include_administrators: bool) -> BrainIdDirectoryClient {
        let brainid = BrainIdSettings {
            openapi_base_url: format!("{}/", server.uri()),
            client_id: "client-id".to_string(),
            client_secret: "client-secret".to_string(),
            timeout_secs: 5,
            include_administrators,
        };
        BrainIdDirectoryClient::new(&brainid, &OidcSettings::default()).expect("client builds")
    }

    async fn mount_token(server: &MockServer, token: &str, expect: u64) {
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .and(body_json(json!({
                "client_id": "client-id",
                "client_secret": "client-secret",
            })))
            .respond_with(token_response(token, 3600))
            .up_to_n_times(expect)
            .expect(expect)
            .mount(server)
            .await;
    }

    fn success_list_body() -> serde_json::Value {
        json!({
            "message": "操作成功",
            "requestId": "req-1",
            "status": "200",
            "success": true,
            "result": {
                "list": [
                    {
                        "id": "u-1",
                        "username": "alice",
                        "fullName": "Alice",
                        "email": "alice@example.test",
                        "phone": "123",
                        "orgDisplayPath": "Org/Team",
                        "status": "enabled",
                        "userType": "user"
                    },
                    {
                        "id": "u-2",
                        "username": "bob"
                    }
                ],
                "pagination": {"total": 42, "current": 2, "totalPages": 2}
            }
        })
    }

    #[tokio::test]
    async fn fetches_and_caches_token_then_maps_list_query_and_users() {
        let server = MockServer::start().await;
        mount_token(&server, "token-1", 1).await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(query_param("current", "2"))
            .and(query_param("pageSize", "50"))
            .and(query_param("keyword", "alice"))
            .and(query_param("includeAdministrator", "false"))
            .and(header("x-brainid-access-token", "token-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(success_list_body()))
            .expect(2)
            .mount(&server)
            .await;

        let client = client(&server, false);
        let query = DirectoryUserQuery {
            page: 2,
            size: 50,
            keyword: Some(" alice ".to_string()),
        };
        for _ in 0..2 {
            let page = client.list_users(&query).await.unwrap();
            assert_eq!(page.total, 42);
            assert_eq!(
                page.items,
                vec![
                    DirectoryUser {
                        brainid_user_id: "u-1".to_string(),
                        username: "alice".to_string(),
                        full_name: "Alice".to_string(),
                        email: "alice@example.test".to_string(),
                        phone: "123".to_string(),
                        department: "Org/Team".to_string(),
                        status: "enabled".to_string(),
                    },
                    DirectoryUser {
                        brainid_user_id: "u-2".to_string(),
                        username: "bob".to_string(),
                        full_name: String::new(),
                        email: String::new(),
                        phone: String::new(),
                        department: String::new(),
                        status: String::new(),
                    },
                ]
            );
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn omits_empty_keyword_and_respects_include_administrators() {
        let server = MockServer::start().await;
        mount_token(&server, "token-1", 1).await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(query_param("current", "1"))
            .and(query_param("pageSize", "20"))
            .and(query_param_is_missing("keyword"))
            .and(query_param("includeAdministrator", "true"))
            .and(header("x-brainid-access-token", "token-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "message": "操作成功",
                "status": "200",
                "success": true,
                "result": {"list": [], "pagination": {"total": 0}}
            })))
            .expect(1)
            .mount(&server)
            .await;

        let client = client(&server, true);
        let page = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: Some("   ".to_string()),
            })
            .await
            .unwrap();
        assert!(page.items.is_empty());
        assert_eq!(page.total, 0);
        server.verify().await;
    }

    #[tokio::test]
    async fn refreshes_once_on_http_401_and_retries() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .respond_with(token_response("token-1", 3600))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .respond_with(token_response("token-2", 3600))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(header("x-brainid-access-token", "token-1"))
            .respond_with(ResponseTemplate::new(401).set_body_json(json!({
                "code": "10005",
                "msg": "access token expired"
            })))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(header("x-brainid-access-token", "token-2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(success_list_body()))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;

        let client = client(&server, false);
        let page = client
            .list_users(&DirectoryUserQuery {
                page: 2,
                size: 50,
                keyword: Some("alice".to_string()),
            })
            .await
            .unwrap();
        assert_eq!(page.total, 42);
        server.verify().await;
    }

    #[tokio::test]
    async fn refreshes_once_on_business_code_10005_and_retries() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .respond_with(token_response("token-1", 3600))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .respond_with(token_response("token-2", 3600))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(header("x-brainid-access-token", "token-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": "10005",
                "msg": "invalid access token"
            })))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(header("x-brainid-access-token", "token-2"))
            .respond_with(ResponseTemplate::new(200).set_body_json(success_list_body()))
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;

        let client = client(&server, false);
        let page = client
            .list_users(&DirectoryUserQuery {
                page: 2,
                size: 50,
                keyword: Some("alice".to_string()),
            })
            .await
            .unwrap();
        assert_eq!(page.items.len(), 2);
        server.verify().await;
    }

    #[tokio::test]
    async fn retries_refresh_only_once_when_token_keeps_failing() {
        let server = MockServer::start().await;
        mount_token(&server, "token-1", 1).await;
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .respond_with(token_response("token-2", 3600))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .respond_with(ResponseTemplate::new(401).set_body_json(json!({
                "code": "10005",
                "msg": "access token expired"
            })))
            .expect(2)
            .mount(&server)
            .await;

        let client = client(&server, false);
        let error = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: None,
            })
            .await
            .unwrap_err();
        match error {
            DirectoryError::Unavailable(message) => {
                assert!(message.contains("10005"));
                assert!(!message.contains("client-secret"));
                assert!(!message.contains("token-1"));
                assert!(!message.contains("token-2"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn maps_insufficient_scope_to_unavailable_without_secrets() {
        let server = MockServer::start().await;
        mount_token(&server, "token-1", 1).await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": "10006",
                "msg": "insufficient scope: directory:read"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let client = client(&server, true);
        let error = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: None,
            })
            .await
            .unwrap_err();
        match error {
            DirectoryError::Unavailable(message) => {
                assert!(message.contains("10006"));
                assert!(message.contains("insufficient scope"));
                assert!(!message.contains("client-secret"));
                assert!(!message.contains("token-1"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn token_business_error_hides_credentials() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/apis/brainid.tolim.cn/v1/auth/access_token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": "10003",
                "msg": "invalid client"
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = client(&server, true);
        let error = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: None,
            })
            .await
            .unwrap_err();
        match error {
            DirectoryError::Unavailable(message) => {
                assert!(message.contains("10003"));
                assert!(message.contains("invalid client"));
                assert!(!message.contains("client-secret"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        server.verify().await;
    }

    #[tokio::test]
    async fn not_configured_when_origin_or_credentials_are_missing() {
        let unconfigured = BrainIdSettings::default();
        let oidc = OidcSettings::default();
        let client = BrainIdDirectoryClient::new(&unconfigured, &oidc).expect("HTTP client builds");
        assert!(matches!(
            client
                .list_users(&DirectoryUserQuery {
                    page: 1,
                    size: 20,
                    keyword: None,
                })
                .await,
            Err(DirectoryError::NotConfigured)
        ));

        let missing_secret = BrainIdSettings {
            openapi_base_url: "http://127.0.0.1:9".to_string(),
            client_id: "client-id".to_string(),
            ..BrainIdSettings::default()
        };
        let client =
            BrainIdDirectoryClient::new(&missing_secret, &oidc).expect("HTTP client builds");
        assert!(matches!(
            client
                .list_users(&DirectoryUserQuery {
                    page: 1,
                    size: 20,
                    keyword: None,
                })
                .await,
            Err(DirectoryError::NotConfigured)
        ));
    }

    #[tokio::test]
    async fn falls_back_to_oidc_issuer_origin_and_credentials() {
        let server = MockServer::start().await;
        mount_token(&server, "token-1", 1).await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .and(header("x-brainid-access-token", "token-1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "code": "0",
                "msg": "ok",
                "result": {"list": [], "pagination": {"total": 0}}
            })))
            .expect(1)
            .mount(&server)
            .await;
        let oidc = OidcSettings {
            issuer_url: format!("{}/connect/insight", server.uri()),
            client_id: "client-id".to_string(),
            client_secret: "client-secret".to_string(),
            ..OidcSettings::default()
        };
        let client = BrainIdDirectoryClient::new(&BrainIdSettings::default(), &oidc)
            .expect("HTTP client builds");
        let page = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: None,
            })
            .await
            .unwrap();
        assert!(page.items.is_empty());
        server.verify().await;
    }

    #[tokio::test]
    async fn maps_network_failure_to_unavailable_without_secrets() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind local port");
        let address = listener.local_addr().expect("local address");
        drop(listener);
        let brainid = BrainIdSettings {
            openapi_base_url: format!("http://{address}"),
            client_id: "client-id".to_string(),
            client_secret: "client-secret".to_string(),
            timeout_secs: 2,
            include_administrators: true,
        };
        let client = BrainIdDirectoryClient::new(&brainid, &OidcSettings::default())
            .expect("HTTP client builds");
        let error = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: None,
            })
            .await
            .unwrap_err();
        match error {
            DirectoryError::Unavailable(message) => {
                assert!(message.contains("access token request"));
                assert!(!message.contains("client-secret"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    #[tokio::test]
    async fn maps_management_error_envelope_to_unavailable() {
        let server = MockServer::start().await;
        mount_token(&server, "token-1", 1).await;
        Mock::given(method("GET"))
            .and(path("/apis/brainid.tolim.cn/v1/user/list"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": false,
                "status": "500",
                "message": "directory unavailable"
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = client(&server, true);
        let error = client
            .list_users(&DirectoryUserQuery {
                page: 1,
                size: 20,
                keyword: None,
            })
            .await
            .unwrap_err();
        match error {
            DirectoryError::Unavailable(message) => {
                assert!(message.contains("500"));
                assert!(message.contains("directory unavailable"));
                assert!(!message.contains("client-secret"));
            }
            other => panic!("unexpected error: {other:?}"),
        }
        server.verify().await;
    }
}
