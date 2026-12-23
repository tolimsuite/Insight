//! Offline video-analysis runs, frame detections, and host face profiles.

use std::fmt;

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Lifecycle state of one offline segment analysis attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisStatus {
    /// Models are currently processing sampled frames.
    Running,
    /// All sampled frames were analyzed and detections were stored.
    Completed,
    /// Frame extraction, inference, or persistence failed.
    Failed,
}

impl AnalysisStatus {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
        }
    }
}

/// Kind of detected object stored for one sampled frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectionKind {
    /// A person bounding box from the person detector.
    Person,
    /// A face bounding box from the face detector.
    Face,
}

impl DetectionKind {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Face => "face",
        }
    }
}

/// Bounding box normalized to the source frame's width and height.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct NormalizedBox {
    /// Left edge in the range 0..=1.
    pub x1: f32,
    /// Top edge in the range 0..=1.
    pub y1: f32,
    /// Right edge in the range 0..=1.
    pub x2: f32,
    /// Bottom edge in the range 0..=1.
    pub y2: f32,
}

/// One offline analysis attempt over a finalized recording segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoAnalysis {
    /// Stable analysis identifier.
    pub id: Uuid,
    /// Room whose recording is being analyzed.
    pub room_id: Uuid,
    /// Live session that produced the recording.
    pub live_session_id: Uuid,
    /// Finalized recording segment being analyzed.
    pub segment_id: Uuid,
    /// Current analysis state.
    pub status: AnalysisStatus,
    /// Sampling interval in seconds requested for this analysis.
    pub frame_interval_secs: u32,
    /// Number of frames sampled for this analysis.
    pub sampled_frames: u32,
    /// Number of person detections persisted.
    pub person_detections: u32,
    /// Number of face detections persisted.
    pub face_detections: u32,
    /// Number of face detections matched to the room host profile.
    pub matched_faces: u32,
    /// When the analysis started.
    pub started_at: DateTime<Utc>,
    /// When the analysis reached a terminal state.
    pub completed_at: Option<DateTime<Utc>>,
    /// Short failure description without biometric data.
    pub failure: Option<String>,
}

impl VideoAnalysis {
    /// Start a new running analysis for a recording segment.
    pub fn start(
        room_id: Uuid,
        live_session_id: Uuid,
        segment_id: Uuid,
        frame_interval_secs: u32,
        started_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            segment_id,
            status: AnalysisStatus::Running,
            frame_interval_secs,
            sampled_frames: 0,
            person_detections: 0,
            face_detections: 0,
            matched_faces: 0,
            started_at,
            completed_at: None,
            failure: None,
        }
    }

    /// Finish the analysis with aggregate counts.
    pub fn complete(
        &mut self,
        sampled_frames: u32,
        person_detections: u32,
        face_detections: u32,
        matched_faces: u32,
        completed_at: DateTime<Utc>,
    ) {
        self.status = AnalysisStatus::Completed;
        self.sampled_frames = sampled_frames;
        self.person_detections = person_detections;
        self.face_detections = face_detections;
        self.matched_faces = matched_faces;
        self.completed_at = Some(completed_at.max(self.started_at));
        self.failure = None;
    }

    /// Mark the analysis failed without exposing biometric values in the failure text.
    pub fn fail(&mut self, completed_at: DateTime<Utc>, failure: String) {
        self.status = AnalysisStatus::Failed;
        self.completed_at = Some(completed_at.max(self.started_at));
        self.failure = Some(failure);
    }
}

/// One stored person or face detection from a sampled frame.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisDetection {
    /// Stable detection identifier.
    pub id: Uuid,
    /// Analysis run that produced this detection.
    pub analysis_id: Uuid,
    /// Zero-based sampled frame index.
    pub frame_index: u32,
    /// Timestamp of the sampled frame within the recording.
    pub frame_timestamp: DateTime<Utc>,
    /// Kind of detection.
    pub kind: DetectionKind,
    /// Normalized bounding box.
    pub bounds: NormalizedBox,
    /// Model confidence in the range 0..=1.
    pub confidence: f32,
    /// Model artifact name.
    pub model_name: String,
    /// Model artifact version.
    pub model_version: String,
    /// Cosine similarity to the room host face, for face detections when a profile exists.
    pub similarity: Option<f32>,
    /// Whether the face similarity passed the configured threshold.
    pub matched: Option<bool>,
}

/// Latest analysis state for one ready recording segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisSegmentState {
    /// Recording segment identifier.
    pub segment_id: Uuid,
    /// Segment start time.
    pub started_at: DateTime<Utc>,
    /// Segment end time.
    pub ended_at: DateTime<Utc>,
    /// Status of the most recent analysis run, when any.
    pub latest_status: Option<AnalysisStatus>,
    /// Host-matched face detections in the most recent run.
    pub latest_matched_faces: u32,
}

/// A room host's reference face embedding and its model identity.
#[derive(Clone, PartialEq)]
pub struct HostFaceProfile {
    /// Room whose host this profile describes.
    pub room_id: Uuid,
    /// Embedding model name.
    pub model_name: String,
    /// Embedding model version.
    pub model_version: String,
    /// Reference face embedding. This is sensitive biometric data and must not be logged or exposed.
    pub embedding: Vec<f32>,
    /// SHA-256 of the uploaded reference image.
    pub image_sha256: String,
    /// Last profile update time.
    pub updated_at: DateTime<Utc>,
}

impl fmt::Debug for HostFaceProfile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HostFaceProfile")
            .field("room_id", &self.room_id)
            .field("model_name", &self.model_name)
            .field("model_version", &self.model_version)
            .field("embedding_len", &self.embedding.len())
            .field("image_sha256", &self.image_sha256)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

/// Non-biometric metadata for an enrolled host face.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFaceProfileMetadata {
    /// Room whose host this profile describes.
    pub room_id: Uuid,
    /// Embedding model name.
    pub model_name: String,
    /// Embedding model version.
    pub model_version: String,
    /// Number of embedding dimensions.
    pub dimensions: usize,
    /// SHA-256 of the uploaded reference image.
    pub image_sha256: String,
    /// Last profile update time.
    pub updated_at: DateTime<Utc>,
}

impl From<&HostFaceProfile> for HostFaceProfileMetadata {
    fn from(profile: &HostFaceProfile) -> Self {
        Self {
            room_id: profile.room_id,
            model_name: profile.model_name.clone(),
            model_version: profile.model_version.clone(),
            dimensions: profile.embedding.len(),
            image_sha256: profile.image_sha256.clone(),
            updated_at: profile.updated_at,
        }
    }
}
