//! Stored danmaku XML export and segment merging.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use insight_domain::danmaku::{
    DanmakuMessage, DanmakuXmlError, DanmakuXmlSegment, merge_bilibili_xml_segments,
    parse_bilibili_xml, render_bilibili_xml,
};
use insight_domain::ports::{DanmakuReadRepository, RepositoryError};
use thiserror::Error;
use uuid::Uuid;

use super::paging::load_all_messages;

/// Errors returned while exporting or merging danmaku XML.
#[derive(Debug, Error)]
pub enum DanmakuExportError {
    /// The message repository failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// XML parsing or merging failed.
    #[error(transparent)]
    Xml(#[from] DanmakuXmlError),
    /// Reading a segment XML file failed.
    #[error("failed to read danmaku XML file '{path}': {source}")]
    ReadXmlFile {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// Writing the exported XML file failed.
    #[error("failed to write danmaku XML file '{path}': {source}")]
    WriteXmlFile {
        /// Path that could not be written.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// One segment XML file and its timeline offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DanmakuXmlFileSegment {
    /// Path to a Bilibili-compatible XML file.
    pub path: PathBuf,
    /// Timeline offset of this segment.
    pub offset: Duration,
}

impl DanmakuXmlFileSegment {
    /// Construct a file segment with a timeline offset.
    pub fn new(path: impl Into<PathBuf>, offset: Duration) -> Self {
        Self {
            path: path.into(),
            offset,
        }
    }
}

/// Render stored messages as Bilibili-compatible XML relative to `origin`.
pub fn export_messages_to_xml(messages: &[DanmakuMessage], origin: DateTime<Utc>) -> String {
    render_bilibili_xml(messages, origin)
}

/// Read, merge, and render multiple segment XML files with offsets.
pub async fn merge_xml_files(
    segments: &[DanmakuXmlFileSegment],
) -> Result<String, DanmakuExportError> {
    let mut xml_segments = Vec::with_capacity(segments.len());
    for segment in segments {
        let xml = tokio::fs::read_to_string(&segment.path)
            .await
            .map_err(|source| DanmakuExportError::ReadXmlFile {
                path: segment.path.clone(),
                source,
            })?;
        xml_segments.push(DanmakuXmlSegment::new(
            xml,
            duration_to_millis(segment.offset),
        ));
    }
    Ok(merge_bilibili_xml_segments(&xml_segments)?)
}

/// Merge segment XML files and write the result to `output`.
pub async fn merge_xml_files_to_path(
    segments: &[DanmakuXmlFileSegment],
    output: impl AsRef<Path>,
) -> Result<usize, DanmakuExportError> {
    let merged = merge_xml_files(segments).await?;
    let path = output.as_ref().to_path_buf();
    tokio::fs::write(&path, merged.as_bytes())
        .await
        .map_err(|source| DanmakuExportError::WriteXmlFile {
            path: path.clone(),
            source,
        })?;
    Ok(merged.len())
}

/// Export stored messages for a room/session to XML.
#[derive(Clone)]
pub struct DanmakuXmlExporter {
    repository: Arc<dyn DanmakuReadRepository>,
}

impl DanmakuXmlExporter {
    /// Create an exporter over the supplied read repository.
    pub fn new(repository: Arc<dyn DanmakuReadRepository>) -> Self {
        Self { repository }
    }

    /// Load all messages for a room, optionally restricted to one live session.
    pub async fn load_messages(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
    ) -> Result<Vec<DanmakuMessage>, DanmakuExportError> {
        Ok(load_all_messages(self.repository.as_ref(), room_id, live_session_id).await?)
    }

    /// Export stored messages for a room/session as XML relative to the session start.
    pub async fn export_session_xml(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        session_start: DateTime<Utc>,
    ) -> Result<String, DanmakuExportError> {
        let messages = self.load_messages(room_id, live_session_id).await?;
        Ok(export_messages_to_xml(&messages, session_start))
    }

    /// Export stored messages for a room/session as XML and write them to `path`.
    pub async fn export_session_xml_to_file(
        &self,
        room_id: Uuid,
        live_session_id: Option<Uuid>,
        session_start: DateTime<Utc>,
        path: impl AsRef<Path>,
    ) -> Result<usize, DanmakuExportError> {
        let xml = self
            .export_session_xml(room_id, live_session_id, session_start)
            .await?;
        let path = path.as_ref().to_path_buf();
        tokio::fs::write(&path, xml.as_bytes())
            .await
            .map_err(|source| DanmakuExportError::WriteXmlFile { path, source })?;
        Ok(xml.len())
    }
}

/// Parse an exported XML document back into messages relative to `origin`.
pub fn import_messages_from_xml(
    xml: &str,
    room_id: Uuid,
    live_session_id: Option<Uuid>,
    origin: DateTime<Utc>,
) -> Result<Vec<DanmakuMessage>, DanmakuXmlError> {
    parse_bilibili_xml(xml, room_id, live_session_id, origin)
}

fn duration_to_millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use insight_domain::danmaku::DanmakuKind;
    use std::sync::Mutex;

    struct MemoryMessages {
        messages: Mutex<Vec<DanmakuMessage>>,
    }

    impl MemoryMessages {
        fn new(messages: Vec<DanmakuMessage>) -> Self {
            Self {
                messages: Mutex::new(messages),
            }
        }
    }

    #[async_trait]
    impl DanmakuReadRepository for MemoryMessages {
        async fn list_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
            limit: u32,
            offset: u64,
        ) -> Result<Vec<DanmakuMessage>, RepositoryError> {
            let messages = self.messages.lock().unwrap();
            Ok(messages
                .iter()
                .filter(|message| message.room_id == room_id)
                .filter(|message| {
                    live_session_id.is_none() || message.live_session_id == live_session_id
                })
                .rev()
                .skip(usize::try_from(offset).unwrap_or(usize::MAX))
                .take(limit as usize)
                .cloned()
                .collect())
        }

        async fn count_messages(
            &self,
            room_id: Uuid,
            live_session_id: Option<Uuid>,
        ) -> Result<u64, RepositoryError> {
            let messages = self.messages.lock().unwrap();
            Ok(messages
                .iter()
                .filter(|message| message.room_id == room_id)
                .filter(|message| {
                    live_session_id.is_none() || message.live_session_id == live_session_id
                })
                .count() as u64)
        }
    }

    fn unique_temp_path(suffix: &str) -> PathBuf {
        std::env::temp_dir().join(format!("insight-danmaku-{}-{suffix}", Uuid::now_v7()))
    }

    #[tokio::test]
    async fn exports_and_reimports_session_messages() {
        let room_id = Uuid::now_v7();
        let session_id = Uuid::now_v7();
        let origin = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let chat = DanmakuMessage::new(
            room_id,
            Some(session_id),
            Some("p1".to_string()),
            Some("Alice <A>".to_string()),
            "hello & bye".to_string(),
            origin + chrono::TimeDelta::milliseconds(1500),
        )
        .unwrap()
        .with_sender_id(Some("42".to_string()))
        .unwrap();
        let gift = DanmakuMessage::new_event(
            room_id,
            Some(session_id),
            None,
            Some("Bob".to_string()),
            String::new(),
            origin + chrono::TimeDelta::milliseconds(2500),
            DanmakuKind::Gift,
        )
        .unwrap()
        .with_gift(Some("Rocket".to_string()), Some(2), Some(5000))
        .unwrap();
        let repository = Arc::new(MemoryMessages::new(vec![chat.clone(), gift.clone()]));
        let exporter = DanmakuXmlExporter::new(repository);
        let xml = exporter
            .export_session_xml(room_id, Some(session_id), origin)
            .await
            .unwrap();
        assert!(xml.contains("<d p=\"1.500,1,25,16777215,"));
        assert!(xml.contains("&lt;A&gt;"));
        assert!(xml.contains("<gift ts=\"2.5\""));
        assert!(xml.contains("giftcount=\"2\""));

        let imported = import_messages_from_xml(&xml, room_id, Some(session_id), origin).unwrap();
        assert_eq!(imported.len(), 2);
        assert_eq!(imported[0].content, "hello & bye");
        assert_eq!(imported[0].username.as_deref(), Some("Alice <A>"));
        assert_eq!(imported[0].sender_id.as_deref(), Some("42"));
        assert_eq!(imported[1].kind, DanmakuKind::Gift);
        assert_eq!(imported[1].gift_name.as_deref(), Some("Rocket"));
        assert_eq!(imported[1].price_milli_yuan, Some(5000));

        let path = unique_temp_path("export.xml");
        let written = exporter
            .export_session_xml_to_file(room_id, Some(session_id), origin, &path)
            .await
            .unwrap();
        let contents = tokio::fs::read_to_string(&path).await.unwrap();
        tokio::fs::remove_file(&path).await.unwrap();
        assert_eq!(written, contents.len());
        assert_eq!(contents, xml);
    }

    #[tokio::test]
    async fn merges_segment_files_with_offsets() {
        let first = unique_temp_path("seg0.xml");
        let second = unique_temp_path("seg1.xml");
        tokio::fs::write(
            &first,
            "<i><d p=\"1.000,1,25,16777215,0,0,a,1\" user=\"A\">zero</d></i>",
        )
        .await
        .unwrap();
        tokio::fs::write(
            &second,
            "<i><d p=\"0.500,1,25,16777215,0,0,b,1\" user=\"B\">one</d></i>",
        )
        .await
        .unwrap();
        let merged = merge_xml_files(&[
            DanmakuXmlFileSegment::new(&first, Duration::from_secs(0)),
            DanmakuXmlFileSegment::new(&second, Duration::from_millis(10_000)),
        ])
        .await
        .unwrap();
        tokio::fs::remove_file(&first).await.unwrap();
        tokio::fs::remove_file(&second).await.unwrap();
        let origin = DateTime::<Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let messages = import_messages_from_xml(&merged, Uuid::now_v7(), None, origin).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].content, "zero");
        assert_eq!(
            messages[0].received_at,
            origin + chrono::TimeDelta::milliseconds(1000)
        );
        assert_eq!(messages[1].content, "one");
        assert_eq!(
            messages[1].received_at,
            origin + chrono::TimeDelta::milliseconds(10_500)
        );
    }
}
