//! Real-time face-box presence sampling, state rules, alerts, and webhook dispatch.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::alert::{HostLiveAlert, HostLiveAlertKind, HostLiveState, HostPresenceState};
use insight_domain::analytics::NormalizedBox;
use insight_domain::ports::{LiveStreamProvider, RepositoryError};
use insight_domain::room::MonitorRoom;
use thiserror::Error;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::analytics::{FaceBoxDetector, LiveFrameSourceFactory, RawVisualDetection, SampledFrame};
use crate::query::MonitoringPage;
use crate::targets::{PageRequest, RoomService, RoomServiceError};

/// Runtime rule and notification settings for one real-time host monitor.
#[derive(Debug, Clone, Copy)]
pub struct HostLiveRules {
    /// Sampling interval for the live stream.
    pub sample_interval_secs: u32,
    /// Consecutive face-detected samples required to confirm host presence.
    pub present_confirmations: u32,
    /// Consecutive samples without a face box required to confirm host absence.
    pub absent_confirmations: u32,
    /// Maximum webhook delivery attempts per alert.
    pub notification_max_attempts: u32,
}

/// Errors returned by host-live query and dispatch operations.
#[derive(Debug, Error)]
pub enum HostLiveError {
    /// Room lookup or validation failed.
    #[error(transparent)]
    Room(#[from] RoomServiceError),
    /// Persistence failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Persistence for host-live state and alert delivery.
#[async_trait]
pub trait HostLiveRepository: Send + Sync {
    /// Load the latest state row for a room.
    async fn load_state(&self, room_id: Uuid) -> Result<Option<HostLiveState>, RepositoryError>;

    /// Insert or replace the latest state row for a room.
    async fn save_state(&self, state: &HostLiveState) -> Result<(), RepositoryError>;

    /// Insert a new alert row.
    async fn insert_alert(&self, alert: &HostLiveAlert) -> Result<(), RepositoryError>;

    /// List alerts for a room, newest first.
    async fn list_alerts(
        &self,
        room_id: Uuid,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<HostLiveAlert>, RepositoryError>;

    /// Count alerts for a room.
    async fn count_alerts(&self, room_id: Uuid) -> Result<u64, RepositoryError>;

    /// List unsent alerts whose next attempt is due, oldest first.
    async fn list_due_alerts(
        &self,
        now: DateTime<Utc>,
        max_attempts: u32,
        limit: u32,
    ) -> Result<Vec<HostLiveAlert>, RepositoryError>;

    /// Persist webhook delivery state for one alert.
    async fn update_alert_delivery(&self, alert: &HostLiveAlert) -> Result<(), RepositoryError>;
}

/// Webhook-style notification adapter.
#[async_trait]
pub trait AlertNotifier: Send + Sync {
    /// Deliver one alert. Errors must not contain the webhook URL secret or biometric data.
    async fn notify(&self, alert: &HostLiveAlert) -> Result<(), String>;
}

/// Current evidence from one sampled live frame.
///
/// Any detected face box is presence evidence; identity is not checked.
#[derive(Debug, Clone, PartialEq)]
pub struct HostLiveEvidence {
    /// Face boxes detected in the frame.
    pub face_detections: u32,
    /// Whether at least one face box was detected.
    pub host_present: bool,
    /// Normalized boxes from the frame, reused by the live overlay.
    pub face_boxes: Vec<NormalizedBox>,
}

/// Apply one successful sample to the host-live state and return a transition alert.
pub fn apply_host_live_sample(
    state: &mut HostLiveState,
    host_present: bool,
    present_confirmations: u32,
    absent_confirmations: u32,
    now: DateTime<Utc>,
) -> Option<HostLiveAlertKind> {
    let present_threshold = present_confirmations.max(1);
    let absent_threshold = absent_confirmations.max(1);
    state.updated_at = now;
    if host_present {
        state.consecutive_present = state.consecutive_present.saturating_add(1);
        state.consecutive_absent = 0;
        if state.state != HostPresenceState::HostPresent
            && state.consecutive_present >= present_threshold
        {
            state.state = HostPresenceState::HostPresent;
            state.changed_at = Some(now);
            return Some(HostLiveAlertKind::HostLiveStarted);
        }
    } else {
        state.consecutive_absent = state.consecutive_absent.saturating_add(1);
        state.consecutive_present = 0;
        if state.consecutive_absent >= absent_threshold {
            if state.state == HostPresenceState::HostPresent {
                state.state = HostPresenceState::HostAbsent;
                state.changed_at = Some(now);
                return Some(HostLiveAlertKind::HostLiveEnded);
            }
            if state.state == HostPresenceState::Unknown {
                state.state = HostPresenceState::HostAbsent;
                state.changed_at = Some(now);
            }
        }
    }
    None
}

struct MonitoredSession {
    token: CancellationToken,
    handle: JoinHandle<()>,
}

/// Owns live session sampling tasks and dispatches host-live alerts.
pub struct HostLiveService {
    streams: Arc<dyn LiveStreamProvider>,
    frames: Arc<dyn LiveFrameSourceFactory>,
    detector: Arc<dyn FaceBoxDetector>,
    repository: Arc<dyn HostLiveRepository>,
    notifier: Option<Arc<dyn AlertNotifier>>,
    rules: HostLiveRules,
    sessions: Mutex<HashMap<Uuid, MonitoredSession>>,
}

impl HostLiveService {
    /// Create a real-time host-live monitor service.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        streams: Arc<dyn LiveStreamProvider>,
        frames: Arc<dyn LiveFrameSourceFactory>,
        detector: Arc<dyn FaceBoxDetector>,
        repository: Arc<dyn HostLiveRepository>,
        notifier: Option<Arc<dyn AlertNotifier>>,
        rules: HostLiveRules,
    ) -> Self {
        Self {
            streams,
            frames,
            detector,
            repository,
            notifier,
            rules,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    /// Start sampling a live session once; repeated scheduler ticks are idempotent.
    pub async fn ensure_monitoring(self: &Arc<Self>, room: &MonitorRoom, session_id: Uuid) {
        let mut sessions = self.sessions.lock().unwrap();
        if sessions
            .get(&session_id)
            .is_some_and(|session| session.handle.is_finished())
        {
            sessions.remove(&session_id);
        }
        if sessions.contains_key(&session_id) {
            return;
        }
        let token = CancellationToken::new();
        let child_token = token.clone();
        let service = Arc::clone(self);
        let room = room.clone();
        let handle = tokio::spawn(async move {
            service.monitor_session(room, session_id, child_token).await;
        });
        sessions.insert(session_id, MonitoredSession { token, handle });
    }

    /// Stop sampling when the platform reports the live session ended and confirm host absence.
    pub async fn session_ended(&self, room: &MonitorRoom, session_id: Uuid) {
        let session = self.sessions.lock().unwrap().remove(&session_id);
        if let Some(session) = session {
            session.token.cancel();
            let _ = session.handle.await;
        }
        if let Err(error) = self.finish_live_session(room.id, session_id).await {
            tracing::warn!(room_id = %room.id, %session_id, %error, "failed to finalize host-live session state");
        }
    }

    /// Stop every session task without emitting ended alerts (used on process shutdown/leader loss).
    pub async fn shutdown(&self) {
        let sessions: Vec<_> = self
            .sessions
            .lock()
            .unwrap()
            .drain()
            .map(|(_, session)| session)
            .collect();
        for session in &sessions {
            session.token.cancel();
        }
        for session in sessions {
            let _ = session.handle.await;
        }
    }

    async fn monitor_session(
        self: Arc<Self>,
        room: MonitorRoom,
        session_id: Uuid,
        cancellation: CancellationToken,
    ) {
        let stream_url = match self.streams.resolve_stream_url(&room).await {
            Ok(Some(url)) => url,
            Ok(None) => {
                tracing::debug!(room_id = %room.id, %session_id, "host-live sampling skipped: no live stream URL");
                return;
            }
            Err(error) => {
                tracing::warn!(room_id = %room.id, %session_id, %error, "host-live sampling could not resolve stream URL");
                return;
            }
        };
        let mut source = match self
            .frames
            .open(&stream_url, self.rules.sample_interval_secs)
            .await
        {
            Ok(source) => source,
            Err(error) => {
                tracing::warn!(room_id = %room.id, %session_id, %error, "host-live frame sampler failed to start");
                return;
            }
        };
        let mut state = match self.repository.load_state(room.id).await {
            Ok(Some(state)) if state.live_session_id == session_id => state,
            Ok(_) => HostLiveState::initial(room.id, session_id, Utc::now()),
            Err(error) => {
                tracing::warn!(room_id = %room.id, %session_id, %error, "host-live state could not be loaded");
                return;
            }
        };
        if let Err(error) = self.repository.save_state(&state).await {
            tracing::warn!(room_id = %room.id, %session_id, %error, "host-live state could not be initialized");
            return;
        }
        let timeout_secs = u64::from(self.rules.sample_interval_secs)
            .saturating_mul(3)
            .saturating_add(10)
            .max(1);
        loop {
            let next = tokio::select! {
                _ = cancellation.cancelled() => break,
                result = tokio::time::timeout(Duration::from_secs(timeout_secs), source.next_frame()) => result,
            };
            let frame = match next {
                Err(_) => {
                    self.record_state_error(&mut state, "live frame sampling timed out")
                        .await;
                    break;
                }
                Ok(Err(error)) => {
                    self.record_state_error(&mut state, &error.to_string())
                        .await;
                    break;
                }
                Ok(Ok(None)) => {
                    self.record_state_error(&mut state, "live frame sampler ended")
                        .await;
                    break;
                }
                Ok(Ok(Some(frame))) => frame,
            };
            match self.analyze_live_frame(&frame).await {
                Ok(evidence) => {
                    let now = Utc::now();
                    state.last_sample_at = Some(now);
                    state.last_person_detections = None;
                    state.last_matched_faces = Some(evidence.face_detections);
                    state.last_face_boxes = Some(evidence.face_boxes.clone());
                    state.last_error = None;
                    let transition = apply_host_live_sample(
                        &mut state,
                        evidence.host_present,
                        self.rules.present_confirmations,
                        self.rules.absent_confirmations,
                        now,
                    );
                    if let Err(error) = self.repository.save_state(&state).await {
                        tracing::warn!(room_id = %room.id, %session_id, %error, "host-live state could not be saved");
                        break;
                    }
                    if let Some(kind) = transition {
                        let alert = HostLiveAlert::new(
                            room.id,
                            session_id,
                            kind,
                            now,
                            host_live_reason(kind).to_string(),
                            0,
                            evidence.face_detections,
                            self.notifier.as_ref().map(|_| now),
                        );
                        if let Err(error) = self.repository.insert_alert(&alert).await {
                            tracing::warn!(room_id = %room.id, %session_id, %error, "host-live alert could not be stored");
                        }
                    }
                }
                Err(error) => {
                    self.record_state_error(&mut state, &error).await;
                    tracing::warn!(room_id = %room.id, %session_id, %error, "host-live frame analysis failed");
                }
            }
        }
    }

    async fn record_state_error(&self, state: &mut HostLiveState, error: &str) {
        state.last_error = Some(error.to_string());
        state.last_face_boxes = None;
        state.updated_at = Utc::now();
        if let Err(store_error) = self.repository.save_state(state).await {
            tracing::warn!(room_id = %state.room_id, %store_error, "host-live sampling error state could not be saved");
        }
    }

    async fn analyze_live_frame(&self, frame: &SampledFrame) -> Result<HostLiveEvidence, String> {
        let detector = Arc::clone(&self.detector);
        let frame = frame.clone();
        let faces = tokio::task::spawn_blocking(move || detector.detect_face_boxes(&frame))
            .await
            .map_err(|error| format!("inference worker failed: {error}"))?
            .map_err(|error| error.to_string())?;
        Ok(evidence_from_face_boxes(&faces))
    }

    async fn finish_live_session(
        &self,
        room_id: Uuid,
        session_id: Uuid,
    ) -> Result<(), HostLiveError> {
        let Ok(Some(mut state)) = self.repository.load_state(room_id).await else {
            return Ok(());
        };
        if state.live_session_id != session_id {
            return Ok(());
        }
        let now = Utc::now();
        let was_present = state.state == HostPresenceState::HostPresent;
        state.state = HostPresenceState::HostAbsent;
        state.consecutive_present = 0;
        state.consecutive_absent = 0;
        state.last_face_boxes = None;
        state.updated_at = now;
        state.changed_at = Some(now);
        self.repository.save_state(&state).await?;
        if was_present {
            let alert = HostLiveAlert::new(
                room_id,
                session_id,
                HostLiveAlertKind::HostLiveEnded,
                now,
                "live session ended".to_string(),
                state.last_person_detections.unwrap_or(0),
                state.last_matched_faces.unwrap_or(0),
                self.notifier.as_ref().map(|_| now),
            );
            self.repository.insert_alert(&alert).await?;
        }
        Ok(())
    }

    /// Attempt due webhook deliveries and schedule bounded retries.
    pub async fn dispatch_due_notifications(&self, now: DateTime<Utc>) {
        let Some(notifier) = &self.notifier else {
            return;
        };
        let max_attempts = self.rules.notification_max_attempts.max(1);
        let due = match self.repository.list_due_alerts(now, max_attempts, 20).await {
            Ok(due) => due,
            Err(error) => {
                tracing::warn!(%error, "host-live alerts could not be listed");
                return;
            }
        };
        for mut alert in due {
            alert.notification_attempts = alert.notification_attempts.saturating_add(1);
            match notifier.notify(&alert).await {
                Ok(()) => {
                    alert.notified_at = Some(now);
                    alert.next_notification_at = None;
                    alert.last_notification_error = None;
                }
                Err(error) => {
                    alert.last_notification_error = Some(error);
                    alert.next_notification_at = if alert.notification_attempts >= max_attempts {
                        None
                    } else {
                        Some(now + retry_delay(alert.notification_attempts))
                    };
                }
            }
            if let Err(error) = self.repository.update_alert_delivery(&alert).await {
                tracing::warn!(alert_id = %alert.id, %error, "host-live alert delivery state could not be saved");
            }
        }
    }
}

/// Read-only host-live status and alert queries for admin endpoints.
pub struct HostLiveQueryService {
    rooms: Arc<RoomService>,
    repository: Arc<dyn HostLiveRepository>,
}

impl HostLiveQueryService {
    /// Create a host-live query service.
    pub fn new(rooms: Arc<RoomService>, repository: Arc<dyn HostLiveRepository>) -> Self {
        Self { rooms, repository }
    }

    /// Return the latest host-live state for a room.
    pub async fn current_state(
        &self,
        room_id: Uuid,
    ) -> Result<Option<HostLiveState>, HostLiveError> {
        self.rooms.get_room(room_id).await?;
        Ok(self.repository.load_state(room_id).await?)
    }

    /// List host-live alerts for a room, newest first.
    pub async fn list_alerts(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<HostLiveAlert>, HostLiveError> {
        self.rooms.get_room(room_id).await?;
        let items = self
            .repository
            .list_alerts(room_id, page.size(), page.offset())
            .await?;
        let total = self.repository.count_alerts(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }
}

fn host_live_reason(kind: HostLiveAlertKind) -> &'static str {
    match kind {
        HostLiveAlertKind::HostLiveStarted => "face box detected in live samples",
        HostLiveAlertKind::HostLiveEnded => "no face box detected in live samples",
    }
}

fn evidence_from_face_boxes(faces: &[RawVisualDetection]) -> HostLiveEvidence {
    // This path confirms one host. A frame can contain background faces too, so keep only
    // the largest normalized face box as the primary host face for presence and overlay.
    let primary = faces.iter().max_by(|left, right| {
        let area = |bounds: NormalizedBox| {
            (bounds.x2 - bounds.x1).max(0.0) * (bounds.y2 - bounds.y1).max(0.0)
        };
        area(left.bounds).total_cmp(&area(right.bounds))
    });
    match primary {
        Some(face) => HostLiveEvidence {
            face_detections: 1,
            host_present: true,
            face_boxes: vec![face.bounds],
        },
        None => HostLiveEvidence {
            face_detections: 0,
            host_present: false,
            face_boxes: Vec::new(),
        },
    }
}

fn retry_delay(attempt: u32) -> chrono::Duration {
    let exponent = attempt.saturating_sub(1).min(5);
    chrono::Duration::seconds(5_i64.saturating_mul(1_i64 << exponent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap()
    }

    #[test]
    fn presence_requires_consecutive_confirmations_and_emits_transitions() {
        let room_id = Uuid::now_v7();
        let session_id = Uuid::now_v7();
        let mut state = HostLiveState::initial(room_id, session_id, now());
        assert_eq!(apply_host_live_sample(&mut state, true, 2, 2, now()), None);
        assert_eq!(state.state, HostPresenceState::Unknown);
        assert_eq!(state.consecutive_present, 1);
        assert_eq!(
            apply_host_live_sample(&mut state, true, 2, 2, now()),
            Some(HostLiveAlertKind::HostLiveStarted)
        );
        assert_eq!(state.state, HostPresenceState::HostPresent);
        assert_eq!(state.changed_at, Some(now()));
        assert_eq!(apply_host_live_sample(&mut state, false, 2, 2, now()), None);
        assert_eq!(state.state, HostPresenceState::HostPresent);
        assert_eq!(state.consecutive_absent, 1);
        assert_eq!(apply_host_live_sample(&mut state, true, 2, 2, now()), None);
        assert_eq!(state.consecutive_absent, 0);
        assert_eq!(apply_host_live_sample(&mut state, false, 2, 2, now()), None);
        assert_eq!(
            apply_host_live_sample(&mut state, false, 2, 2, now()),
            Some(HostLiveAlertKind::HostLiveEnded)
        );
        assert_eq!(state.state, HostPresenceState::HostAbsent);
        assert_eq!(apply_host_live_sample(&mut state, false, 2, 2, now()), None);
        assert_eq!(apply_host_live_sample(&mut state, true, 2, 2, now()), None);
        assert_eq!(
            apply_host_live_sample(&mut state, true, 2, 2, now()),
            Some(HostLiveAlertKind::HostLiveStarted)
        );
    }

    #[test]
    fn initial_absence_does_not_emit_an_ended_alert() {
        let mut state = HostLiveState::initial(Uuid::now_v7(), Uuid::now_v7(), now());
        assert_eq!(apply_host_live_sample(&mut state, false, 2, 2, now()), None);
        assert_eq!(state.state, HostPresenceState::Unknown);
        assert_eq!(apply_host_live_sample(&mut state, false, 2, 2, now()), None);
        assert_eq!(state.state, HostPresenceState::HostAbsent);
        assert_eq!(state.changed_at, Some(now()));
    }

    #[test]
    fn any_face_box_is_presence_evidence_without_identity_matching() {
        let face = RawVisualDetection {
            bounds: insight_domain::analytics::NormalizedBox {
                x1: 0.1,
                y1: 0.2,
                x2: 0.4,
                y2: 0.6,
            },
            confidence: 0.9,
        };
        assert_eq!(evidence_from_face_boxes(&[]).face_detections, 0);
        assert!(!evidence_from_face_boxes(&[]).host_present);
        let evidence = evidence_from_face_boxes(std::slice::from_ref(&face));
        assert_eq!(evidence.face_detections, 1);
        assert!(evidence.host_present);
        assert_eq!(evidence.face_boxes, vec![face.bounds]);
        let mut smaller = face.clone();
        smaller.bounds = NormalizedBox {
            x1: 0.5,
            y1: 0.5,
            x2: 0.6,
            y2: 0.6,
        };
        let evidence = evidence_from_face_boxes(&[smaller, face.clone(), face.clone()]);
        assert_eq!(evidence.face_detections, 1);
        assert!(evidence.host_present);
        assert_eq!(evidence.face_boxes, vec![face.bounds]);
        assert!(evidence_from_face_boxes(&[]).face_boxes.is_empty());
    }

    #[test]
    fn notification_retry_delay_is_bounded() {
        assert_eq!(retry_delay(1), chrono::Duration::seconds(5));
        assert_eq!(retry_delay(2), chrono::Duration::seconds(10));
        assert_eq!(retry_delay(20), chrono::Duration::seconds(160));
    }
}
