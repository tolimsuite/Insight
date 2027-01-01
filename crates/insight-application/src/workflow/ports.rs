//! Repository port, task list filters, and service errors.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use thiserror::Error;
use uuid::Uuid;

use insight_domain::ports::RepositoryError;
use insight_domain::workflow::{
    OperationPreset, Recipe, RecipeValidationError, StepRun, TaskStatus, TriggerStage,
    WorkflowDefinition, WorkflowTask, WorkflowValidationError,
};

/// Filter for listing persisted workflow tasks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TaskListFilter {
    pub workflow_id: Option<Uuid>,
    pub status: Option<TaskStatus>,
    pub stage: Option<TriggerStage>,
}

/// Persistence port for workflows, presets, recipes, tasks, and step runs.
#[async_trait]
pub trait WorkflowRepository: Send + Sync {
    /// Insert or update a workflow definition.
    async fn save_workflow(
        &self,
        workflow: &WorkflowDefinition,
        now: DateTime<Utc>,
    ) -> Result<(), RepositoryError>;

    /// Find a workflow definition by identifier.
    async fn find_workflow(&self, id: Uuid) -> Result<Option<WorkflowDefinition>, RepositoryError>;

    /// List workflows, newest updated first.
    async fn list_workflows(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<WorkflowDefinition>, RepositoryError>;

    /// Delete a workflow definition. Returns whether it existed.
    async fn delete_workflow(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// Insert or update an operation preset.
    async fn save_preset(&self, preset: &OperationPreset) -> Result<(), RepositoryError>;

    /// Find an operation preset by identifier.
    async fn find_preset(&self, id: Uuid) -> Result<Option<OperationPreset>, RepositoryError>;

    /// List operation presets, newest updated first.
    async fn list_presets(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<OperationPreset>, RepositoryError>;

    /// Delete an operation preset. Returns whether it existed.
    async fn delete_preset(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// Insert or update a recipe.
    async fn save_recipe(&self, recipe: &Recipe) -> Result<(), RepositoryError>;

    /// Find a recipe by identifier.
    async fn find_recipe(&self, id: Uuid) -> Result<Option<Recipe>, RepositoryError>;

    /// List recipes, newest updated first.
    async fn list_recipes(&self, limit: u32, offset: u64) -> Result<Vec<Recipe>, RepositoryError>;

    /// Delete a recipe. Returns whether it existed.
    async fn delete_recipe(&self, id: Uuid) -> Result<bool, RepositoryError>;

    /// Insert a new task.
    async fn insert_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError>;

    /// Persist the mutable state of an existing task.
    async fn update_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError>;

    /// Find a task by identifier.
    async fn find_task(&self, id: Uuid) -> Result<Option<WorkflowTask>, RepositoryError>;

    /// List tasks matching `filter`, newest first.
    async fn list_tasks(
        &self,
        filter: TaskListFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<WorkflowTask>, RepositoryError>;

    /// Count tasks matching `filter`.
    async fn count_tasks(&self, filter: TaskListFilter) -> Result<u64, RepositoryError>;

    /// Insert a pending step run.
    async fn insert_step_run(&self, run: &StepRun) -> Result<(), RepositoryError>;

    /// Persist the mutable state of an existing step run.
    async fn update_step_run(&self, run: &StepRun) -> Result<(), RepositoryError>;

    /// List all step runs of a task.
    async fn list_step_runs(&self, task_id: Uuid) -> Result<Vec<StepRun>, RepositoryError>;
}

/// Service-level workflow failures.
#[derive(Debug, Error)]
pub enum WorkflowError {
    #[error(transparent)]
    Validation(#[from] WorkflowValidationError),
    #[error(transparent)]
    RecipeValidation(#[from] RecipeValidationError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error("workflow task `{0}` was not found")]
    TaskNotFound(Uuid),
    #[error("workflow task `{0}` is already running")]
    TaskAlreadyRunning(Uuid),
    #[error("workflow task `{0}` already succeeded and cannot be executed again")]
    TaskAlreadySucceeded(Uuid),
    #[error("task execution failed: {0}")]
    Execution(String),
}

impl WorkflowError {
    /// Stable machine-readable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Validation(error) => error.code(),
            Self::RecipeValidation(error) => error.code(),
            Self::Repository(_) => "WORKFLOW_REPOSITORY_UNAVAILABLE",
            Self::TaskNotFound(_) => "WORKFLOW_TASK_NOT_FOUND",
            Self::TaskAlreadyRunning(_) => "WORKFLOW_TASK_RUNNING",
            Self::TaskAlreadySucceeded(_) => "WORKFLOW_TASK_SUCCEEDED",
            Self::Execution(_) => "WORKFLOW_TASK_EXECUTION_FAILED",
        }
    }
}

pub use super::service::WorkflowService;
