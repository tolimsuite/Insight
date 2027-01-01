//! Persisted workflow task, step run, and progress records.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use super::definition::{TriggerStage, WorkflowDefinition, WorkflowStep};
use super::processor::{ProcessorKind, TimeAnchor};

/// Maximum UTF-8 bytes kept in a step's captured log output.
pub const MAX_STEP_LOG_BYTES: usize = 64 * 1024;
const LOG_TRUNCATION_NOTICE: &str = "[log truncated]\n";
const AUTHORITATIVE_LOG_LIMIT: usize = MAX_STEP_LOG_BYTES - LOG_TRUNCATION_NOTICE.len();

/// Lifecycle state of a workflow task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl TaskStatus {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    /// Parse a stored status.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "running" => Some(Self::Running),
            "succeeded" | "completed" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" | "canceled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// Whether the task has finished executing.
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled)
    }
}

/// Lifecycle state of a single step run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepRunStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
    Skipped,
}

impl StepRunStatus {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Skipped => "skipped",
        }
    }

    /// Parse a stored status.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pending" => Some(Self::Pending),
            "running" => Some(Self::Running),
            "succeeded" | "completed" => Some(Self::Succeeded),
            "failed" => Some(Self::Failed),
            "cancelled" | "canceled" => Some(Self::Cancelled),
            "skipped" => Some(Self::Skipped),
            _ => None,
        }
    }

    /// Whether the step reached a terminal state.
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::Skipped
        )
    }
}

/// Progress snapshot for an entire task.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskProgress {
    pub total_steps: u32,
    pub completed_steps: u32,
    pub failed_steps: u32,
    pub skipped_steps: u32,
    pub running_steps: u32,
    pub pending_steps: u32,
    /// Completed terminal steps as a percentage in `0.0..=100.0`.
    pub percent: f32,
    pub current_step_id: Option<String>,
}

impl TaskProgress {
    /// Initial progress for a task with `total_steps` steps.
    pub fn new(total_steps: u32) -> Self {
        Self {
            total_steps,
            pending_steps: total_steps,
            percent: if total_steps == 0 { 100.0 } else { 0.0 },
            ..Self::default()
        }
    }

    /// Recompute counters from step statuses.
    pub fn recompute(
        &mut self,
        statuses: impl IntoIterator<Item = StepRunStatus>,
        current_step_id: Option<String>,
    ) {
        self.completed_steps = 0;
        self.failed_steps = 0;
        self.skipped_steps = 0;
        self.running_steps = 0;
        self.pending_steps = 0;
        for status in statuses {
            match status {
                StepRunStatus::Pending => self.pending_steps += 1,
                StepRunStatus::Running => self.running_steps += 1,
                StepRunStatus::Succeeded => self.completed_steps += 1,
                StepRunStatus::Failed => self.failed_steps += 1,
                StepRunStatus::Cancelled => self.failed_steps += 1,
                StepRunStatus::Skipped => self.skipped_steps += 1,
            }
        }
        self.percent = if self.total_steps == 0 {
            100.0
        } else {
            let finished = self.completed_steps + self.failed_steps + self.skipped_steps;
            (f32::from(finished as u16) / f32::from(self.total_steps as u16) * 100.0).min(100.0)
        };
        self.current_step_id = current_step_id;
    }
}

/// Progress snapshot reported by a running processor.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StepProgress {
    pub percent: Option<f32>,
    pub bytes_done: Option<u64>,
    pub bytes_total: Option<u64>,
    pub files_done: Option<u64>,
    pub files_total: Option<u64>,
    pub message: Option<String>,
}

/// A file a processor skipped during a step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkippedFile {
    pub path: String,
    pub reason: String,
    pub passed_through: bool,
}

impl SkippedFile {
    /// Construct a skipped-file record.
    pub fn new(path: impl Into<String>, reason: impl Into<String>, passed_through: bool) -> Self {
        Self {
            path: path.into(),
            reason: reason.into(),
            passed_through,
        }
    }
}

/// Context metadata available to processors for placeholders and tags.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TaskMetadata {
    pub streamer_id: Option<String>,
    pub streamer_name: Option<String>,
    pub session_id: Option<String>,
    pub session_title: Option<String>,
    pub platform: Option<String>,
    pub session_start: Option<DateTime<Utc>>,
    pub recipe_id: Option<Uuid>,
    /// Optional session pairing manifest passed as `{manifest_json}`.
    pub manifest: Option<Value>,
    /// Paths generated by the paired-segment stage, kept by delete unless included.
    pub paired_outputs: Vec<String>,
}

impl TaskMetadata {
    /// Resolve the timestamp used by time placeholders for `anchor`.
    pub fn reference_time(&self, anchor: TimeAnchor, job_created: DateTime<Utc>) -> DateTime<Utc> {
        match anchor {
            TimeAnchor::JobCreated => job_created,
            TimeAnchor::SessionStart => self.session_start.unwrap_or(job_created),
        }
    }
}

/// One workflow task persisted in PostgreSQL.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowTask {
    pub id: Uuid,
    pub workflow_id: Option<Uuid>,
    pub workflow_name: String,
    pub stage: TriggerStage,
    pub status: TaskStatus,
    pub room_id: Option<Uuid>,
    pub live_session_id: Option<Uuid>,
    pub recording_segment_id: Option<Uuid>,
    /// Workflow snapshot captured when the task was created.
    pub workflow: WorkflowDefinition,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub progress: TaskProgress,
    pub failure: Option<String>,
    pub metadata: TaskMetadata,
    pub created_at: DateTime<Utc>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
}

impl WorkflowTask {
    /// Create a pending task for a workflow and input files.
    pub fn new(workflow: WorkflowDefinition, inputs: Vec<String>, metadata: TaskMetadata) -> Self {
        let total_steps = workflow.steps.len() as u32;
        Self {
            id: Uuid::now_v7(),
            workflow_id: Some(workflow.id),
            workflow_name: workflow.name.clone(),
            stage: workflow.trigger_stage,
            status: TaskStatus::Pending,
            room_id: None,
            live_session_id: None,
            recording_segment_id: None,
            workflow,
            inputs,
            outputs: Vec::new(),
            progress: TaskProgress::new(total_steps),
            failure: None,
            metadata,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
        }
    }
}

/// One step execution record, covering all retry attempts of that step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRun {
    pub id: Uuid,
    pub task_id: Uuid,
    pub step_id: String,
    pub processor: ProcessorKind,
    pub status: StepRunStatus,
    /// Current or last attempt number (1-based); `0` while pending.
    pub attempt: u32,
    pub inputs: Vec<String>,
    /// Files passed to downstream steps.
    pub outputs: Vec<String>,
    /// Files newly created by the processor.
    pub produced: Vec<String>,
    /// Files removed or moved away by the processor.
    pub removed: Vec<String>,
    pub skipped: Vec<SkippedFile>,
    pub progress: StepProgress,
    pub logs: String,
    pub metadata: Option<Value>,
    pub failure: Option<String>,
    pub reason: Option<String>,
    pub started_at: Option<DateTime<Utc>>,
    pub completed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl StepRun {
    /// Create a pending run for `step`.
    pub fn pending(task_id: Uuid, step: &WorkflowStep, inputs: Vec<String>) -> Self {
        Self {
            id: Uuid::now_v7(),
            task_id,
            step_id: step.id.clone(),
            processor: step.processor,
            status: StepRunStatus::Pending,
            attempt: 0,
            inputs,
            outputs: Vec::new(),
            produced: Vec::new(),
            removed: Vec::new(),
            skipped: Vec::new(),
            progress: StepProgress::default(),
            logs: String::new(),
            metadata: None,
            failure: None,
            reason: None,
            started_at: None,
            completed_at: None,
            created_at: Utc::now(),
        }
    }

    /// Append a log line, keeping the captured output within [`MAX_STEP_LOG_BYTES`].
    pub fn append_log(&mut self, line: &str) {
        if self.logs.ends_with(LOG_TRUNCATION_NOTICE) {
            return;
        }
        let needed = line.len() + 1;
        if self.logs.len() + needed <= MAX_STEP_LOG_BYTES {
            self.logs.push_str(line);
            self.logs.push('\n');
            return;
        }
        let mut boundary = AUTHORITATIVE_LOG_LIMIT.min(self.logs.len());
        while boundary > 0 && !self.logs.is_char_boundary(boundary) {
            boundary -= 1;
        }
        self.logs.truncate(boundary);
        self.logs.push_str(LOG_TRUNCATION_NOTICE);
    }

    /// Append a formatted log line with a level prefix.
    pub fn push_log(&mut self, level: &str, message: &str) {
        self.append_log(&format!("[{level}] {message}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_recomputes_percent_from_terminal_steps() {
        let mut progress = TaskProgress::new(4);
        progress.recompute(
            [
                StepRunStatus::Succeeded,
                StepRunStatus::Running,
                StepRunStatus::Skipped,
                StepRunStatus::Pending,
            ],
            Some("b".into()),
        );
        assert_eq!(progress.completed_steps, 1);
        assert_eq!(progress.running_steps, 1);
        assert_eq!(progress.skipped_steps, 1);
        assert_eq!(progress.pending_steps, 1);
        assert_eq!(progress.percent, 50.0);
        assert_eq!(progress.current_step_id.as_deref(), Some("b"));
    }

    #[test]
    fn empty_task_is_complete() {
        assert_eq!(TaskProgress::new(0).percent, 100.0);
    }

    #[test]
    fn step_logs_are_bounded() {
        let mut run = StepRun::pending(Uuid::now_v7(), &WorkflowStep::default(), Vec::new());
        for index in 0..10_000 {
            run.append_log(&format!("line {index} with some output"));
        }
        assert!(run.logs.len() <= MAX_STEP_LOG_BYTES);
        assert!(run.logs.ends_with(LOG_TRUNCATION_NOTICE));
    }

    #[test]
    fn time_anchor_falls_back_to_job_creation() {
        let created = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let started = DateTime::parse_from_rfc3339("2026-01-02T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let metadata = TaskMetadata {
            session_start: Some(started),
            ..TaskMetadata::default()
        };
        assert_eq!(
            metadata.reference_time(TimeAnchor::JobCreated, created),
            created
        );
        assert_eq!(
            metadata.reference_time(TimeAnchor::SessionStart, created),
            started
        );
        assert_eq!(
            TaskMetadata::default().reference_time(TimeAnchor::SessionStart, created),
            created
        );
    }
}
