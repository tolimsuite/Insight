//! Recording runs and finalized media segments.

use chrono::{DateTime, Utc};
use uuid::Uuid;

/// Lifecycle state of one recorder process attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingRunStatus {
    /// The recorder process is active.
    Running,
    /// The recorder ended cleanly at the end of the live session.
    Completed,
    /// The recorder could not start or exited unexpectedly.
    Failed,
    /// The recorder was left behind by a process restart or lost supervisor.
    Interrupted,
}

impl RecordingRunStatus {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Interrupted => "interrupted",
        }
    }
}

/// One video recording attempt for an open live session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingRun {
    /// Stable run identifier.
    pub id: Uuid,
    /// Room being recorded.
    pub room_id: Uuid,
    /// Live session covered by this run.
    pub live_session_id: Uuid,
    /// When the recorder process started.
    pub started_at: DateTime<Utc>,
    /// When the run ended.
    pub ended_at: Option<DateTime<Utc>>,
    /// Current run state.
    pub status: RecordingRunStatus,
    /// Process exit code, when available.
    pub exit_code: Option<i32>,
    /// Short failure description without secrets.
    pub failure: Option<String>,
}

impl RecordingRun {
    /// Start a new running attempt for a live session.
    pub fn start(room_id: Uuid, live_session_id: Uuid, started_at: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::now_v7(),
            room_id,
            live_session_id,
            started_at,
            ended_at: None,
            status: RecordingRunStatus::Running,
            exit_code: None,
            failure: None,
        }
    }

    /// Mark this run finished and record its outcome.
    pub fn finish(
        &mut self,
        status: RecordingRunStatus,
        ended_at: DateTime<Utc>,
        exit_code: Option<i32>,
        failure: Option<String>,
    ) {
        self.status = status;
        self.ended_at = Some(ended_at.max(self.started_at));
        self.exit_code = exit_code;
        self.failure = failure;
    }
}

/// Upload state of one finalized segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordingSegmentStatus {
    /// The file is finalized locally and has not been uploaded yet.
    Pending,
    /// The object is durably stored and its metadata is verified.
    Ready,
    /// All bounded upload attempts failed; the local file is retained.
    Failed,
    /// Retention has marked the finalized object for deletion and a deletion attempt is owned or due.
    Deleting,
    /// The object and any local spool file were deleted; metadata remains as a tombstone.
    Deleted,
}

impl RecordingSegmentStatus {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Ready => "ready",
            Self::Failed => "failed",
            Self::Deleting => "deleting",
            Self::Deleted => "deleted",
        }
    }
}

/// One finalized video segment and its object-storage metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordingSegment {
    /// Stable segment identifier.
    pub id: Uuid,
    /// Recording run that produced the segment.
    pub run_id: Uuid,
    /// Zero-based order within the run.
    pub sequence: u32,
    /// Server-generated object key.
    pub object_key: String,
    /// Object-storage bucket name stored with the object metadata.
    pub bucket: String,
    /// Immutable object-storage profile used to upload and read this segment.
    ///
    /// `None` identifies segments written with the startup environment configuration before
    /// the first persisted storage profile was saved.
    pub storage_profile_id: Option<Uuid>,
    /// MIME type of the finalized media object.
    pub content_type: String,
    /// Size of the object when known.
    pub byte_size: Option<u64>,
    /// Hex SHA-256 checksum when known.
    pub sha256: Option<String>,
    /// Segment start timestamp.
    pub started_at: DateTime<Utc>,
    /// Segment end timestamp.
    pub ended_at: DateTime<Utc>,
    /// Upload lifecycle state.
    pub status: RecordingSegmentStatus,
    /// Last upload failure, if any.
    pub failure: Option<String>,
    /// Number of upload attempts made so far.
    pub attempts: u32,
    /// When the object became ready.
    pub uploaded_at: Option<DateTime<Utc>>,
    /// Number of retention deletion attempts started.
    pub deletion_attempts: u32,
    /// Last retention deletion failure, retained until a retry succeeds.
    pub deletion_failure: Option<String>,
    /// When retention first marked this segment for deletion.
    pub deletion_started_at: Option<DateTime<Utc>>,
    /// When deletion completed and the metadata became a tombstone.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl RecordingSegment {
    /// Create a pending segment discovered from the recorder's segment list.
    #[allow(clippy::too_many_arguments)]
    pub fn pending(
        run_id: Uuid,
        sequence: u32,
        object_key: String,
        bucket: String,
        content_type: String,
        started_at: DateTime<Utc>,
        ended_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            run_id,
            sequence,
            object_key,
            bucket,
            storage_profile_id: None,
            content_type,
            byte_size: None,
            sha256: None,
            started_at,
            ended_at,
            status: RecordingSegmentStatus::Pending,
            failure: None,
            attempts: 0,
            uploaded_at: None,
            deletion_attempts: 0,
            deletion_failure: None,
            deletion_started_at: None,
            deleted_at: None,
        }
    }
}
