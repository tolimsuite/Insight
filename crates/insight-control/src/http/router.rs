//! HTTP route definitions.

use axum::Router;
use axum::middleware;
use insight_shared::config::{SameSiteSetting, SessionSettings};
use tower_http::trace::TraceLayer;
use tower_sessions::cookie::SameSite;
use tower_sessions::cookie::time::Duration;
use tower_sessions::{Expiry, SessionManagerLayer, SessionStore};
use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::openapi::{Components, Info, OpenApi, Server};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::http::error::attach_request_context;
use crate::http::handlers::{
    __path_complete_login, __path_create_room, __path_current_user, __path_delete_room,
    __path_get_room, __path_health, __path_list_rooms, __path_logout, __path_start_login,
    __path_update_room, complete_login, create_room, current_user, delete_room, get_room, health,
    list_rooms, logout, route_not_found, start_login, update_room,
};
use crate::http::middleware::{require_admin, require_user};
use crate::http::state::AppState;

/// Every business route lives below this prefix.
pub const API_PREFIX: &str = "/apis/insight.tolim.cn/v1";

/// Build the HTTP application router.
pub fn router(state: AppState) -> Router {
    let (router, _) = configured_routes().split_for_parts();
    router
        .with_state(state)
        .fallback(route_not_found)
        .layer(TraceLayer::new_for_http())
        .layer(middleware::from_fn(attach_request_context))
}

/// Generate the OpenAPI contract from the same route table.
pub fn openapi() -> OpenApi {
    let (_, mut api) = configured_routes().split_for_parts();
    api.info = Info::new("Insight", env!("CARGO_PKG_VERSION"));
    api.servers = Some(vec![Server::new("/")]);
    let components = api.components.get_or_insert_with(Components::default);
    components.security_schemes.insert(
        "sessionCookie".to_string(),
        SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(
            "insight_session".to_string(),
        )))
        .into(),
    );
    api
}

fn configured_routes() -> OpenApiRouter<AppState> {
    let public = OpenApiRouter::new()
        .routes(routes!(health))
        .routes(routes!(start_login))
        .routes(routes!(complete_login));
    let authenticated = OpenApiRouter::new()
        .routes(routes!(current_user))
        .routes(routes!(logout))
        .route_layer(middleware::from_fn(require_user));
    let admin = OpenApiRouter::new()
        .routes(routes!(list_rooms))
        .routes(routes!(create_room))
        .routes(routes!(get_room))
        .routes(routes!(update_room))
        .routes(routes!(delete_room))
        .route_layer(middleware::from_fn(require_admin));

    OpenApiRouter::new().nest(API_PREFIX, public.merge(authenticated).merge(admin))
}

/// Apply the configured cookie settings to any tower-sessions store.
pub fn session_manager_layer<S>(store: S, settings: &SessionSettings) -> SessionManagerLayer<S>
where
    S: SessionStore,
{
    let same_site = match settings.cookie_same_site {
        SameSiteSetting::Strict => SameSite::Strict,
        SameSiteSetting::Lax => SameSite::Lax,
        SameSiteSetting::None => SameSite::None,
    };
    SessionManagerLayer::new(store)
        .with_name(settings.cookie_name.clone())
        .with_secure(settings.cookie_secure)
        .with_same_site(same_site)
        .with_http_only(true)
        .with_expiry(Expiry::OnInactivity(Duration::seconds(
            i64::try_from(settings.idle_timeout_secs).unwrap_or(i64::MAX),
        )))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode, header};
    use axum::response::Response;
    use serde_json::{Value, json};
    use tower::ServiceExt;
    use tower_sessions::{MemoryStore, Session};

    use insight_application::targets::RoomService;
    use insight_domain::ports::{RepositoryError, RoomRepository};
    use insight_domain::room::MonitorRoom;
    use insight_shared::config::SessionSettings;
    use uuid::Uuid;

    use super::*;
    use crate::auth::{AuthState, SESSION_IDENTITY_KEY, SessionIdentity, UserType};

    #[derive(Default)]
    struct FakeRoomRepository {
        rooms: Mutex<Vec<MonitorRoom>>,
    }

    #[async_trait]
    impl RoomRepository for FakeRoomRepository {
        async fn insert(&self, room: &MonitorRoom) -> Result<(), RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            if rooms.iter().any(|stored| {
                stored.platform == room.platform && stored.platform_room_id == room.platform_room_id
            }) {
                return Err(RepositoryError::AlreadyExists);
            }
            rooms.push(room.clone());
            Ok(())
        }

        async fn find_by_id(&self, id: Uuid) -> Result<Option<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms.iter().find(|room| room.id == id).cloned())
        }

        async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError> {
            let rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            Ok(rooms.iter().filter(|room| room.enabled).cloned().collect())
        }

        async fn count(&self) -> Result<u64, RepositoryError> {
            Ok(self.rooms.lock().expect("rooms lock is not poisoned").len() as u64)
        }

        async fn update(&self, room: &MonitorRoom) -> Result<bool, RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            let Some(stored) = rooms.iter_mut().find(|stored| stored.id == room.id) else {
                return Ok(false);
            };
            *stored = room.clone();
            Ok(true)
        }

        async fn delete(&self, id: Uuid) -> Result<bool, RepositoryError> {
            let mut rooms = self.rooms.lock().expect("rooms lock is not poisoned");
            let previous_len = rooms.len();
            rooms.retain(|room| room.id != id);
            Ok(rooms.len() != previous_len)
        }
    }

    async fn set_session_identity(session: &Session, user_type: UserType) {
        let identity = SessionIdentity {
            subject: "subject-1".to_string(),
            username: Some("tester".to_string()),
            user_type: Some(user_type),
        };
        session
            .insert(SESSION_IDENTITY_KEY, &identity)
            .await
            .expect("test session stores identity");
    }

    async fn login_as_user(session: Session) -> StatusCode {
        set_session_identity(&session, UserType::User).await;
        StatusCode::NO_CONTENT
    }

    async fn login_as_admin(session: Session) -> StatusCode {
        set_session_identity(&session, UserType::Admin).await;
        StatusCode::NO_CONTENT
    }

    fn test_app() -> Router {
        let repository: Arc<dyn RoomRepository> = Arc::new(FakeRoomRepository::default());
        let state = AppState {
            rooms: Arc::new(RoomService::new(repository)),
            auth: Arc::new(AuthState::test_state()),
        };
        let session_routes = Router::new()
            .route("/__test/session/user", axum::routing::get(login_as_user))
            .route("/__test/session/admin", axum::routing::get(login_as_admin));
        let session_layer = session_manager_layer(
            MemoryStore::default(),
            &SessionSettings {
                cookie_secure: false,
                ..SessionSettings::default()
            },
        );
        router(state).merge(session_routes).layer(session_layer)
    }

    async fn send(app: &Router, request: Request<Body>) -> Response {
        app.clone().oneshot(request).await.expect("router responds")
    }

    async fn login_cookie(app: &Router, user_type: &str) -> String {
        let response = send(
            app,
            Request::builder()
                .uri(format!("/__test/session/{user_type}"))
                .body(Body::empty())
                .expect("valid request"),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        response
            .headers()
            .get(header::SET_COOKIE)
            .expect("session cookie is set")
            .to_str()
            .expect("cookie header is ASCII")
            .split(';')
            .next()
            .expect("cookie has a name-value part")
            .to_string()
    }

    fn room_request(method: Method, uri: &str, cookie: &str, body: Option<Value>) -> Request<Body> {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, cookie);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        builder
            .body(body.map_or_else(Body::empty, |value| Body::from(value.to_string())))
            .expect("valid request")
    }

    async fn response_json(response: Response) -> Value {
        let bytes = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body is readable");
        serde_json::from_slice(&bytes).expect("response is JSON")
    }

    #[tokio::test]
    async fn health_is_mounted_under_the_api_prefix() {
        let app = test_app();
        let response = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/health"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response_json(response).await["status"], "ok");

        let missing = send(
            &app,
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROUTE_NOT_FOUND");
    }

    #[tokio::test]
    async fn admin_can_manage_rooms_end_to_end() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let create = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({
                    "platform": "douyin",
                    "platformRoomId": "123",
                    "displayName": " Test ",
                    "roomUrl": "https://live.douyin.com/123",
                    "pollIntervalSecs": 30
                })),
            ),
        )
        .await;
        assert_eq!(create.status(), StatusCode::CREATED);
        let location = create
            .headers()
            .get(header::LOCATION)
            .expect("created room includes Location")
            .to_str()
            .expect("Location is ASCII")
            .to_string();
        let created = response_json(create).await;
        let id = created["id"]
            .as_str()
            .expect("room id is a string")
            .to_string();
        assert_eq!(location, format!("{API_PREFIX}/rooms/{id}"));
        assert_eq!(created["displayName"], "Test");
        assert_eq!(created["enabled"], true);

        let listed = send(
            &app,
            room_request(
                Method::GET,
                &format!("{rooms_uri}?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(listed.status(), StatusCode::OK);
        let listed = response_json(listed).await;
        assert_eq!(listed["total"], 1);
        assert_eq!(listed["page"], 1);
        assert_eq!(listed["size"], 10);
        assert_eq!(listed["items"].as_array().unwrap().len(), 1);

        let room_uri = format!("{API_PREFIX}/rooms/{id}");
        let read = send(&app, room_request(Method::GET, &room_uri, &cookie, None)).await;
        assert_eq!(read.status(), StatusCode::OK);
        assert_eq!(response_json(read).await["id"], id);

        let updated = send(
            &app,
            room_request(
                Method::PUT,
                &room_uri,
                &cookie,
                Some(json!({
                    "displayName": "Updated",
                    "roomUrl": null,
                    "enabled": false,
                    "pollIntervalSecs": 60
                })),
            ),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::OK);
        let updated = response_json(updated).await;
        assert_eq!(updated["displayName"], "Updated");
        assert_eq!(updated["enabled"], false);
        assert_eq!(updated["pollIntervalSecs"], 60);

        let deleted = send(&app, room_request(Method::DELETE, &room_uri, &cookie, None)).await;
        assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
        let missing = send(&app, room_request(Method::GET, &room_uri, &cookie, None)).await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");
    }

    #[tokio::test]
    async fn room_routes_require_authentication_and_admin_role() {
        let app = test_app();
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let unauthorized = send(
            &app,
            Request::builder()
                .uri(&rooms_uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(
            unauthorized.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/problem+json"
        );
        let body = response_json(unauthorized).await;
        assert_eq!(body["code"], "AUTHENTICATION_REQUIRED");
        assert!(body["traceId"].as_str().is_some_and(|id| !id.is_empty()));

        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(
            &app,
            room_request(Method::GET, &rooms_uri, &user_cookie, None),
        )
        .await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        assert_eq!(response_json(forbidden).await["code"], "ADMIN_REQUIRED");

        let me = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/me"))
                .header(header::COOKIE, &user_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(me.status(), StatusCode::OK);
        assert_eq!(response_json(me).await["userType"], "user");

        let logout = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(format!("{API_PREFIX}/auth/logout"))
                .header(header::COOKIE, &user_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(logout.status(), StatusCode::NO_CONTENT);
        let after_logout = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/me"))
                .header(header::COOKIE, &user_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(after_logout.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn invalid_room_requests_return_problem_details() {
        let app = test_app();
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let invalid = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({
                    "platform": "douyin",
                    "platformRoomId": "123",
                    "pollIntervalSecs": 0
                })),
            ),
        )
        .await;
        assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            invalid.headers().get(header::CONTENT_TYPE).unwrap(),
            "application/problem+json"
        );
        let invalid_json = response_json(invalid).await;
        assert_eq!(invalid_json["code"], "FIELD_OUT_OF_RANGE");
        assert_eq!(invalid_json["status"], 400);

        let duplicate_body = json!({
            "platform": "douyin",
            "platformRoomId": "123",
            "pollIntervalSecs": 30
        });
        let first = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(duplicate_body.clone()),
            ),
        )
        .await;
        assert_eq!(first.status(), StatusCode::CREATED);
        let duplicate = send(
            &app,
            room_request(Method::POST, &rooms_uri, &cookie, Some(duplicate_body)),
        )
        .await;
        assert_eq!(duplicate.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(duplicate).await["code"],
            "ROOM_ALREADY_EXISTS"
        );

        let bad_json = send(
            &app,
            Request::builder()
                .method(Method::POST)
                .uri(&rooms_uri)
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("{not json"))
                .unwrap(),
        )
        .await;
        assert_eq!(bad_json.status(), StatusCode::BAD_REQUEST);
        assert_eq!(response_json(bad_json).await["code"], "INVALID_JSON_BODY");
    }

    #[tokio::test]
    async fn login_redirect_contains_pkce_and_one_time_state() {
        let app = test_app();
        let login = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/login/user"))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(login.status(), StatusCode::SEE_OTHER);
        let location = login
            .headers()
            .get(header::LOCATION)
            .expect("login redirects")
            .to_str()
            .expect("Location is ASCII");
        let url = openidconnect::url::Url::parse(location).expect("redirect is a URL");
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(
            query.get("client_id").map(|v| v.as_ref()),
            Some("insight-user")
        );
        assert_eq!(query.get("response_type").map(|v| v.as_ref()), Some("code"));
        assert_eq!(
            query.get("code_challenge_method").map(|v| v.as_ref()),
            Some("S256")
        );
        assert!(query.get("code_challenge").is_some_and(|v| !v.is_empty()));
        let state = query.get("state").expect("login URL has state").to_string();
        assert!(query.get("nonce").is_some_and(|v| !v.is_empty()));
        let cookie = login
            .headers()
            .get(header::SET_COOKIE)
            .expect("login starts a server-side session")
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();

        let callback = send(
            &app,
            Request::builder()
                .uri(format!("{API_PREFIX}/auth/callback/user?state={state}"))
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(callback.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            response_json(callback).await["code"],
            "INVALID_AUTH_CALLBACK"
        );
    }
}
