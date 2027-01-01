//! Danmaku collection supervision, realtime fan-out, XML export, ASS conversion, and statistics.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub mod ass;
pub mod export;
mod paging;
pub mod statistics;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
pub use insight_domain::danmaku::DanmakuMessage;
use insight_domain::ports::DanmakuRepository;
use insight_domain::room::MonitorRoom;
use thiserror::Error;
use tokio::sync::{Mutex, broadcast};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub use ass::{
    DanmakuAssError, DanmakuAssOptions, DanmakuCanvasResolution, DanmakuResolutionMode,
    DanmakuScrollSpeedMode, convert_messages_to_ass, convert_xml_to_ass, convert_xml_to_ass_bytes,
    resolve_canvas_resolution,
};
pub use export::{
    DanmakuExportError, DanmakuXmlExporter, DanmakuXmlFileSegment, export_messages_to_xml,
    import_messages_from_xml, merge_xml_files, merge_xml_files_to_path,
};
pub use insight_domain::danmaku::{
    DANMAKU_OUTAGE_NOTIFY_THRESHOLD, DanmakuConnectionEvent, DanmakuConnectionTracker,
    DanmakuGiftSummary, DanmakuHighlight, DanmakuKind, DanmakuMinuteBucket, DanmakuStatistics,
    DanmakuStatisticsOptions, DanmakuStatsSnapshot, DanmakuWordCount, compute_danmaku_statistics,
    tokenize_danmaku_content,
};
pub use statistics::{DanmakuStatisticsError, DanmakuStatisticsService};

/// A raw chat message returned by a platform danmaku stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDanmaku {
    /// Platform message identifier, when present.
    pub platform_message_id: Option<String>,
    /// Sender display name, when present.
    pub username: Option<String>,
    /// Raw chat message text.
    pub content: String,
    /// When the collector received the message.
    pub received_at: DateTime<Utc>,
}

/// Errors returned by platform danmaku stream adapters.
#[derive(Debug, Error)]
pub enum DanmakuError {
    /// The connection or message decoding failed.
    #[error("danmaku stream failed: {0}")]
    Source(String),
}

/// One active platform danmaku stream.
#[async_trait]
pub trait DanmakuStream: Send {
    /// Wait for the next chat message.
    async fn next(&mut self) -> Result<Option<NewDanmaku>, DanmakuError>;
}

/// Platform-specific connector that starts a danmaku stream for a room.
#[async_trait]
pub trait DanmakuSource: Send + Sync {
    /// Connect to the room's realtime danmaku stream.
    async fn connect(&self, room: &MonitorRoom) -> Result<Box<dyn DanmakuStream>, DanmakuError>;
}

/// In-process fan-out of validated chat messages to WebSocket subscribers.
#[derive(Clone)]
pub struct DanmakuHub {
    sender: broadcast::Sender<DanmakuMessage>,
}

impl DanmakuHub {
    /// Create a hub with room for the specified number of buffered messages.
    pub fn new(capacity: usize) -> Self {
        let (sender, _) = broadcast::channel(capacity.max(1));
        Self { sender }
    }

    /// Subscribe to all fan-out messages.
    pub fn subscribe(&self) -> broadcast::Receiver<DanmakuMessage> {
        self.sender.subscribe()
    }

    /// Publish one validated message to current subscribers.
    pub fn publish(&self, message: &DanmakuMessage) {
        let _ = self.sender.send(message.clone());
    }
}

struct ActiveCollection {
    cancellation: CancellationToken,
    task: JoinHandle<()>,
}

/// Supervises one danmaku collection task per live session.
#[derive(Clone)]
pub struct DanmakuService {
    repository: Arc<dyn DanmakuRepository>,
    source: Arc<dyn DanmakuSource>,
    hub: Arc<DanmakuHub>,
    active: Arc<Mutex<HashMap<Uuid, ActiveCollection>>>,
}

impl DanmakuService {
    /// Create a collection service and shared realtime hub.
    pub fn new(
        repository: Arc<dyn DanmakuRepository>,
        source: Arc<dyn DanmakuSource>,
        hub: Arc<DanmakuHub>,
    ) -> Self {
        Self {
            repository,
            source,
            hub,
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Ensure a collection task is active for a live session.
    pub async fn ensure_collecting(&self, room: &MonitorRoom, live_session_id: Uuid) {
        let mut active = self.active.lock().await;
        if active
            .get(&live_session_id)
            .is_some_and(|collection| !collection.task.is_finished())
        {
            return;
        }
        active.remove(&live_session_id);
        let cancellation = CancellationToken::new();
        let service = self.clone();
        let room = room.clone();
        let task_cancellation = cancellation.clone();
        let task = tokio::spawn(async move {
            service
                .run_session(room, live_session_id, task_cancellation)
                .await;
        });
        active.insert(live_session_id, ActiveCollection { cancellation, task });
    }

    /// Stop collecting danmaku for a live session.
    pub async fn stop_collecting(&self, live_session_id: Uuid) {
        let active = self.active.lock().await.remove(&live_session_id);
        if let Some(active) = active {
            active.cancellation.cancel();
            if let Err(error) = active.task.await {
                tracing::error!(%error, %live_session_id, "danmaku task panicked");
            }
        }
    }

    /// Stop all active collectors during application shutdown.
    pub async fn shutdown(&self) {
        let active = {
            let mut guard = self.active.lock().await;
            guard.drain().map(|(_, active)| active).collect::<Vec<_>>()
        };
        let mut tasks = Vec::new();
        for active in active {
            active.cancellation.cancel();
            tasks.push(active.task);
        }
        for task in tasks {
            if let Err(error) = task.await {
                tracing::error!(%error, "danmaku task panicked");
            }
        }
    }

    async fn run_session(
        self,
        room: MonitorRoom,
        live_session_id: Uuid,
        cancellation: CancellationToken,
    ) {
        loop {
            if cancellation.is_cancelled() {
                break;
            }
            match self.source.connect(&room).await {
                Ok(mut stream) => loop {
                    tokio::select! {
                        _ = cancellation.cancelled() => return,
                        item = stream.next() => match item {
                            Ok(Some(raw)) => {
                                let message = match DanmakuMessage::new(
                                    room.id,
                                    Some(live_session_id),
                                    raw.platform_message_id,
                                    raw.username,
                                    raw.content,
                                    raw.received_at,
                                ) {
                                    Ok(message) => message,
                                    Err(error) => {
                                        tracing::warn!(%error, room_id = %room.id, "danmaku message was rejected");
                                        continue;
                                    }
                                };
                                if let Err(error) = self.repository.insert(&message).await {
                                    tracing::warn!(%error, room_id = %room.id, "danmaku message was not stored");
                                }
                                self.hub.publish(&message);
                            }
                            Ok(None) => break,
                            Err(error) => {
                                tracing::warn!(%error, room_id = %room.id, "danmaku stream failed");
                                break;
                            }
                        }
                    }
                },
                Err(error) => {
                    tracing::warn!(%error, room_id = %room.id, "failed to connect to danmaku stream");
                }
            }
            tokio::select! {
                _ = cancellation.cancelled() => break,
                _ = tokio::time::sleep(Duration::from_secs(3)) => {}
            }
        }
    }
}
