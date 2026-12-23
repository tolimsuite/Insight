//! Scheduling loops for recurring monitoring work.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use insight_application::alerts::HostLiveService;
use insight_application::danmaku::DanmakuService;
use insight_application::monitoring::{MonitoringOutcome, MonitoringService};
use insight_application::recording::RecordingService;
use insight_application::targets::RoomService;
use insight_domain::ports::LiveStatusProbe;
use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

/// Polls enabled rooms on their individual intervals.
#[derive(Clone)]
pub struct MonitoringScheduler {
    rooms: Arc<RoomService>,
    monitoring: Arc<MonitoringService>,
    probe: Arc<dyn LiveStatusProbe>,
    scan_interval: Duration,
    max_concurrent_polls: usize,
    recording: Option<Arc<RecordingService>>,
    danmaku: Option<Arc<DanmakuService>>,
    host_live: Option<Arc<HostLiveService>>,
    host_live_notification_interval: Duration,
}

impl MonitoringScheduler {
    /// Create a scheduler for all enabled rooms.
    pub fn new(
        rooms: Arc<RoomService>,
        monitoring: Arc<MonitoringService>,
        probe: Arc<dyn LiveStatusProbe>,
        scan_interval: Duration,
        max_concurrent_polls: usize,
    ) -> Self {
        Self {
            rooms,
            monitoring,
            probe,
            scan_interval,
            max_concurrent_polls,
            recording: None,
            danmaku: None,
            host_live: None,
            host_live_notification_interval: Duration::from_secs(5),
        }
    }

    /// Attach recording supervision for live sessions.
    pub fn with_recording(mut self, recording: Arc<RecordingService>) -> Self {
        self.recording = Some(recording);
        self
    }

    /// Attach realtime danmaku collection for live sessions.
    pub fn with_danmaku(mut self, danmaku: Arc<DanmakuService>) -> Self {
        self.danmaku = Some(danmaku);
        self
    }

    /// Attach real-time host-live sampling and webhook dispatch for live sessions.
    pub fn with_host_live(
        mut self,
        host_live: Arc<HostLiveService>,
        scan_interval: Duration,
    ) -> Self {
        self.host_live = Some(host_live);
        self.host_live_notification_interval = scan_interval;
        self
    }

    /// Run until the cancellation token is triggered.
    pub async fn run(self, cancellation: CancellationToken) {
        let notification_task = self.host_live.as_ref().map(|host_live| {
            let host_live = Arc::clone(host_live);
            let token = cancellation.clone();
            let interval = self.host_live_notification_interval;
            tokio::spawn(async move {
                loop {
                    host_live.dispatch_due_notifications(Utc::now()).await;
                    tokio::select! {
                        _ = token.cancelled() => break,
                        _ = tokio::time::sleep(interval) => {}
                    }
                }
            })
        });
        let mut due: HashMap<Uuid, Instant> = HashMap::new();
        let mut tasks: JoinSet<()> = JoinSet::new();
        let semaphore = Arc::new(tokio::sync::Semaphore::new(self.max_concurrent_polls));

        loop {
            if cancellation.is_cancelled() {
                break;
            }

            match self.rooms.list_enabled_rooms().await {
                Ok(rooms) => {
                    let now = Instant::now();
                    let enabled: HashSet<Uuid> = rooms.iter().map(|room| room.id).collect();
                    due.retain(|room_id, _| enabled.contains(room_id));
                    for room in rooms {
                        let next_due = *due.entry(room.id).or_insert(now);
                        if next_due > now {
                            continue;
                        }
                        due.insert(
                            room.id,
                            now + Duration::from_secs(u64::from(room.poll_interval_secs)),
                        );
                        let monitoring = self.monitoring.clone();
                        let probe = self.probe.clone();
                        let recording = self.recording.clone();
                        let danmaku = self.danmaku.clone();
                        let host_live = self.host_live.clone();
                        let semaphore = semaphore.clone();
                        let token = cancellation.clone();
                        tasks.spawn(async move {
                            let Ok(_permit) = semaphore.acquire_owned().await else {
                                return;
                            };
                            if token.is_cancelled() {
                                return;
                            }
                            let observed_at = Utc::now();
                            let observation = match probe.probe(&room).await {
                                Ok(observation) => observation,
                                Err(error) => {
                                    tracing::warn!(
                                        room_id = %room.id,
                                        %error,
                                        "live status probe failed"
                                    );
                                    return;
                                }
                            };
                            match monitoring
                                .observe_room(&room, observation, observed_at)
                                .await
                            {
                                Ok(MonitoringOutcome::Started { session_id }) => {
                                    if let Some(recording) = &recording {
                                        recording.ensure_recording(&room, session_id).await;
                                    }
                                    if let Some(danmaku) = &danmaku {
                                        danmaku.ensure_collecting(&room, session_id).await;
                                    }
                                    if let Some(host_live) = &host_live {
                                        host_live.ensure_monitoring(&room, session_id).await;
                                    }
                                    tracing::info!(
                                        room_id = %room.id,
                                        %session_id,
                                        "live session started"
                                    );
                                }
                                Ok(MonitoringOutcome::Continued { session_id }) => {
                                    if let Some(recording) = &recording {
                                        recording.ensure_recording(&room, session_id).await;
                                    }
                                    if let Some(danmaku) = &danmaku {
                                        danmaku.ensure_collecting(&room, session_id).await;
                                    }
                                    if let Some(host_live) = &host_live {
                                        host_live.ensure_monitoring(&room, session_id).await;
                                    }
                                    tracing::debug!(room_id = %room.id, %session_id, "live session continued");
                                }
                                Ok(MonitoringOutcome::Ended { session_id }) => {
                                    if let Some(recording) = &recording {
                                        recording.stop_recording(session_id).await;
                                    }
                                    if let Some(danmaku) = &danmaku {
                                        danmaku.stop_collecting(session_id).await;
                                    }
                                    if let Some(host_live) = &host_live {
                                        host_live.session_ended(&room, session_id).await;
                                    }
                                    tracing::info!(
                                        room_id = %room.id,
                                        %session_id,
                                        "live session ended"
                                    );
                                }
                                Ok(outcome) => {
                                    tracing::debug!(room_id = %room.id, ?outcome, "room observed");
                                }
                                Err(error) => {
                                    tracing::warn!(
                                        room_id = %room.id,
                                        %error,
                                        "room observation was not recorded"
                                    );
                                }
                            }
                        });
                    }
                }
                Err(error) => {
                    tracing::error!(%error, "failed to list enabled rooms for monitoring");
                }
            }

            while let Some(result) = tasks.try_join_next() {
                if let Err(error) = result
                    && error.is_panic()
                {
                    tracing::error!(%error, "room monitoring task panicked");
                }
            }

            tokio::select! {
                _ = cancellation.cancelled() => break,
                _ = tokio::time::sleep(self.scan_interval) => {}
            }
        }

        tasks.abort_all();
        while let Some(result) = tasks.join_next().await {
            if let Err(error) = result
                && error.is_panic()
            {
                tracing::error!(%error, "room monitoring task panicked");
            }
        }
        if let Some(host_live) = &self.host_live {
            host_live.shutdown().await;
        }
        if let Some(notification_task) = notification_task {
            notification_task.abort();
            let _ = notification_task.await;
        }
        tracing::info!("monitoring scheduler stopped");
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use async_trait::async_trait;
    use chrono::DateTime;
    use insight_application::monitoring::MonitoringService;
    use insight_domain::platform::Platform;
    use insight_domain::ports::{
        LiveStatusProbe, LiveStatusProbeError, MonitoringRepository, RepositoryError,
        RoomRepository,
    };
    use insight_domain::room::{MonitorRoom, NewMonitorRoom};
    use insight_domain::session::{LiveRoomObservation, LiveSession, LiveStatus};
    use insight_domain::snapshot::RoomSnapshot;
    use tokio_util::sync::CancellationToken;
    use uuid::Uuid;

    use super::*;

    struct FixedRoomRepository {
        rooms: Vec<MonitorRoom>,
    }

    #[async_trait]
    impl RoomRepository for FixedRoomRepository {
        async fn insert(&self, _: &MonitorRoom) -> Result<(), RepositoryError> {
            Ok(())
        }

        async fn find_by_id(&self, _: Uuid) -> Result<Option<MonitorRoom>, RepositoryError> {
            Ok(None)
        }

        async fn list(&self, limit: u32, offset: u64) -> Result<Vec<MonitorRoom>, RepositoryError> {
            Ok(self
                .rooms
                .iter()
                .skip(offset as usize)
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn list_enabled(&self) -> Result<Vec<MonitorRoom>, RepositoryError> {
            Ok(self
                .rooms
                .iter()
                .filter(|room| room.enabled)
                .cloned()
                .collect())
        }

        async fn count(&self) -> Result<u64, RepositoryError> {
            Ok(self.rooms.len() as u64)
        }

        async fn update(&self, _: &MonitorRoom) -> Result<bool, RepositoryError> {
            Ok(false)
        }

        async fn delete(&self, _: Uuid) -> Result<bool, RepositoryError> {
            Ok(false)
        }
    }

    #[derive(Default)]
    struct CountingMonitoringRepository {
        snapshots: AtomicUsize,
    }

    #[async_trait]
    impl MonitoringRepository for CountingMonitoringRepository {
        async fn find_open_session(&self, _: Uuid) -> Result<Option<LiveSession>, RepositoryError> {
            Ok(None)
        }

        async fn insert_session(&self, _: &LiveSession) -> Result<(), RepositoryError> {
            Ok(())
        }

        async fn update_session(&self, _: &LiveSession) -> Result<(), RepositoryError> {
            Ok(())
        }

        async fn insert_snapshot(&self, _: &RoomSnapshot) -> Result<(), RepositoryError> {
            self.snapshots.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[derive(Default)]
    struct CountingProbe {
        calls: AtomicUsize,
    }

    #[async_trait]
    impl LiveStatusProbe for CountingProbe {
        async fn probe(
            &self,
            _: &MonitorRoom,
        ) -> Result<LiveRoomObservation, LiveStatusProbeError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(LiveRoomObservation {
                status: LiveStatus::Offline,
                viewer_count: None,
            })
        }
    }

    #[tokio::test(start_paused = true)]
    async fn polls_an_enabled_room_on_its_configured_interval() {
        let now = DateTime::from_timestamp(1_790_000_000, 0).expect("valid timestamp");
        let room = MonitorRoom::create(NewMonitorRoom::new(Platform::Douyin, "123", 2), now)
            .expect("room is valid");
        let room_service = Arc::new(RoomService::new(Arc::new(FixedRoomRepository {
            rooms: vec![room],
        })));
        let monitoring_repository = Arc::new(CountingMonitoringRepository::default());
        let monitoring = Arc::new(MonitoringService::new(monitoring_repository.clone()));
        let probe = Arc::new(CountingProbe::default());
        let scheduler = MonitoringScheduler::new(
            room_service,
            monitoring,
            probe.clone(),
            Duration::from_secs(1),
            4,
        );
        let cancellation = CancellationToken::new();
        let task = tokio::spawn(scheduler.run(cancellation.child_token()));

        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert_eq!(probe.calls.load(Ordering::SeqCst), 1);

        tokio::time::sleep(Duration::from_millis(1_100)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert_eq!(probe.calls.load(Ordering::SeqCst), 1);

        tokio::time::sleep(Duration::from_millis(1_000)).await;
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert_eq!(probe.calls.load(Ordering::SeqCst), 2);
        assert_eq!(monitoring_repository.snapshots.load(Ordering::SeqCst), 2);

        cancellation.cancel();
        task.await.expect("scheduler task does not panic");
    }
}
