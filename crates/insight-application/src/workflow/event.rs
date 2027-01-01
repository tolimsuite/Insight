//! Workflow lifecycle events for notification and outbox hooks.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use insight_domain::workflow::TriggerStage;

/// Kind of workflow lifecycle event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowEventKind {
    TaskQueued,
    TaskStarted,
    StepStarted,
    StepRetried,
    StepProgress,
    StepCompleted,
    StepSkipped,
    StepFailed,
    TaskProgress,
    TaskCompleted,
    TaskFailed,
    TaskCancelled,
}

/// One workflow event delivered to an event hook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkflowEvent {
    pub kind: WorkflowEventKind,
    pub task_id: Uuid,
    pub workflow_id: Uuid,
    pub stage: TriggerStage,
    pub step_id: Option<String>,
    pub attempt: Option<u32>,
    pub message: Option<String>,
    pub occurred_at: DateTime<Utc>,
}

impl WorkflowEvent {
    /// Construct an event for `task_id` at the current time.
    pub fn new(
        kind: WorkflowEventKind,
        task_id: Uuid,
        workflow_id: Uuid,
        stage: TriggerStage,
    ) -> Self {
        Self {
            kind,
            task_id,
            workflow_id,
            stage,
            step_id: None,
            attempt: None,
            message: None,
            occurred_at: Utc::now(),
        }
    }

    /// Attach the step identifier.
    pub fn with_step(mut self, step_id: impl Into<String>) -> Self {
        self.step_id = Some(step_id.into());
        self
    }

    /// Attach the attempt number.
    pub fn with_attempt(mut self, attempt: u32) -> Self {
        self.attempt = Some(attempt);
        self
    }

    /// Attach a short message.
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }
}

/// Sink for workflow lifecycle events. Implementations may enqueue outbox rows
/// or trigger notifications later; the default implementation does nothing.
#[async_trait]
pub trait WorkflowEventHook: Send + Sync {
    /// Record one event.
    async fn record(&self, _event: &WorkflowEvent) {}
}

/// Event hook that discards every event.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopWorkflowEventHook;

#[async_trait]
impl WorkflowEventHook for NoopWorkflowEventHook {}
