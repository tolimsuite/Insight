//! Offline segment analysis: frame extraction, vision inference orchestration, and result queries.

use std::sync::Arc;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_domain::analytics::{
    AnalysisDetection, AnalysisSegmentState, AnalysisStatus, DetectionKind, HostFaceProfile,
    HostFaceProfileMetadata, NormalizedBox, VideoAnalysis,
};
use insight_domain::error::DomainError;
use insight_domain::ports::{
    AnalysisRepository, HostFaceRepository, RecordingReadRepository, RecordingStorageError,
    RepositoryError,
};
use insight_domain::recording::{RecordingSegment, RecordingSegmentStatus};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

use crate::query::MonitoringPage;
use crate::storage_settings::StorageRegistry;
use crate::targets::{PageRequest, RoomService, RoomServiceError};

/// A decoded frame sampled from a finalized recording segment.
#[derive(Clone)]
pub struct SampledFrame {
    /// Zero-based sampled frame index.
    pub index: u32,
    /// Timestamp of the frame in recording time.
    pub timestamp: DateTime<Utc>,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Tightly packed RGB8 pixel data.
    pub rgb: Vec<u8>,
}

/// Model identity stored with every detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelDescriptor {
    /// Artifact name.
    pub name: String,
    /// Artifact version.
    pub version: String,
}

/// Model identities used by a vision engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionModels {
    /// Person detector model.
    pub person: ModelDescriptor,
    /// Face detector model.
    pub face: ModelDescriptor,
    /// Face embedding model used for host comparison.
    pub embedding: ModelDescriptor,
}

/// One detected person or face before it is attached to an analysis run.
#[derive(Debug, Clone, PartialEq)]
pub struct RawVisualDetection {
    /// Normalized bounding box in the sampled frame.
    pub bounds: NormalizedBox,
    /// Confidence in the range 0..=1.
    pub confidence: f32,
}

/// One detected face and its embedding, never persisted or logged directly.
#[derive(Clone)]
pub struct DetectedFace {
    /// Normalized bounding box in the sampled frame.
    pub bounds: NormalizedBox,
    /// Confidence in the range 0..=1.
    pub confidence: f32,
    /// Five face landmarks in sampled-frame pixels as x0,y0,...,x4,y4.
    pub landmarks: [f32; 10],
    /// Face embedding produced by the embedding model.
    pub embedding: Vec<f32>,
}

/// Output of the vision engine for one frame.
pub struct FrameAnalysis {
    /// Person detections in the frame.
    pub persons: Vec<RawVisualDetection>,
    /// Face detections with embeddings.
    pub faces: Vec<DetectedFace>,
}

/// Reference face embedding produced from an uploaded host image.
#[derive(Clone)]
pub struct ReferenceFace {
    /// Normalized bounding box in the uploaded image.
    pub bounds: NormalizedBox,
    /// Confidence of the selected face detection.
    pub confidence: f32,
    /// Reference face embedding.
    pub embedding: Vec<f32>,
}

/// Errors returned by vision and frame extraction adapters.
#[derive(Debug, Error)]
pub enum AnalyticsError {
    /// FFmpeg or image decoding could not produce frames.
    #[error("frame extraction failed: {0}")]
    FrameExtraction(String),
    /// An inference backend or pre/post-processing step failed.
    #[error("vision inference failed: {0}")]
    Inference(String),
    /// The host reference image could not produce a usable face embedding.
    #[error("host face enrollment failed: {0}")]
    Enrollment(String),
}

/// Adapter that samples frames from a finalized recording segment.
#[async_trait]
pub trait FrameExtractor: Send + Sync {
    /// Extract up to `max_frames` RGB frames using the given sampling interval.
    async fn extract(
        &self,
        segment: &RecordingSegment,
        segment_bytes: &[u8],
        interval_secs: u32,
        max_frames: u32,
    ) -> Result<Vec<SampledFrame>, AnalyticsError>;
}

/// A live-stream frame source that yields sampled RGB frames until the stream ends.
#[async_trait]
pub trait LiveFrameSource: Send {
    /// Wait for the next sampled frame; `None` means the source ended.
    async fn next_frame(&mut self) -> Result<Option<SampledFrame>, AnalyticsError>;
}

/// Opens a sampling frame source for one live stream URL.
#[async_trait]
pub trait LiveFrameSourceFactory: Send + Sync {
    /// Start sampling a stream at the requested interval.
    async fn open(
        &self,
        stream_url: &str,
        interval_secs: u32,
    ) -> Result<Box<dyn LiveFrameSource>, AnalyticsError>;
}

/// Face-box detector used by the face-only real-time presence path.
///
/// Presence requires only a detected face box; it does not compare identities.
pub trait FaceBoxDetector: Send + Sync {
    /// Detect face boxes in one sampled frame.
    fn detect_face_boxes(
        &self,
        frame: &SampledFrame,
    ) -> Result<Vec<RawVisualDetection>, AnalyticsError>;
}

/// Vision engine used on blocking worker threads.
pub trait VisionEngine: Send + Sync {
    /// Model identities used by this engine.
    fn models(&self) -> &VisionModels;

    /// Detect persons and faces in one sampled frame.
    fn analyze_frame(&self, frame: &SampledFrame) -> Result<FrameAnalysis, AnalyticsError>;

    /// Detect the best face in an uploaded image and embed it for the host reference.
    fn embed_reference_face(
        &self,
        image_bytes: &[u8],
    ) -> Result<Option<ReferenceFace>, AnalyticsError>;
}

/// Options for offline segment analysis.
#[derive(Debug, Clone, Copy)]
pub struct VideoAnalysisOptions {
    /// Sampling interval in seconds.
    pub frame_interval_secs: u32,
    /// Upper bound of frames sampled from a single segment.
    pub max_frames_per_segment: u32,
    /// Cosine similarity threshold for declaring a host face match.
    pub face_similarity_threshold: f32,
}

/// One analysis run and its detections.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoAnalysisDetail {
    /// Aggregate analysis state and counts.
    pub analysis: VideoAnalysis,
    /// Detections produced by the analysis.
    pub detections: Vec<AnalysisDetection>,
}

/// Bounded room backfill request over a recording-time range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisBackfillRequest {
    /// Inclusive start of the segment time window.
    pub from: DateTime<Utc>,
    /// Exclusive end of the segment time window.
    pub to: DateTime<Utc>,
    /// Whether segments whose latest analysis failed should be retried.
    pub retry_failed: bool,
    /// Maximum number of segments selected for this call.
    pub limit: u32,
}

/// One segment that could not be analyzed during a backfill call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisBackfillFailure {
    /// Recording segment identifier.
    pub segment_id: Uuid,
    /// Safe error summary without biometric values.
    pub error: String,
}

/// Outcome of one bounded room analysis backfill call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisBackfillReport {
    /// Room whose segments were backfilled.
    pub room_id: Uuid,
    /// Inclusive start of the requested segment time window.
    pub from: DateTime<Utc>,
    /// Exclusive end of the requested segment time window.
    pub to: DateTime<Utc>,
    /// Whether failed segments were eligible for retry.
    pub retry_failed: bool,
    /// Maximum number of selected segments.
    pub limit: u32,
    /// Number of candidate segments selected for this call.
    pub selected: u32,
    /// Number of analyses that completed.
    pub completed: u32,
    /// Number of analyses that failed during this call.
    pub failed: u32,
    /// Whether the candidate query filled the requested limit.
    pub limit_reached: bool,
    /// Failures in candidate order.
    pub failures: Vec<AnalysisBackfillFailure>,
}

/// Aggregated analysis state for one time bucket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisSummaryBucket {
    /// Bucket start time.
    pub start: DateTime<Utc>,
    /// Bucket end time.
    pub end: DateTime<Utc>,
    /// Ready segments whose clipped start falls in this bucket.
    pub total_segments: u64,
    /// Segments whose latest analysis completed.
    pub analyzed_segments: u64,
    /// Segments whose latest analysis is still running.
    pub running_segments: u64,
    /// Segments whose latest analysis failed.
    pub failed_segments: u64,
    /// Segments with no analysis run.
    pub unanalyzed_segments: u64,
    /// Completed segments with at least one host-face match.
    pub host_present_segments: u64,
    /// Clipped duration covered by host-present completed segments.
    pub host_present_seconds: u64,
}

/// Time-range analysis summary used as host-live evidence, not a generic face count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisSummary {
    /// Room whose recording analyses were summarized.
    pub room_id: Uuid,
    /// Inclusive start of the summary range.
    pub from: DateTime<Utc>,
    /// Exclusive end of the summary range.
    pub to: DateTime<Utc>,
    /// Bucket width in seconds.
    pub bucket_secs: u32,
    /// Ready segments in the range.
    pub total_segments: u64,
    /// Segments whose latest analysis completed.
    pub analyzed_segments: u64,
    /// Segments whose latest analysis is still running.
    pub running_segments: u64,
    /// Segments whose latest analysis failed.
    pub failed_segments: u64,
    /// Segments with no analysis run.
    pub unanalyzed_segments: u64,
    /// Completed segments with at least one host-face match.
    pub host_present_segments: u64,
    /// Clipped duration covered by host-present completed segments.
    pub host_present_seconds: u64,
    /// Per-bucket aggregates in ascending time order.
    pub buckets: Vec<AnalysisSummaryBucket>,
}

/// Errors returned by video-analysis use cases.
#[derive(Debug, Error)]
pub enum VideoAnalysisError {
    /// Pagination or another input failed domain validation.
    #[error(transparent)]
    Invalid(#[from] DomainError),
    /// The requested room does not exist.
    #[error("room not found")]
    RoomNotFound,
    /// The requested segment does not belong to the room or does not exist.
    #[error("recording segment not found")]
    SegmentNotFound,
    /// The segment is not ready for offline analysis or its content is unavailable.
    #[error("recording segment is not ready for analysis")]
    SegmentNotReady,
    /// The requested analysis run does not exist for the room.
    #[error("analysis run not found")]
    AnalysisNotFound,
    /// A backfill or summary time range or bucket width is invalid.
    #[error("{0}")]
    InvalidRange(String),
    /// The enrolled host profile was produced by a different embedding model.
    #[error("host face profile uses a different embedding model")]
    HostFaceModelMismatch,
    /// The uploaded host image did not contain a detectable face.
    #[error("no face was detected in the host reference image")]
    NoFaceDetected,
    /// The persistence layer failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// The recording storage adapter failed.
    #[error(transparent)]
    Storage(#[from] RecordingStorageError),
    /// Frame extraction or vision inference failed.
    #[error(transparent)]
    Analytics(#[from] AnalyticsError),
}

/// Orchestrates offline segment analysis and host-face enrollment.
#[derive(Clone)]
pub struct VideoAnalysisService {
    rooms: Arc<RoomService>,
    recording_read: Arc<dyn RecordingReadRepository>,
    storage: Arc<StorageRegistry>,
    analyses: Arc<dyn AnalysisRepository>,
    host_faces: Arc<dyn HostFaceRepository>,
    frames: Arc<dyn FrameExtractor>,
    vision: Arc<dyn VisionEngine>,
    options: VideoAnalysisOptions,
}

impl VideoAnalysisService {
    /// Create an offline-analysis service from application-owned ports.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        rooms: Arc<RoomService>,
        recording_read: Arc<dyn RecordingReadRepository>,
        storage: Arc<StorageRegistry>,
        analyses: Arc<dyn AnalysisRepository>,
        host_faces: Arc<dyn HostFaceRepository>,
        frames: Arc<dyn FrameExtractor>,
        vision: Arc<dyn VisionEngine>,
        options: VideoAnalysisOptions,
    ) -> Self {
        Self {
            rooms,
            recording_read,
            storage,
            analyses,
            host_faces,
            frames,
            vision,
            options,
        }
    }

    /// Analyze one ready segment on demand and persist the result.
    pub async fn analyze_segment(
        &self,
        room_id: Uuid,
        segment_id: Uuid,
    ) -> Result<VideoAnalysisDetail, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        let segment = self
            .recording_read
            .find_segment(room_id, segment_id)
            .await?
            .ok_or(VideoAnalysisError::SegmentNotFound)?;
        if segment.status != RecordingSegmentStatus::Ready {
            return Err(VideoAnalysisError::SegmentNotReady);
        }
        let run = self
            .recording_read
            .find_run(room_id, segment.run_id)
            .await?
            .ok_or(VideoAnalysisError::SegmentNotReady)?;
        let mut analysis = VideoAnalysis::start(
            room_id,
            run.live_session_id,
            segment.id,
            self.options.frame_interval_secs,
            Utc::now(),
        );
        self.analyses.insert_analysis(&analysis).await?;
        let result = self.perform_analysis(&analysis, &segment).await;
        match result {
            Ok((sampled_frames, detections)) => {
                if let Err(error) = self.analyses.insert_detections(&detections).await {
                    self.fail_analysis(&mut analysis, error.to_string()).await;
                    return Err(error.into());
                }
                let person_detections = detections
                    .iter()
                    .filter(|item| item.kind == DetectionKind::Person)
                    .count() as u32;
                let matched_faces = detections
                    .iter()
                    .filter(|item| item.kind == DetectionKind::Face && item.matched == Some(true))
                    .count() as u32;
                analysis.complete(
                    sampled_frames,
                    person_detections,
                    (detections.len() as u32).saturating_sub(person_detections),
                    matched_faces,
                    Utc::now(),
                );
                if let Err(error) = self.analyses.update_analysis(&analysis).await {
                    return Err(error.into());
                }
                Ok(VideoAnalysisDetail {
                    analysis,
                    detections,
                })
            }
            Err(error) => {
                self.fail_analysis(&mut analysis, error.to_string()).await;
                Err(error)
            }
        }
    }

    /// List analysis runs for a room, newest first.
    pub async fn list_analyses(
        &self,
        room_id: Uuid,
        page: PageRequest,
    ) -> Result<MonitoringPage<VideoAnalysis>, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        let items = self
            .analyses
            .list_analyses(room_id, page.size(), page.offset())
            .await?;
        let total = self.analyses.count_analyses(room_id).await?;
        Ok(MonitoringPage {
            items,
            total,
            page: page.page(),
            size: page.size(),
        })
    }

    /// Load one analysis run and its detections.
    pub async fn get_analysis(
        &self,
        room_id: Uuid,
        analysis_id: Uuid,
    ) -> Result<VideoAnalysisDetail, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        let analysis = self
            .analyses
            .find_analysis(room_id, analysis_id)
            .await?
            .ok_or(VideoAnalysisError::AnalysisNotFound)?;
        let detections = self.analyses.list_detections(analysis_id).await?;
        Ok(VideoAnalysisDetail {
            analysis,
            detections,
        })
    }

    /// Re-analyze up to `request.limit` eligible ready segments for one room.
    ///
    /// Segments without any analysis are always eligible; failed segments are retried
    /// only when `request.retry_failed` is true. Running and completed segments are skipped.
    pub async fn backfill_room(
        &self,
        room_id: Uuid,
        request: AnalysisBackfillRequest,
    ) -> Result<AnalysisBackfillReport, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        validate_analysis_range(request.from, request.to)?;
        if !(1..=100).contains(&request.limit) {
            return Err(VideoAnalysisError::InvalidRange(
                "limit must be between 1 and 100".to_string(),
            ));
        }
        let candidates = self
            .analyses
            .list_backfill_candidates(
                room_id,
                request.from,
                request.to,
                request.retry_failed,
                request.limit,
            )
            .await?;
        let selected = u32::try_from(candidates.len()).unwrap_or(u32::MAX);
        let mut report = AnalysisBackfillReport {
            room_id,
            from: request.from,
            to: request.to,
            retry_failed: request.retry_failed,
            limit: request.limit,
            selected,
            completed: 0,
            failed: 0,
            limit_reached: selected == request.limit,
            failures: Vec::new(),
        };
        for candidate in candidates {
            match self.analyze_segment(room_id, candidate.segment_id).await {
                Ok(_) => report.completed += 1,
                Err(error) => {
                    report.failed += 1;
                    report.failures.push(AnalysisBackfillFailure {
                        segment_id: candidate.segment_id,
                        error: error.to_string(),
                    });
                }
            }
        }
        Ok(report)
    }

    /// Aggregate latest segment analysis states over a time range into fixed buckets.
    ///
    /// Segments are bucketed by clipped start time. A completed segment is counted as
    /// host-present only when at least one face matched this room's enrolled host profile;
    /// this is evidence for whether the host is live, not a generic face count.
    pub async fn summarize_room(
        &self,
        room_id: Uuid,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
        bucket_secs: u32,
    ) -> Result<AnalysisSummary, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        summary_bucket_count(from, to, bucket_secs)?;
        let states = self
            .analyses
            .list_analysis_segment_states(room_id, from, to)
            .await?;
        summarize_segment_states(room_id, from, to, bucket_secs, &states)
    }

    /// Enroll or replace a room host's reference face from an uploaded image.
    pub async fn enroll_host_face(
        &self,
        room_id: Uuid,
        image_bytes: &[u8],
    ) -> Result<HostFaceProfileMetadata, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        if image_bytes.is_empty() {
            return Err(VideoAnalysisError::Analytics(AnalyticsError::Enrollment(
                "host reference image is empty".to_string(),
            )));
        }
        let digest = Sha256::digest(image_bytes);
        let mut image_sha256 = String::with_capacity(digest.len() * 2);
        for byte in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut image_sha256, "{byte:02x}");
        }
        let vision = self.vision.clone();
        let bytes = image_bytes.to_vec();
        let reference = tokio::task::spawn_blocking(move || vision.embed_reference_face(&bytes))
            .await
            .map_err(|error| {
                AnalyticsError::Enrollment(format!("embedding worker failed: {error}"))
            })??
            .ok_or(VideoAnalysisError::NoFaceDetected)?;
        let models = self.vision.models();
        let profile = HostFaceProfile {
            room_id,
            model_name: models.embedding.name.clone(),
            model_version: models.embedding.version.clone(),
            embedding: reference.embedding,
            image_sha256,
            updated_at: Utc::now(),
        };
        self.host_faces.upsert(&profile).await?;
        Ok(HostFaceProfileMetadata::from(&profile))
    }

    /// Return metadata for a room's enrolled host face without exposing its embedding.
    pub async fn get_host_face(
        &self,
        room_id: Uuid,
    ) -> Result<Option<HostFaceProfileMetadata>, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        Ok(self
            .host_faces
            .get(room_id)
            .await?
            .map(|profile| HostFaceProfileMetadata::from(&profile)))
    }

    /// Remove a room's enrolled host face. Returns whether a profile existed.
    pub async fn delete_host_face(&self, room_id: Uuid) -> Result<bool, VideoAnalysisError> {
        self.ensure_room(room_id).await?;
        Ok(self.host_faces.delete(room_id).await?)
    }

    async fn perform_analysis(
        &self,
        analysis: &VideoAnalysis,
        segment: &RecordingSegment,
    ) -> Result<(u32, Vec<AnalysisDetection>), VideoAnalysisError> {
        let target = self.storage.for_segment(segment.storage_profile_id).await?;
        let bytes = target
            .storage
            .get_bytes(&segment.object_key)
            .await?
            .ok_or(VideoAnalysisError::SegmentNotReady)?;
        let models = self.vision.models().clone();
        let host_embedding = match self.host_faces.get(analysis.room_id).await? {
            Some(profile) => {
                if profile.model_name != models.embedding.name
                    || profile.model_version != models.embedding.version
                    || profile.embedding.is_empty()
                {
                    return Err(VideoAnalysisError::HostFaceModelMismatch);
                }
                Some(profile.embedding)
            }
            None => None,
        };
        let frames = self
            .frames
            .extract(
                segment,
                &bytes,
                self.options.frame_interval_secs,
                self.options.max_frames_per_segment,
            )
            .await?;
        if frames.is_empty() {
            return Err(AnalyticsError::FrameExtraction(
                "no frames were sampled from the segment".to_string(),
            )
            .into());
        }
        let sampled_frames = frames.len() as u32;
        let mut detections = Vec::new();
        for frame in frames {
            let frame_index = frame.index;
            let frame_timestamp = frame.timestamp;
            let vision = self.vision.clone();
            let analyzed = tokio::task::spawn_blocking(move || vision.analyze_frame(&frame))
                .await
                .map_err(|error| {
                    AnalyticsError::Inference(format!("inference worker failed: {error}"))
                })??;
            for person in analyzed.persons {
                detections.push(AnalysisDetection {
                    id: Uuid::now_v7(),
                    analysis_id: analysis.id,
                    frame_index,
                    frame_timestamp,
                    kind: DetectionKind::Person,
                    bounds: person.bounds,
                    confidence: person.confidence,
                    model_name: models.person.name.clone(),
                    model_version: models.person.version.clone(),
                    similarity: None,
                    matched: None,
                });
            }
            for face in analyzed.faces {
                let similarity = host_embedding
                    .as_deref()
                    .and_then(|host| cosine_similarity(host, &face.embedding));
                let matched =
                    similarity.map(|value| value >= self.options.face_similarity_threshold);
                detections.push(AnalysisDetection {
                    id: Uuid::now_v7(),
                    analysis_id: analysis.id,
                    frame_index,
                    frame_timestamp,
                    kind: DetectionKind::Face,
                    bounds: face.bounds,
                    confidence: face.confidence,
                    model_name: models.face.name.clone(),
                    model_version: models.face.version.clone(),
                    similarity,
                    matched,
                });
            }
        }
        Ok((sampled_frames, detections))
    }

    async fn fail_analysis(&self, analysis: &mut VideoAnalysis, failure: String) {
        analysis.fail(Utc::now(), failure);
        if let Err(error) = self.analyses.update_analysis(analysis).await {
            tracing::error!(%error, analysis_id = %analysis.id, "failed to persist analysis failure");
        }
    }

    async fn ensure_room(&self, room_id: Uuid) -> Result<(), VideoAnalysisError> {
        match self.rooms.get_room(room_id).await {
            Ok(_) => Ok(()),
            Err(RoomServiceError::NotFound) => Err(VideoAnalysisError::RoomNotFound),
            Err(RoomServiceError::Invalid(error)) => Err(VideoAnalysisError::Invalid(error)),
            Err(RoomServiceError::Repository(error)) => Err(VideoAnalysisError::Repository(error)),
            Err(RoomServiceError::AlreadyExists) => Err(VideoAnalysisError::Repository(
                RepositoryError::InvalidData("unexpected room conflict".to_string()),
            )),
        }
    }
}

fn validate_analysis_range(
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), VideoAnalysisError> {
    if from >= to {
        return Err(VideoAnalysisError::InvalidRange(
            "from must be earlier than to".to_string(),
        ));
    }
    Ok(())
}

fn summary_bucket_count(
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    bucket_secs: u32,
) -> Result<usize, VideoAnalysisError> {
    validate_analysis_range(from, to)?;
    if bucket_secs == 0 {
        return Err(VideoAnalysisError::InvalidRange(
            "bucketSecs must be at least 1".to_string(),
        ));
    }
    let range_ms = to
        .timestamp_millis()
        .checked_sub(from.timestamp_millis())
        .filter(|difference| *difference > 0)
        .ok_or_else(|| VideoAnalysisError::InvalidRange("invalid time range".to_string()))?;
    let bucket_ms = i64::from(bucket_secs) * 1_000;
    let count = range_ms
        .checked_add(bucket_ms - 1)
        .map(|value| value / bucket_ms)
        .ok_or_else(|| VideoAnalysisError::InvalidRange("invalid time range".to_string()))?;
    if count > 1_000 {
        return Err(VideoAnalysisError::InvalidRange(
            "summary range must produce at most 1000 buckets".to_string(),
        ));
    }
    usize::try_from(count)
        .map_err(|_| VideoAnalysisError::InvalidRange("invalid bucket count".to_string()))
}

fn empty_summary_bucket(start: DateTime<Utc>, end: DateTime<Utc>) -> AnalysisSummaryBucket {
    AnalysisSummaryBucket {
        start,
        end,
        total_segments: 0,
        analyzed_segments: 0,
        running_segments: 0,
        failed_segments: 0,
        unanalyzed_segments: 0,
        host_present_segments: 0,
        host_present_seconds: 0,
    }
}

fn summarize_segment_states(
    room_id: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    bucket_secs: u32,
    states: &[AnalysisSegmentState],
) -> Result<AnalysisSummary, VideoAnalysisError> {
    let bucket_count = summary_bucket_count(from, to, bucket_secs)?;
    let bucket_ms = i64::from(bucket_secs) * 1_000;
    let mut buckets = Vec::with_capacity(bucket_count);
    for index in 0..bucket_count {
        let offset_ms = i64::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(bucket_ms))
            .ok_or_else(|| {
                VideoAnalysisError::InvalidRange("bucket offset overflow".to_string())
            })?;
        let start = from + chrono::Duration::milliseconds(offset_ms);
        let end = std::cmp::min(to, start + chrono::Duration::milliseconds(bucket_ms));
        buckets.push(empty_summary_bucket(start, end));
    }
    for state in states {
        let start = state.started_at.max(from);
        let end = state.ended_at.min(to);
        if end <= start {
            continue;
        }
        let offset_ms = (start - from).num_milliseconds().max(0);
        let index = usize::try_from(offset_ms / bucket_ms)
            .unwrap_or(usize::MAX)
            .min(bucket_count - 1);
        let duration_secs =
            u64::try_from((end - start).num_milliseconds().max(0) / 1_000).unwrap_or(0);
        let bucket = &mut buckets[index];
        bucket.total_segments += 1;
        match state.latest_status {
            None => bucket.unanalyzed_segments += 1,
            Some(AnalysisStatus::Running) => bucket.running_segments += 1,
            Some(AnalysisStatus::Failed) => bucket.failed_segments += 1,
            Some(AnalysisStatus::Completed) => {
                bucket.analyzed_segments += 1;
                if state.latest_matched_faces > 0 {
                    bucket.host_present_segments += 1;
                    bucket.host_present_seconds += duration_secs;
                }
            }
        }
    }
    let mut summary = AnalysisSummary {
        room_id,
        from,
        to,
        bucket_secs,
        total_segments: 0,
        analyzed_segments: 0,
        running_segments: 0,
        failed_segments: 0,
        unanalyzed_segments: 0,
        host_present_segments: 0,
        host_present_seconds: 0,
        buckets: Vec::new(),
    };
    for bucket in &buckets {
        summary.total_segments += bucket.total_segments;
        summary.analyzed_segments += bucket.analyzed_segments;
        summary.running_segments += bucket.running_segments;
        summary.failed_segments += bucket.failed_segments;
        summary.unanalyzed_segments += bucket.unanalyzed_segments;
        summary.host_present_segments += bucket.host_present_segments;
        summary.host_present_seconds += bucket.host_present_seconds;
    }
    summary.buckets = buckets;
    Ok(summary)
}

fn cosine_similarity(left: &[f32], right: &[f32]) -> Option<f32> {
    if left.is_empty() || left.len() != right.len() {
        return None;
    }
    let mut dot = 0.0_f32;
    let mut left_norm = 0.0_f32;
    let mut right_norm = 0.0_f32;
    for (a, b) in left.iter().zip(right) {
        if !a.is_finite() || !b.is_finite() {
            return None;
        }
        dot += *a * *b;
        left_norm += *a * *a;
        right_norm += *b * *b;
    }
    let denominator = left_norm.sqrt() * right_norm.sqrt();
    if denominator <= f32::EPSILON {
        return None;
    }
    Some((dot / denominator).clamp(-1.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(seconds, 0).unwrap()
    }

    fn state(
        segment_id: Uuid,
        start: i64,
        end: i64,
        latest_status: Option<AnalysisStatus>,
        latest_matched_faces: u32,
    ) -> AnalysisSegmentState {
        AnalysisSegmentState {
            segment_id,
            started_at: at(start),
            ended_at: at(end),
            latest_status,
            latest_matched_faces,
        }
    }

    #[test]
    fn summary_buckets_host_present_evidence_and_clips_to_range() {
        let from = at(1_900_000_000);
        let to = at(1_900_007_200);
        let states = vec![
            state(
                Uuid::now_v7(),
                1_900_000_100,
                1_900_000_110,
                Some(AnalysisStatus::Completed),
                1,
            ),
            state(
                Uuid::now_v7(),
                1_900_000_200,
                1_900_000_205,
                Some(AnalysisStatus::Completed),
                0,
            ),
            state(Uuid::now_v7(), 1_900_000_300, 1_900_000_308, None, 0),
            state(
                Uuid::now_v7(),
                1_900_000_400,
                1_900_000_407,
                Some(AnalysisStatus::Running),
                0,
            ),
            state(
                Uuid::now_v7(),
                1_900_000_500,
                1_900_000_508,
                Some(AnalysisStatus::Failed),
                0,
            ),
            state(
                Uuid::now_v7(),
                1_900_003_650,
                1_900_003_660,
                Some(AnalysisStatus::Completed),
                2,
            ),
            state(
                Uuid::now_v7(),
                1_899_999_990,
                1_900_000_005,
                Some(AnalysisStatus::Completed),
                1,
            ),
            state(
                Uuid::now_v7(),
                1_900_007_195,
                1_900_007_300,
                Some(AnalysisStatus::Completed),
                1,
            ),
        ];
        let summary = summarize_segment_states(Uuid::nil(), from, to, 3_600, &states).unwrap();
        assert_eq!(summary.buckets.len(), 2);
        assert_eq!(summary.total_segments, 8);
        assert_eq!(summary.analyzed_segments, 5);
        assert_eq!(summary.running_segments, 1);
        assert_eq!(summary.failed_segments, 1);
        assert_eq!(summary.unanalyzed_segments, 1);
        assert_eq!(summary.host_present_segments, 4);
        assert_eq!(summary.host_present_seconds, 30);
        assert_eq!(summary.buckets[0].total_segments, 6);
        assert_eq!(summary.buckets[0].analyzed_segments, 3);
        assert_eq!(summary.buckets[0].host_present_segments, 2);
        assert_eq!(summary.buckets[0].host_present_seconds, 15);
        assert_eq!(summary.buckets[1].total_segments, 2);
        assert_eq!(summary.buckets[1].host_present_segments, 2);
        assert_eq!(summary.buckets[1].host_present_seconds, 15);
    }

    #[test]
    fn summary_rejects_invalid_ranges_and_bucket_explosion() {
        let from = at(1_900_000_000);
        assert!(summary_bucket_count(from, from, 60).is_err());
        assert!(summary_bucket_count(from, at(1_900_000_100), 0).is_err());
        assert!(summary_bucket_count(from, at(1_900_001_001), 1).is_err());
        assert_eq!(
            summary_bucket_count(from, at(1_900_007_200), 3_600).unwrap(),
            2
        );
    }
}
