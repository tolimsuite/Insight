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
    __path_analyze_recording_segment, __path_complete_login, __path_create_room,
    __path_current_user, __path_delete_host_face, __path_delete_room, __path_enroll_host_face,
    __path_get_analysis_run, __path_get_current_room_status, __path_get_host_face_profile,
    __path_get_recording_segment_content, __path_get_room, __path_health,
    __path_list_analysis_runs, __path_list_recording_run_segments,
    __path_list_room_danmaku_messages, __path_list_room_live_sessions,
    __path_list_room_recording_runs, __path_list_room_snapshots, __path_list_rooms, __path_logout,
    __path_retry_recording_segment, __path_start_login, __path_update_room,
    analyze_recording_segment, complete_login, create_room, current_user, delete_host_face,
    delete_room, enroll_host_face, get_analysis_run, get_current_room_status,
    get_host_face_profile, get_recording_segment_content, get_room, health, list_analysis_runs,
    list_recording_run_segments, list_room_danmaku_messages, list_room_live_sessions,
    list_room_recording_runs, list_room_snapshots, list_rooms, logout, retry_recording_segment,
    route_not_found, start_login, update_room,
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
        .routes(routes!(list_room_recording_runs))
        .routes(routes!(list_recording_run_segments))
        .routes(routes!(get_recording_segment_content))
        .routes(routes!(retry_recording_segment))
        .routes(routes!(list_room_danmaku_messages))
        .routes(routes!(analyze_recording_segment))
        .routes(routes!(list_analysis_runs))
        .routes(routes!(get_analysis_run))
        .routes(routes!(get_host_face_profile))
        .routes(routes!(enroll_host_face))
        .routes(routes!(delete_host_face))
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
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use axum::Router;
    use axum::body::{Body, to_bytes};
    use axum::http::{Method, Request, StatusCode, header};
    use axum::response::Response;
    use serde_json::{Value, json};
    use tower::ServiceExt;
    use tower_sessions::{MemoryStore, Session};

    use insight_application::analytics::{
        AnalyticsError, DetectedFace, FrameAnalysis, FrameExtractor, ModelDescriptor,
        RawVisualDetection, ReferenceFace, SampledFrame, VideoAnalysisOptions,
        VideoAnalysisService, VisionEngine, VisionModels,
    };
    use insight_application::danmaku::DanmakuHub;
    use insight_application::query::{
        DanmakuQueryService, MonitoringQueryService, RecordingQueryService,
    };
    use insight_application::recording::spool_segment_path;
    use insight_application::targets::RoomService;
    use insight_domain::analytics::{
        AnalysisDetection, HostFaceProfile, NormalizedBox, VideoAnalysis,
    };
    use insight_domain::danmaku::DanmakuMessage;
    use insight_domain::ports::{
        AnalysisRepository, DanmakuReadRepository, DanmakuRepository, HostFaceRepository,
        MonitoringReadRepository, MonitoringRepository, RecordingReadRepository,
        RecordingRepository, RecordingStorage, RecordingStorageError, RepositoryError,
        RoomRepository,
    };
    use insight_domain::recording::{
        RecordingRun, RecordingRunStatus, RecordingSegment, RecordingSegmentStatus,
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

    #[derive(Default)]
    struct FakeRecordingRepository {
        state: Mutex<FakeRecordingState>,
    }

    #[derive(Default)]
    struct FakeRecordingState {
        runs: Vec<RecordingRun>,
        segments: Vec<RecordingSegment>,
        objects: HashMap<String, Vec<u8>>,
    }

    #[async_trait]
    impl RecordingRepository for FakeRecordingRepository {
        async fn insert_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().runs.push(run.clone());
            Ok(())
        }

        async fn update_run(&self, run: &RecordingRun) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.runs.iter_mut().find(|item| item.id == run.id) else {
                return Err(RepositoryError::InvalidData("run missing".to_string()));
            };
            *stored = run.clone();
            Ok(())
        }

        async fn interrupt_running_runs(
            &self,
            live_session_id: Uuid,
            ended_at: chrono::DateTime<chrono::Utc>,
            failure: &str,
        ) -> Result<u64, RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let mut changed = 0;
            for run in &mut state.runs {
                if run.live_session_id == live_session_id
                    && run.status == RecordingRunStatus::Running
                {
                    run.status = RecordingRunStatus::Interrupted;
                    run.ended_at = Some(ended_at.max(run.started_at));
                    run.failure = Some(failure.to_string());
                    changed += 1;
                }
            }
            Ok(changed)
        }

        async fn insert_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().segments.push(segment.clone());
            Ok(())
        }

        async fn update_segment(&self, segment: &RecordingSegment) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state.segments.iter_mut().find(|item| item.id == segment.id) else {
                return Err(RepositoryError::InvalidData("segment missing".to_string()));
            };
            *stored = segment.clone();
            Ok(())
        }
    }

    #[async_trait]
    impl RecordingReadRepository for FakeRecordingRepository {
        async fn list_runs(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<RecordingRun>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .runs
                .iter()
                .filter(|run| run.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse(item.started_at));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_runs(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .runs
                .iter()
                .filter(|run| run.room_id == room_id)
                .count() as u64)
        }

        async fn find_run(
            &self,
            room_id: Uuid,
            run_id: Uuid,
        ) -> Result<Option<RecordingRun>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .runs
                .iter()
                .find(|run| run.id == run_id && run.room_id == room_id)
                .cloned())
        }

        async fn list_segments(
            &self,
            run_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let mut items: Vec<_> = state
                .segments
                .iter()
                .filter(|segment| segment.run_id == run_id)
                .cloned()
                .collect();
            items.sort_by_key(|item| item.sequence);
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_segments(&self, run_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .segments
                .iter()
                .filter(|segment| segment.run_id == run_id)
                .count() as u64)
        }

        async fn find_segment(
            &self,
            room_id: Uuid,
            segment_id: Uuid,
        ) -> Result<Option<RecordingSegment>, RepositoryError> {
            let state = self.state.lock().unwrap();
            let Some(segment) = state
                .segments
                .iter()
                .find(|segment| segment.id == segment_id)
            else {
                return Ok(None);
            };
            let owns_run = state
                .runs
                .iter()
                .any(|run| run.id == segment.run_id && run.room_id == room_id);
            Ok(owns_run.then(|| segment.clone()))
        }

        async fn list_recoverable_segments(
            &self,
        ) -> Result<Vec<RecordingSegment>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .segments
                .iter()
                .filter(|segment| segment.status != RecordingSegmentStatus::Ready)
                .cloned()
                .collect())
        }
    }

    #[async_trait]
    impl RecordingStorage for FakeRecordingRepository {
        async fn put_bytes(
            &self,
            object_key: &str,
            bytes: Vec<u8>,
        ) -> Result<(), RecordingStorageError> {
            self.state
                .lock()
                .unwrap()
                .objects
                .insert(object_key.to_string(), bytes);
            Ok(())
        }

        async fn get_bytes(
            &self,
            object_key: &str,
        ) -> Result<Option<Vec<u8>>, RecordingStorageError> {
            Ok(self.state.lock().unwrap().objects.get(object_key).cloned())
        }
    }

    #[derive(Default)]
    struct FakeDanmakuRepository {
        messages: Mutex<Vec<DanmakuMessage>>,
    }

    #[async_trait]
    impl DanmakuRepository for FakeDanmakuRepository {
        async fn insert(&self, message: &DanmakuMessage) -> Result<(), RepositoryError> {
            self.messages.lock().unwrap().push(message.clone());
            Ok(())
        }
    }

    #[async_trait]
    impl DanmakuReadRepository for FakeDanmakuRepository {
        async fn list_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DanmakuMessage>, RepositoryError> {
            let messages = self.messages.lock().unwrap();
            let mut items: Vec<_> = messages
                .iter()
                .filter(|message| {
                    message.room_id == room_id
                        && live_session_id
                            .is_none_or(|session| message.live_session_id == Some(session))
                })
                .cloned()
                .collect();
            items.sort_by_key(|item| std::cmp::Reverse((item.received_at, item.id)));
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
        ) -> Result<u64, RepositoryError> {
            Ok(self
                .messages
                .lock()
                .unwrap()
                .iter()
                .filter(|message| {
                    message.room_id == room_id
                        && live_session_id
                            .is_none_or(|session| message.live_session_id == Some(session))
                })
                .count() as u64)
        }
    }

    #[derive(Default)]
    struct FakeAnalyticsRepository {
        state: Mutex<FakeAnalyticsState>,
    }

    #[derive(Default)]
    struct FakeAnalyticsState {
        analyses: Vec<VideoAnalysis>,
        detections: Vec<AnalysisDetection>,
        host_faces: HashMap<Uuid, HostFaceProfile>,
    }

    #[async_trait]
    impl AnalysisRepository for FakeAnalyticsRepository {
        async fn insert_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError> {
            self.state.lock().unwrap().analyses.push(analysis.clone());
            Ok(())
        }

        async fn update_analysis(&self, analysis: &VideoAnalysis) -> Result<(), RepositoryError> {
            let mut state = self.state.lock().unwrap();
            let Some(stored) = state
                .analyses
                .iter_mut()
                .find(|item| item.id == analysis.id)
            else {
                return Err(RepositoryError::InvalidData("analysis missing".to_string()));
            };
            *stored = analysis.clone();
            Ok(())
        }

        async fn find_analysis(
            &self,
            room_id: Uuid,
            analysis_id: Uuid,
        ) -> Result<Option<VideoAnalysis>, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .analyses
                .iter()
                .find(|item| item.id == analysis_id && item.room_id == room_id)
                .cloned())
        }

        async fn list_analyses(
            &self,
            room_id: Uuid,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<VideoAnalysis>, RepositoryError> {
            let mut items: Vec<_> = self
                .state
                .lock()
                .unwrap()
                .analyses
                .iter()
                .filter(|item| item.room_id == room_id)
                .cloned()
                .collect();
            items.sort_by(|left, right| {
                right
                    .started_at
                    .cmp(&left.started_at)
                    .then_with(|| right.id.cmp(&left.id))
            });
            Ok(items
                .into_iter()
                .skip(offset as usize)
                .take(limit as usize)
                .collect())
        }

        async fn count_analyses(&self, room_id: Uuid) -> Result<u64, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .analyses
                .iter()
                .filter(|item| item.room_id == room_id)
                .count() as u64)
        }

        async fn insert_detections(
            &self,
            detections: &[AnalysisDetection],
        ) -> Result<(), RepositoryError> {
            self.state
                .lock()
                .unwrap()
                .detections
                .extend_from_slice(detections);
            Ok(())
        }

        async fn list_detections(
            &self,
            analysis_id: Uuid,
        ) -> Result<Vec<AnalysisDetection>, RepositoryError> {
            let mut items: Vec<_> = self
                .state
                .lock()
                .unwrap()
                .detections
                .iter()
                .filter(|item| item.analysis_id == analysis_id)
                .cloned()
                .collect();
            items.sort_by(|left, right| {
                left.frame_index
                    .cmp(&right.frame_index)
                    .then_with(|| left.kind.as_str().cmp(right.kind.as_str()))
                    .then_with(|| right.confidence.total_cmp(&left.confidence))
                    .then_with(|| left.id.cmp(&right.id))
            });
            Ok(items)
        }
    }

    #[async_trait]
    impl HostFaceRepository for FakeAnalyticsRepository {
        async fn get(&self, room_id: Uuid) -> Result<Option<HostFaceProfile>, RepositoryError> {
            Ok(self.state.lock().unwrap().host_faces.get(&room_id).cloned())
        }

        async fn upsert(&self, profile: &HostFaceProfile) -> Result<(), RepositoryError> {
            self.state
                .lock()
                .unwrap()
                .host_faces
                .insert(profile.room_id, profile.clone());
            Ok(())
        }

        async fn delete(&self, room_id: Uuid) -> Result<bool, RepositoryError> {
            Ok(self
                .state
                .lock()
                .unwrap()
                .host_faces
                .remove(&room_id)
                .is_some())
        }
    }

    struct FakeVision {
        models: VisionModels,
    }

    impl FakeVision {
        fn new() -> Self {
            Self {
                models: VisionModels {
                    person: ModelDescriptor {
                        name: "test-person".to_string(),
                        version: "1.0.0".to_string(),
                    },
                    face: ModelDescriptor {
                        name: "test-face".to_string(),
                        version: "1.0.0".to_string(),
                    },
                    embedding: ModelDescriptor {
                        name: "test-embedding".to_string(),
                        version: "1.0.0".to_string(),
                    },
                },
            }
        }
    }

    impl VisionEngine for FakeVision {
        fn models(&self) -> &VisionModels {
            &self.models
        }

        fn analyze_frame(&self, _frame: &SampledFrame) -> Result<FrameAnalysis, AnalyticsError> {
            Ok(FrameAnalysis {
                persons: vec![RawVisualDetection {
                    bounds: NormalizedBox {
                        x1: 0.1,
                        y1: 0.2,
                        x2: 0.5,
                        y2: 0.9,
                    },
                    confidence: 0.9,
                }],
                faces: vec![DetectedFace {
                    bounds: NormalizedBox {
                        x1: 0.2,
                        y1: 0.1,
                        x2: 0.4,
                        y2: 0.4,
                    },
                    confidence: 0.95,
                    landmarks: [0.0; 10],
                    embedding: vec![1.0, 0.0],
                }],
            })
        }

        fn embed_reference_face(
            &self,
            image_bytes: &[u8],
        ) -> Result<Option<ReferenceFace>, AnalyticsError> {
            if image_bytes != b"host-face" {
                return Ok(None);
            }
            Ok(Some(ReferenceFace {
                bounds: NormalizedBox {
                    x1: 0.2,
                    y1: 0.1,
                    x2: 0.4,
                    y2: 0.4,
                },
                confidence: 0.95,
                embedding: vec![1.0, 0.0],
            }))
        }
    }

    struct FakeFrameExtractor;

    #[async_trait]
    impl FrameExtractor for FakeFrameExtractor {
        async fn extract(
            &self,
            segment: &RecordingSegment,
            _segment_bytes: &[u8],
            _interval_secs: u32,
            _max_frames: u32,
        ) -> Result<Vec<SampledFrame>, AnalyticsError> {
            Ok(vec![SampledFrame {
                index: 0,
                timestamp: segment.started_at,
                width: 4,
                height: 4,
                rgb: vec![0; 48],
            }])
        }
    }

    struct TestHandles {
        monitoring: Arc<FakeMonitoringRepository>,
        hub: Arc<DanmakuHub>,
        recording: Arc<FakeRecordingRepository>,
        danmaku: Arc<FakeDanmakuRepository>,
        spool_root: PathBuf,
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
        test_app_with_services().0
    }

    fn test_app_with_services() -> (Router, TestHandles) {
        test_app_with_optional_analytics(false)
    }

    fn test_app_with_analytics_services() -> (Router, TestHandles) {
        test_app_with_optional_analytics(true)
    }

    fn test_app_with_optional_analytics(with_analytics: bool) -> (Router, TestHandles) {
        let repository: Arc<dyn RoomRepository> = Arc::new(FakeRoomRepository::default());
        let rooms = Arc::new(RoomService::new(repository));
        let monitoring_store = Arc::new(FakeMonitoringRepository::default());
        let monitoring = Arc::new(MonitoringQueryService::new(
            rooms.clone(),
            monitoring_store.clone(),
            monitoring_store.clone(),
        ));
        let recording_store = Arc::new(FakeRecordingRepository::default());
        let spool_root =
            std::env::temp_dir().join(format!("insight-control-test-{}", Uuid::now_v7()));
        let recording_read: Arc<dyn RecordingReadRepository> = recording_store.clone();
        let recording_write: Arc<dyn RecordingRepository> = recording_store.clone();
        let recording_storage: Arc<dyn RecordingStorage> = recording_store.clone();
        let recording = Arc::new(RecordingQueryService::new(
            rooms.clone(),
            recording_read.clone(),
            recording_write,
            recording_storage.clone(),
            spool_root.clone(),
            1,
        ));
        let danmaku_store = Arc::new(FakeDanmakuRepository::default());
        let danmaku_read: Arc<dyn DanmakuReadRepository> = danmaku_store.clone();
        let danmaku_queries = Arc::new(DanmakuQueryService::new(rooms.clone(), danmaku_read));
        let danmaku_hub = Arc::new(DanmakuHub::new(32));
        let analytics = if with_analytics {
            let analytics_store = Arc::new(FakeAnalyticsRepository::default());
            let analysis_repository: Arc<dyn AnalysisRepository> = analytics_store.clone();
            let host_face_repository: Arc<dyn HostFaceRepository> = analytics_store;
            Some(Arc::new(VideoAnalysisService::new(
                rooms.clone(),
                recording_read,
                recording_storage,
                analysis_repository,
                host_face_repository,
                Arc::new(FakeFrameExtractor),
                Arc::new(FakeVision::new()),
                VideoAnalysisOptions {
                    frame_interval_secs: 10,
                    max_frames_per_segment: 12,
                    face_similarity_threshold: 0.45,
                },
            )))
        } else {
            None
        };
        let state = AppState {
            rooms,
            monitoring,
            recording,
            danmaku_queries,
            auth: Arc::new(AuthState::test_state()),
            danmaku_hub: danmaku_hub.clone(),
            analytics,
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
            TestHandles {
                monitoring: monitoring_store,
                hub: danmaku_hub,
                recording: recording_store,
                danmaku: danmaku_store,
                spool_root,
            },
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
        let (app, handles) = test_app_with_services();
        let monitoring = &handles.monitoring;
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

        let (app, handles) = test_app_with_services();
        let hub = &handles.hub;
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

    async fn create_test_room(
        app: &Router,
        cookie: &str,
        platform_room_id: &str,
    ) -> (String, Uuid) {
        let created = send(
            app,
            room_request(
                Method::POST,
                &format!("{API_PREFIX}/rooms"),
                cookie,
                Some(json!({"platform":"douyin","platformRoomId":platform_room_id,"pollIntervalSecs":30})),
            ),
        )
        .await;
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let id = created["id"].as_str().unwrap().to_string();
        let room_id = Uuid::parse_str(&id).unwrap();
        (id, room_id)
    }

    #[tokio::test]
    async fn recording_queries_return_runs_segments_and_ranged_content() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "record-q1").await;
        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let mut run = RecordingRun::start(room_id, Uuid::now_v7(), started_at);
        run.finish(
            RecordingRunStatus::Completed,
            started_at + chrono::Duration::seconds(60),
            Some(0),
            None,
        );
        let mut first = RecordingSegment::pending(
            run.id,
            0,
            format!("recordings/{}/0.ts", run.id),
            "local".to_string(),
            "video/mp2t".to_string(),
            started_at,
            started_at + chrono::Duration::seconds(3),
        );
        first.status = RecordingSegmentStatus::Ready;
        first.byte_size = Some(6);
        first.attempts = 1;
        first.uploaded_at = Some(started_at + chrono::Duration::seconds(4));
        let mut second = first.clone();
        second.id = Uuid::now_v7();
        second.sequence = 1;
        second.object_key = format!("recordings/{}/1.ts", run.id);
        {
            let mut state = handles.recording.state.lock().unwrap();
            state
                .objects
                .insert(first.object_key.clone(), b"abcdef".to_vec());
            state.runs.push(run.clone());
            state.segments.push(first.clone());
            state.segments.push(second);
        }
        let runs = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/recording-runs"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(runs.status(), StatusCode::OK);
        let runs = response_json(runs).await;
        assert_eq!(runs["total"], 1);
        assert_eq!(runs["items"][0]["id"], run.id.to_string());
        assert_eq!(runs["items"][0]["status"], "completed");

        let segments = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-runs/{}/segments?page=1&size=1",
                    run.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(segments.status(), StatusCode::OK);
        let segments = response_json(segments).await;
        assert_eq!(segments["total"], 2);
        assert_eq!(segments["items"][0]["sequence"], 0);
        assert_eq!(
            segments["items"][0]["contentUrl"],
            format!(
                "{API_PREFIX}/rooms/{id}/recording-segments/{}/content",
                first.id
            )
        );
        let second_page = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-runs/{}/segments?page=2&size=1",
                    run.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response_json(second_page).await["items"][0]["sequence"], 1);

        let content_uri = format!(
            "{API_PREFIX}/rooms/{id}/recording-segments/{}/content",
            first.id
        );
        let content = send(&app, room_request(Method::GET, &content_uri, &cookie, None)).await;
        assert_eq!(content.status(), StatusCode::OK);
        assert_eq!(
            content.headers().get(header::CONTENT_TYPE).unwrap(),
            "video/mp2t"
        );
        assert_eq!(
            content.headers().get(header::ACCEPT_RANGES).unwrap(),
            "bytes"
        );
        assert_eq!(
            to_bytes(content.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
            b"abcdef".to_vec()
        );

        let ranged = send(
            &app,
            Request::builder()
                .uri(&content_uri)
                .header(header::COOKIE, &cookie)
                .header(header::RANGE, "bytes=1-3")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(ranged.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            ranged.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes 1-3/6"
        );
        assert_eq!(ranged.headers().get(header::CONTENT_LENGTH).unwrap(), "3");
        assert_eq!(
            to_bytes(ranged.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
            b"bcd".to_vec()
        );

        let unsatisfiable = send(
            &app,
            Request::builder()
                .uri(&content_uri)
                .header(header::COOKIE, &cookie)
                .header(header::RANGE, "bytes=99-100")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(unsatisfiable.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            unsatisfiable.headers().get(header::CONTENT_RANGE).unwrap(),
            "bytes */6"
        );

        let missing_run = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-runs/{}/segments",
                    Uuid::now_v7()
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing_run.status(), StatusCode::NOT_FOUND);
        assert_eq!(
            response_json(missing_run).await["code"],
            "RECORDING_RUN_NOT_FOUND"
        );

        let mut pending = first.clone();
        pending.id = Uuid::now_v7();
        pending.sequence = 2;
        pending.status = RecordingSegmentStatus::Pending;
        pending.byte_size = None;
        pending.uploaded_at = None;
        let pending_id = pending.id;
        handles
            .recording
            .state
            .lock()
            .unwrap()
            .segments
            .push(pending);
        let not_ready = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/recording-segments/{pending_id}/content"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(not_ready.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(not_ready).await["code"],
            "RECORDING_SEGMENT_NOT_READY"
        );
    }

    #[tokio::test]
    async fn failed_segment_retry_uploads_spool_file_and_updates_metadata() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "record-retry1").await;
        let now = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let run = RecordingRun::start(room_id, Uuid::now_v7(), now);
        let mut segment = RecordingSegment::pending(
            run.id,
            0,
            format!("recordings/{}/0.ts", run.id),
            "local".to_string(),
            "video/mp2t".to_string(),
            now,
            now + chrono::Duration::seconds(3),
        );
        segment.status = RecordingSegmentStatus::Failed;
        segment.failure = Some("upload failed".to_string());
        segment.attempts = 2;
        let path = spool_segment_path(&handles.spool_root, run.id, segment.sequence);
        tokio::fs::create_dir_all(path.parent().unwrap())
            .await
            .unwrap();
        tokio::fs::write(&path, b"ts-bytes").await.unwrap();
        {
            let mut state = handles.recording.state.lock().unwrap();
            state.runs.push(run);
            state.segments.push(segment.clone());
        }
        let response = send(
            &app,
            room_request(
                Method::POST,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-segments/{}/retry",
                    segment.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["status"], "ready");
        assert_eq!(body["attempts"], 3);
        assert!(body["failure"].is_null());
        assert_eq!(body["byteSize"], 8);
        assert_eq!(body["sha256"].as_str().unwrap().len(), 64);
        assert!(!path.exists());
        {
            let state = handles.recording.state.lock().unwrap();
            assert_eq!(
                state.objects.get(&segment.object_key),
                Some(&b"ts-bytes".to_vec())
            );
            let stored = state
                .segments
                .iter()
                .find(|item| item.id == segment.id)
                .unwrap();
            assert_eq!(stored.status, RecordingSegmentStatus::Ready);
            assert_eq!(stored.attempts, 3);
        }

        let again = send(
            &app,
            room_request(
                Method::POST,
                &format!(
                    "{API_PREFIX}/rooms/{id}/recording-segments/{}/retry",
                    segment.id
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(again.status(), StatusCode::CONFLICT);
        assert_eq!(
            response_json(again).await["code"],
            "RECORDING_SEGMENT_NOT_RETRYABLE"
        );
        let _ = tokio::fs::remove_dir_all(&handles.spool_root).await;
    }

    #[tokio::test]
    async fn danmaku_history_is_paginated_filtered_and_ordered_newest_first() {
        let (app, handles) = test_app_with_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "danmaku-history1").await;
        let other_room = Uuid::now_v7();
        let session_a = Uuid::now_v7();
        let session_b = Uuid::now_v7();
        let now = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let messages = [
            (
                room_id,
                Some(session_a),
                "a1",
                now + chrono::Duration::seconds(1),
            ),
            (
                room_id,
                Some(session_b),
                "b2",
                now + chrono::Duration::seconds(2),
            ),
            (
                room_id,
                Some(session_a),
                "a3",
                now + chrono::Duration::seconds(3),
            ),
            (
                other_room,
                Some(session_a),
                "other",
                now + chrono::Duration::seconds(4),
            ),
        ];
        {
            let mut stored = handles.danmaku.messages.lock().unwrap();
            for (message_room, session, content, received_at) in messages {
                stored.push(
                    DanmakuMessage::new(
                        message_room,
                        session,
                        Some(format!("msg-{content}")),
                        Some("tester".to_string()),
                        content.to_string(),
                        received_at,
                    )
                    .unwrap(),
                );
            }
        }
        let first_page = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/danmaku/messages?page=1&size=2"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(first_page.status(), StatusCode::OK);
        let body = response_json(first_page).await;
        assert_eq!(body["total"], 3);
        assert_eq!(body["items"].as_array().unwrap().len(), 2);
        assert_eq!(body["items"][0]["content"], "a3");
        assert_eq!(body["items"][1]["content"], "b2");
        assert_eq!(body["items"][0]["liveSessionId"], session_a.to_string());

        let filtered = send(
            &app,
            room_request(
                Method::GET,
                &format!(
                    "{API_PREFIX}/rooms/{id}/danmaku/messages?liveSessionId={session_a}&size=10"
                ),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(filtered.status(), StatusCode::OK);
        let body = response_json(filtered).await;
        assert_eq!(body["total"], 2);
        assert_eq!(body["items"][0]["content"], "a3");
        assert_eq!(body["items"][1]["content"], "a1");

        let missing = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{}/danmaku/messages", Uuid::now_v7()),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(missing.status(), StatusCode::NOT_FOUND);
        assert_eq!(response_json(missing).await["code"], "ROOM_NOT_FOUND");
    }

    #[tokio::test]
    async fn analytics_routes_are_admin_only_and_report_when_disabled() {
        let app = test_app();
        let uri = format!("{API_PREFIX}/rooms/{}/analysis-runs", Uuid::now_v7());
        let unauthorized = send(
            &app,
            Request::builder().uri(&uri).body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        let user_cookie = login_cookie(&app, "user").await;
        let forbidden = send(&app, room_request(Method::GET, &uri, &user_cookie, None)).await;
        assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);
        let cookie = login_cookie(&app, "admin").await;
        let disabled = send(&app, room_request(Method::GET, &uri, &cookie, None)).await;
        assert_eq!(disabled.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(response_json(disabled).await["code"], "ANALYTICS_DISABLED");
    }

    #[tokio::test]
    async fn analytics_endpoints_enroll_host_analyze_segment_and_query() {
        let (app, handles) = test_app_with_analytics_services();
        let cookie = login_cookie(&app, "admin").await;
        let (id, room_id) = create_test_room(&app, &cookie, "analytics-api").await;
        let host_uri = format!("{API_PREFIX}/rooms/{id}/host-face");

        let initial = send(&app, room_request(Method::GET, &host_uri, &cookie, None)).await;
        assert_eq!(initial.status(), StatusCode::OK);
        assert_eq!(response_json(initial).await["enrolled"], false);

        let host_request = |content_type: &str, bytes: &[u8]| {
            Request::builder()
                .method(Method::PUT)
                .uri(&host_uri)
                .header(header::COOKIE, &cookie)
                .header(header::CONTENT_TYPE, content_type)
                .body(Body::from(bytes.to_vec()))
                .unwrap()
        };
        let unsupported = send(&app, host_request("text/plain", b"host-face")).await;
        assert_eq!(unsupported.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
        let no_face = send(
            &app,
            host_request("image/jpeg; charset=binary", b"not-a-face"),
        )
        .await;
        assert_eq!(no_face.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(response_json(no_face).await["code"], "NO_FACE_DETECTED");
        let enrolled = send(&app, host_request("image/jpeg", b"host-face")).await;
        assert_eq!(enrolled.status(), StatusCode::OK);
        let enrolled_body = response_json(enrolled).await;
        assert_eq!(enrolled_body["enrolled"], true);
        assert_eq!(enrolled_body["modelName"], "test-embedding");
        assert_eq!(enrolled_body["modelVersion"], "1.0.0");
        assert_eq!(enrolled_body["dimensions"], 2);
        assert!(enrolled_body.get("embedding").is_none());

        let started_at = chrono::DateTime::from_timestamp(1_790_000_000, 0).unwrap();
        let mut run = RecordingRun::start(room_id, Uuid::now_v7(), started_at);
        run.finish(
            RecordingRunStatus::Completed,
            started_at + chrono::Duration::seconds(30),
            Some(0),
            None,
        );
        let mut segment = RecordingSegment::pending(
            run.id,
            0,
            format!("recordings/{}/0.ts", run.id),
            "local".to_string(),
            "video/mp2t".to_string(),
            started_at,
            started_at + chrono::Duration::seconds(3),
        );
        segment.status = RecordingSegmentStatus::Ready;
        segment.byte_size = Some(7);
        segment.uploaded_at = Some(started_at + chrono::Duration::seconds(4));
        {
            let mut state = handles.recording.state.lock().unwrap();
            state
                .objects
                .insert(segment.object_key.clone(), b"ts-data".to_vec());
            state.runs.push(run.clone());
            state.segments.push(segment.clone());
        }

        let analyze_uri = format!(
            "{API_PREFIX}/rooms/{id}/recording-segments/{}/analyze",
            segment.id
        );
        let analyzed = send(
            &app,
            room_request(Method::POST, &analyze_uri, &cookie, None),
        )
        .await;
        assert_eq!(analyzed.status(), StatusCode::OK);
        let body = response_json(analyzed).await;
        let analysis_id = body["analysis"]["id"].as_str().unwrap().to_string();
        assert_eq!(body["analysis"]["status"], "completed");
        assert_eq!(body["analysis"]["roomId"], room_id.to_string());
        assert_eq!(
            body["analysis"]["liveSessionId"],
            run.live_session_id.to_string()
        );
        assert_eq!(body["analysis"]["segmentId"], segment.id.to_string());
        assert_eq!(body["analysis"]["frameIntervalSecs"], 10);
        assert_eq!(body["analysis"]["sampledFrames"], 1);
        assert_eq!(body["analysis"]["personDetections"], 1);
        assert_eq!(body["analysis"]["faceDetections"], 1);
        assert_eq!(body["analysis"]["matchedFaces"], 1);
        let detections = body["detections"].as_array().unwrap();
        assert_eq!(detections.len(), 2);
        let face = detections
            .iter()
            .find(|item| item["kind"] == "face")
            .unwrap();
        assert_eq!(face["modelName"], "test-face");
        assert_eq!(face["modelVersion"], "1.0.0");
        assert_eq!(face["matched"], true);
        assert!((face["similarity"].as_f64().unwrap() - 1.0).abs() < 1e-6);
        assert!(face["boundingBox"]["x1"].is_number());
        let person = detections
            .iter()
            .find(|item| item["kind"] == "person")
            .unwrap();
        assert_eq!(person["modelName"], "test-person");
        assert_eq!(person["similarity"], Value::Null);
        assert_eq!(person["matched"], Value::Null);

        let listed = send(
            &app,
            room_request(
                Method::GET,
                &format!("{API_PREFIX}/rooms/{id}/analysis-runs?page=1&size=10"),
                &cookie,
                None,
            ),
        )
        .await;
        assert_eq!(listed.status(), StatusCode::OK);
        let listed_body = response_json(listed).await;
        assert_eq!(listed_body["total"], 1);
        assert_eq!(listed_body["items"][0]["id"], analysis_id);
        let detail_uri = format!("{API_PREFIX}/rooms/{id}/analysis-runs/{analysis_id}");
        let detail = send(&app, room_request(Method::GET, &detail_uri, &cookie, None)).await;
        assert_eq!(detail.status(), StatusCode::OK);
        let detail_body = response_json(detail).await;
        assert_eq!(detail_body["analysis"]["id"], analysis_id);
        assert_eq!(detail_body["detections"].as_array().unwrap().len(), 2);

        let removed = send(&app, room_request(Method::DELETE, &host_uri, &cookie, None)).await;
        assert_eq!(removed.status(), StatusCode::NO_CONTENT);
        let after = send(&app, room_request(Method::GET, &host_uri, &cookie, None)).await;
        assert_eq!(response_json(after).await["enrolled"], false);

        let reanalyzed = send(
            &app,
            room_request(Method::POST, &analyze_uri, &cookie, None),
        )
        .await;
        assert_eq!(reanalyzed.status(), StatusCode::OK);
        let reanalyzed_body = response_json(reanalyzed).await;
        assert_eq!(reanalyzed_body["analysis"]["matchedFaces"], 0);
        let face = reanalyzed_body["detections"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["kind"] == "face")
            .unwrap();
        assert_eq!(face["similarity"], Value::Null);
        assert_eq!(face["matched"], Value::Null);
    }
}
