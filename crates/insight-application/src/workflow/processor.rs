//! Processor port and execution context for workflow steps.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use thiserror::Error;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use insight_domain::workflow::{
    ProcessorKind, SkippedFile, StepProgress, TaskMetadata, TriggerStage,
};

/// Log level emitted by a processor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepLogLevel {
    Debug,
    Info,
    Warn,
    Error,
}

impl StepLogLevel {
    /// Short uppercase prefix used in persisted logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
        }
    }
}

/// Event sent from a running processor to the DAG executor.
#[derive(Debug, Clone)]
pub enum StepEvent {
    Log {
        level: StepLogLevel,
        message: String,
    },
    Progress(StepProgress),
}

/// Input passed to a processor for one step attempt.
#[derive(Debug, Clone)]
pub struct ProcessRequest {
    pub task_id: Uuid,
    pub workflow_id: Uuid,
    pub stage: TriggerStage,
    pub step_id: String,
    pub processor: ProcessorKind,
    pub config: Value,
    pub inputs: Vec<String>,
    pub metadata: TaskMetadata,
    pub created_at: DateTime<Utc>,
    pub room_id: Option<Uuid>,
    pub live_session_id: Option<Uuid>,
    pub recording_segment_id: Option<Uuid>,
}

/// Per-attempt context for emitting logs, progress, and cancellation checks.
#[derive(Clone)]
pub struct ProcessContext {
    pub task_id: Uuid,
    pub step_id: String,
    pub attempt: u32,
    cancellation: CancellationToken,
    events: mpsc::Sender<StepEvent>,
}

impl ProcessContext {
    /// Create a context backed by an event channel and cancellation token.
    pub fn new(
        task_id: Uuid,
        step_id: impl Into<String>,
        attempt: u32,
        cancellation: CancellationToken,
        events: mpsc::Sender<StepEvent>,
    ) -> Self {
        Self {
            task_id,
            step_id: step_id.into(),
            attempt,
            cancellation,
            events,
        }
    }

    /// Emit a log line without blocking when the event channel is full.
    pub fn log(&self, level: StepLogLevel, message: impl Into<String>) {
        let _ = self.events.try_send(StepEvent::Log {
            level,
            message: message.into(),
        });
    }

    /// Emit a debug log line.
    pub fn debug(&self, message: impl Into<String>) {
        self.log(StepLogLevel::Debug, message);
    }

    /// Emit an info log line.
    pub fn info(&self, message: impl Into<String>) {
        self.log(StepLogLevel::Info, message);
    }

    /// Emit a warning log line.
    pub fn warn(&self, message: impl Into<String>) {
        self.log(StepLogLevel::Warn, message);
    }

    /// Emit an error log line.
    pub fn error(&self, message: impl Into<String>) {
        self.log(StepLogLevel::Error, message);
    }

    /// Report step progress without blocking.
    pub fn report_progress(&self, progress: StepProgress) {
        let _ = self.events.try_send(StepEvent::Progress(progress));
    }

    /// Whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancellation.is_cancelled()
    }

    /// The cancellation token observed by the processor.
    pub fn cancellation(&self) -> &CancellationToken {
        &self.cancellation
    }
}

/// Result of a successful processor run.
#[derive(Debug, Clone, Default)]
pub struct ProcessOutcome {
    /// Files handed to downstream steps.
    pub outputs: Vec<String>,
    /// Files newly created by this step.
    pub produced: Vec<String>,
    /// Local files removed or moved away by this step.
    pub removed: Vec<String>,
    /// Files skipped with reasons.
    pub skipped: Vec<SkippedFile>,
    pub input_size_bytes: Option<u64>,
    pub output_size_bytes: Option<u64>,
    /// Extra observability metadata persisted as JSONB.
    pub metadata: Option<Value>,
}

impl ProcessOutcome {
    /// Outcome for a step that passes all inputs through unchanged.
    pub fn passthrough(inputs: &[String]) -> Self {
        Self {
            outputs: inputs.to_vec(),
            ..Self::default()
        }
    }
}

/// Processor failure categories.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProcessError {
    #[error("invalid step configuration: {0}")]
    InvalidConfig(String),
    #[error("missing input: {0}")]
    MissingInput(String),
    #[error("required tool is unavailable: {0}")]
    ToolUnavailable(String),
    #[error("non-retryable processing failure: {0}")]
    NonRetryable(String),
    #[error("step was cancelled")]
    Cancelled,
    #[error("step timed out")]
    TimedOut,
    #[error("processing failed: {0}")]
    Failed(String),
}

impl ProcessError {
    /// Whether retrying the same step with the same inputs may succeed.
    pub fn is_retryable(&self) -> bool {
        !matches!(
            self,
            Self::InvalidConfig(_)
                | Self::MissingInput(_)
                | Self::ToolUnavailable(_)
                | Self::NonRetryable(_)
                | Self::Cancelled
        )
    }
}

/// Port implemented by infrastructure adapters that execute processors.
#[async_trait]
pub trait StepProcessor: Send + Sync {
    /// Execute one step attempt.
    async fn process(
        &self,
        request: &ProcessRequest,
        context: &ProcessContext,
    ) -> Result<ProcessOutcome, ProcessError>;
}
