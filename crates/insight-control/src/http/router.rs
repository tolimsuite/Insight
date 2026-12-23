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
    __path_get_current_room_status, __path_get_room, __path_health, __path_list_room_live_sessions,
    __path_list_room_snapshots, __path_list_rooms, __path_logout, __path_start_login,
    __path_update_room, complete_login, create_room, current_user, delete_room,
    get_current_room_status, get_room, health, list_room_live_sessions, list_room_snapshots,
    list_rooms, logout, route_not_found, start_login, update_room,
};
use crate::http::middleware::{require_admin, require_user};
use crate::http::state::AppState;
use crate::http::ws::{__path_stream_danmaku, stream_danmaku};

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
        .routes(routes!(get_current_room_status))
        .routes(routes!(list_room_snapshots))
        .routes(routes!(list_room_live_sessions))
        .routes(routes!(stream_danmaku))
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

    use insight_application::danmaku::DanmakuHub;
    use insight_application::query::MonitoringQueryService;
    use insight_application::targets::RoomService;
    use insight_domain::ports::{
        MonitoringReadRepository, MonitoringRepository, RepositoryError, RoomRepository,
    };
    use insight_domain::room::MonitorRoom;
    use insight_domain::session::{LiveSession, LiveStatus};
    use insight_domain::snapshot::RoomSnapshot;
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

    #[derive(Default)]
    struct FakeMonitoringRepository {
        state: Mutex<FakeMonitoringState>,
    }

    #[derive(Default)]
    struct FakeMonitoringState {
        sessions: Vec<LiveSession>,
        snapshots: Vec<RoomSnapshot>,
    }

    #[async_trait]
    impl MonitoringRepository for FakeMonitoringRepository {
        async fn find_open_session(
            &self,
            room_id: Uuid,
        ) -> Result<Option<LiveSession>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .sessions
                .iter()
                .find(|session| session.room_id == room_id && session.is_open())
                .cloned())
        }

        async fn insert_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().sessions.push(session.clone());
            Ok(())
        }

        async fn update_session(&self, session: &LiveSession) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.sessions.iter_mut().find(|s| s.id == session.id) else {
                return Err(RepositoryError::InvalidData(
                    "session disappeared".to_string(),
                ));
            };
            *stored = session.clone();
            Ok(())
        }

        async fn insert_snapshot(&self, snapshot: &RoomSnapshot) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().snapshots.push(snapshot.clone());
            Ok(())
        }
    }

    #[async_trait]
    impl MonitoringReadRepository for FakeMonitoringRepository {
        async fn latest_snapshot(
            &self,
            room_id: Uuid,
        ) -> Result<Option<RoomSnapshot>, RepositoryError> {
            let state = self.state.lock().unwrap();
            Ok(state
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.room_id == room_id)
                .max_by_key(|snapshot| snapshot.captured_at)
                .cloned())
        }

        async fn list_snapshots(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<RoomSnapshot>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.captured_at));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_snapshots(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .snapshots
                .iter()
                .filter(|snapshot| snapshot.room_id == room_id)
                .count() as u64)
        }

        async fn list_sessions(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<LiveSession>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .sessions
                .iter()
                .filter(|session| session.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.started_at));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_sessions(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .sessions
                .iter()
                .filter(|session| session.room_id == room_id)
                .count() as u64)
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
        test_app_with_monitoring().0
    }

    fn test_app_with_monitoring() -> (Router, Arc<FakeMonitoringRepository>, Arc<DanmakuHub>) {
        let repository: Arc<dyn RoomRepository> = Arc::new(FakeRoomRepository::default());
        let rooms = Arc::new(RoomService::new(repository));
        let monitoring_store = Arc::new(FakeMonitoringRepository::default());
        let monitoring = Arc::new(MonitoringQueryService::new(
            rooms.clone(),
            monitoring_store.clone(),
            monitoring_store.clone(),
        ));
        let danmaku_hub = Arc::new(DanmakuHub::new(32));
        let state = AppState {
            rooms,
            monitoring,
            auth: Arc::new(AuthState::test_state()),
            danmaku_hub: danmaku_hub.clone(),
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
        (
            router(state).merge(session_routes).layer(session_layer),
            monitoring_store,
            danmaku_hub,
        )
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

    #[tokio::test]
    async fn monitoring_queries_return_latest_status_history_and_sessions() {
        let (app, monitoring, _) = test_app_with_monitoring();
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let created = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({"platform":"douyin","platformRoomId":"q1","pollIntervalSecs":30})),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let id = created["id"].as_str().unwrap().to_string();
        let room_id = Uuid::parse_str(&id).unwrap();
        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let session = LiveSession::start(room_id, started_at);
        {
            let mut state = monitoring.state.lock().unwrap();
            state.sessions.push(session.clone());
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    Some(&session),
                    started_at,
                    LiveStatus::Live,
                    Some(12),
                )
                .unwrap(),
            );
            state.snapshots.push(
                RoomSnapshot::new(
                    room_id,
                    Some(&session),
                    started_at + chrono::Duration::seconds(30),
                    LiveStatus::Live,
                    Some(42),
                )
                .unwrap(),
            );
        }

        let status = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/live-status"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(status.status(), StatusCode::OK);
        let status = response_json(status).await;
        assert_eq!(status["live"], true);
        assert_eq!(status["viewerCount"], 42);
        assert_eq!(status["liveSessionId"], session.id.to_string());
        assert!(status["capturedAt"].is_string());

        let snapshots = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/snapshots?page=1&size=1"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(snapshots.status(), StatusCode::OK);
        let snapshots = response_json(snapshots).await;
        assert_eq!(snapshots["total"], 2);
        assert_eq!(snapshots["page"], 1);
        assert_eq!(snapshots["size"], 1);
        assert_eq!(snapshots["items"].as_array().unwrap().len(), 1);
        assert_eq!(snapshots["items"][0]["viewerCount"], 42);

        let sessions = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/live-sessions?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(sessions.status(), StatusCode::OK);
        let sessions = response_json(sessions).await;
        assert_eq!(sessions["total"], 1);
        assert_eq!(sessions["items"][0]["id"], session.id.to_string());
        assert!(sessions["items"][0]["endedAt"].is_null());

        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{}/live-status", Uuid::now_v7()),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");
    }

    #[tokio::test]
    async fn websocket_pushes_only_the_requested_room_danmaku() {
        use futures_util::StreamExt as _;
        use tokio_tungstenite::tungstenite::Message as ClientMessage;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;

        let (app, _, hub) = test_app_with_monitoring();
        let cookie = login_cookie(&app, "admin").await;
        let rooms_uri = format!("{API_PREFIX}/rooms");
        let create = send(
            &app,
            room_request(
                Method::POST,
                &rooms_uri,
                &cookie,
                Some(json!({"platform":"douyin","platformRoomId":"ws1","pollIntervalSecs":30})),
            ),
        )
        .await;
        let created = response_json(create).await;
        let id = created["id"].as_str().unwrap().to_string();
        let room_id = Uuid::parse_str(&id).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server_app = app.clone();
        let server = tokio::spawn(async move {
            axum::serve(listener, server_app).await.unwrap();
        });
        let mut request = format!("ws://{address}{API_PREFIX}/rooms/{id}/danmaku")
            .into_client_request()
            .unwrap();
        request.headers_mut().insert(
            "cookie",
            cookie
                .parse::<tokio_tungstenite::tungstenite::http::HeaderValue>()
                .unwrap(),
        );
        let (mut websocket, response) = tokio_tungstenite::connect_async(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);

        let other = insight_domain::danmaku::DanmakuMessage::new(
            Uuid::now_v7(),
            None,
            None,
            Some("other".to_string()),
            "wrong room".to_string(),
            chrono::Utc::now(),
        )
        .unwrap();
        hub.publish(&other);
        let message = insight_domain::danmaku::DanmakuMessage::new(
            room_id,
            None,
            Some("msg-1".to_string()),
            Some("alice".to_string()),
            "hello".to_string(),
            chrono::Utc::now(),
        )
        .unwrap();
        hub.publish(&message);
        let incoming = tokio::time::timeout(std::time::Duration::from_secs(2), websocket.next())
            .await
            .expect("websocket receives a message in time")
            .expect("websocket stream is readable")
            .expect("websocket frame is not an error");
        match incoming {
            ClientMessage::Text(text) => {
                let value: Value = serde_json::from_str(&text).unwrap();
                assert_eq!(value["roomId"], id);
                assert_eq!(value["username"], "alice");
                assert_eq!(value["content"], "hello");
            }
            other => panic!("expected a text danmaku frame, got {other:?}"),
        }
        let _ = websocket.close(None).await;
        server.abort();
    }
}
