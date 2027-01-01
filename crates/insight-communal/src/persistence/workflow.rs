//! PostgreSQL persistence for workflow definitions, recipes, presets, tasks, and step runs.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use insight_application::workflow::{TaskListFilter, WorkflowRepository};
use insight_domain::ports::RepositoryError;
use insight_domain::workflow::{
    OperationPreset, ProcessorKind, Recipe, SkippedFile, StepProgress, StepRun, StepRunStatus,
    TaskStatus, TriggerStage, WorkflowDefinition, WorkflowTask,
};
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

/// PostgreSQL-backed workflow repository.
#[derive(Debug, Clone)]
pub struct PostgresWorkflowRepository {
    pool: PgPool,
}

impl PostgresWorkflowRepository {
    /// Create a workflow repository backed by the supplied pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn unavailable(error: sqlx::Error) -> RepositoryError {
    RepositoryError::Unavailable(Box::new(error))
}

fn invalid_data(message: impl Into<String>) -> RepositoryError {
    RepositoryError::InvalidData(message.into())
}

fn parse_json<T: serde::de::DeserializeOwned>(
    value: Value,
    field: &str,
) -> Result<T, RepositoryError> {
    serde_json::from_value(value)
        .map_err(|error| invalid_data(format!("workflow {field} is invalid: {error}")))
}

fn to_json<T: serde::Serialize>(value: &T, field: &str) -> Result<Value, RepositoryError> {
    serde_json::to_value(value)
        .map_err(|error| invalid_data(format!("workflow {field} could not be serialized: {error}")))
}

fn bounded_limit(limit: u32) -> i64 {
    i64::from(limit)
}

fn bounded_offset(offset: u64) -> Result<i64, RepositoryError> {
    i64::try_from(offset).map_err(|_| invalid_data("pagination offset is out of range".to_string()))
}

fn parse_trigger_stage(raw: &str) -> Result<TriggerStage, RepositoryError> {
    TriggerStage::parse(raw)
        .ok_or_else(|| invalid_data(format!("unknown workflow trigger stage: {raw}")))
}

fn parse_task_status(raw: &str) -> Result<TaskStatus, RepositoryError> {
    TaskStatus::parse(raw).ok_or_else(|| invalid_data(format!("unknown task status: {raw}")))
}

fn parse_step_status(raw: &str) -> Result<StepRunStatus, RepositoryError> {
    StepRunStatus::parse(raw).ok_or_else(|| invalid_data(format!("unknown step run status: {raw}")))
}

fn parse_processor(raw: &str) -> Result<ProcessorKind, RepositoryError> {
    ProcessorKind::parse(raw).ok_or_else(|| invalid_data(format!("unknown processor: {raw}")))
}

#[derive(sqlx::FromRow)]
struct WorkflowRow {
    definition: Value,
}

#[derive(sqlx::FromRow)]
struct OperationPresetRow {
    id: Uuid,
    name: String,
    description: Option<String>,
    processor: String,
    config: Value,
    built_in: bool,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

impl OperationPresetRow {
    fn into_preset(self) -> Result<OperationPreset, RepositoryError> {
        Ok(OperationPreset {
            id: self.id,
            name: self.name,
            description: self.description,
            processor: parse_processor(&self.processor)?,
            config: self.config,
            built_in: self.built_in,
            created_at: self.created_at,
            updated_at: self.updated_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct TaskRow {
    id: Uuid,
    workflow_id: Option<Uuid>,
    workflow_name: String,
    stage: String,
    status: String,
    room_id: Option<Uuid>,
    live_session_id: Option<Uuid>,
    recording_segment_id: Option<Uuid>,
    definition: Value,
    metadata: Value,
    inputs: Value,
    outputs: Value,
    progress: Value,
    failure: Option<String>,
    created_at: DateTime<Utc>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
}

impl TaskRow {
    fn into_task(self) -> Result<WorkflowTask, RepositoryError> {
        Ok(WorkflowTask {
            id: self.id,
            workflow_id: self.workflow_id,
            workflow_name: self.workflow_name,
            stage: parse_trigger_stage(&self.stage)?,
            status: parse_task_status(&self.status)?,
            room_id: self.room_id,
            live_session_id: self.live_session_id,
            recording_segment_id: self.recording_segment_id,
            workflow: parse_json(self.definition, "task definition")?,
            inputs: parse_json(self.inputs, "task inputs")?,
            outputs: parse_json(self.outputs, "task outputs")?,
            progress: parse_json(self.progress, "task progress")?,
            failure: self.failure,
            metadata: parse_json(self.metadata, "task metadata")?,
            created_at: self.created_at,
            started_at: self.started_at,
            completed_at: self.completed_at,
        })
    }
}

#[derive(sqlx::FromRow)]
struct StepRunRow {
    id: Uuid,
    task_id: Uuid,
    step_id: String,
    processor: String,
    status: String,
    attempt: i32,
    inputs: Value,
    outputs: Value,
    produced: Value,
    removed: Value,
    skipped: Value,
    progress: Value,
    logs: String,
    metadata: Option<Value>,
    failure: Option<String>,
    reason: Option<String>,
    started_at: Option<DateTime<Utc>>,
    completed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl StepRunRow {
    fn into_run(self) -> Result<StepRun, RepositoryError> {
        let attempt = u32::try_from(self.attempt)
            .map_err(|_| invalid_data(format!("step run attempt is negative: {}", self.attempt)))?;
        Ok(StepRun {
            id: self.id,
            task_id: self.task_id,
            step_id: self.step_id,
            processor: parse_processor(&self.processor)?,
            status: parse_step_status(&self.status)?,
            attempt,
            inputs: parse_json(self.inputs, "step inputs")?,
            outputs: parse_json(self.outputs, "step outputs")?,
            produced: parse_json(self.produced, "step produced files")?,
            removed: parse_json(self.removed, "step removed files")?,
            skipped: parse_json::<Vec<SkippedFile>>(self.skipped, "step skipped files")?,
            progress: parse_json::<StepProgress>(self.progress, "step progress")?,
            logs: self.logs,
            metadata: self.metadata,
            failure: self.failure,
            reason: self.reason,
            started_at: self.started_at,
            completed_at: self.completed_at,
            created_at: self.created_at,
        })
    }
}

#[async_trait]
impl WorkflowRepository for PostgresWorkflowRepository {
    async fn save_workflow(
        &self,
        workflow: &WorkflowDefinition,
        now: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        let definition = to_json(workflow, "definition")?;
        sqlx::query(
            "INSERT INTO insight_workflow (id, kind, name, description, trigger_stage, definition, built_in, created_at, updated_at) VALUES ($1, 'workflow', $2, $3, $4, $5, false, $6, $6) ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, description = EXCLUDED.description, trigger_stage = EXCLUDED.trigger_stage, definition = EXCLUDED.definition, updated_at = EXCLUDED.updated_at",
        )
        .bind(workflow.id)
        .bind(&workflow.name)
        .bind(&workflow.description)
        .bind(workflow.trigger_stage.as_str())
        .bind(definition)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn find_workflow(&self, id: Uuid) -> Result<Option<WorkflowDefinition>, RepositoryError> {
        let row = sqlx::query_as::<_, WorkflowRow>(
            "SELECT definition FROM insight_workflow WHERE id = $1 AND kind = 'workflow'",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(|row| parse_json(row.definition, "definition"))
            .transpose()
    }

    async fn list_workflows(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<WorkflowDefinition>, RepositoryError> {
        let offset = bounded_offset(offset)?;
        let rows = sqlx::query_as::<_, WorkflowRow>(
            "SELECT definition FROM insight_workflow WHERE kind = 'workflow' ORDER BY updated_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
        .bind(bounded_limit(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter()
            .map(|row| parse_json(row.definition, "definition"))
            .collect()
    }

    async fn delete_workflow(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result =
            sqlx::query("DELETE FROM insight_workflow WHERE id = $1 AND kind = 'workflow'")
                .bind(id)
                .execute(&self.pool)
                .await
                .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn save_preset(&self, preset: &OperationPreset) -> Result<(), RepositoryError> {
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO insight_operation_preset (id, name, description, processor, config, built_in, created_at, updated_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (id) DO UPDATE SET name = EXCLUDED.name, description = EXCLUDED.description, processor = EXCLUDED.processor, config = EXCLUDED.config, built_in = EXCLUDED.built_in, updated_at = EXCLUDED.updated_at",
        )
        .bind(preset.id)
        .bind(&preset.name)
        .bind(&preset.description)
        .bind(preset.processor.as_str())
        .bind(&preset.config)
        .bind(preset.built_in)
        .bind(preset.created_at)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn find_preset(&self, id: Uuid) -> Result<Option<OperationPreset>, RepositoryError> {
        let row = sqlx::query_as::<_, OperationPresetRow>(
            "SELECT id, name, description, processor, config, built_in, created_at, updated_at FROM insight_operation_preset WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(OperationPresetRow::into_preset).transpose()
    }

    async fn list_presets(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<OperationPreset>, RepositoryError> {
        let offset = bounded_offset(offset)?;
        let rows = sqlx::query_as::<_, OperationPresetRow>(
            "SELECT id, name, description, processor, config, built_in, created_at, updated_at FROM insight_operation_preset ORDER BY updated_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
        .bind(bounded_limit(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter()
            .map(OperationPresetRow::into_preset)
            .collect()
    }

    async fn delete_preset(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_operation_preset WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn save_recipe(&self, recipe: &Recipe) -> Result<(), RepositoryError> {
        let definition = to_json(recipe, "recipe definition")?;
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO insight_workflow (id, kind, name, description, trigger_stage, definition, built_in, created_at, updated_at) VALUES ($1, 'recipe', $2, $3, NULL, $4, $5, $6, $7) ON CONFLICT (id) DO UPDATE SET kind = 'recipe', name = EXCLUDED.name, description = EXCLUDED.description, trigger_stage = NULL, definition = EXCLUDED.definition, built_in = EXCLUDED.built_in, updated_at = EXCLUDED.updated_at",
        )
        .bind(recipe.id)
        .bind(&recipe.name)
        .bind(&recipe.description)
        .bind(definition)
        .bind(recipe.built_in)
        .bind(recipe.created_at)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn find_recipe(&self, id: Uuid) -> Result<Option<Recipe>, RepositoryError> {
        let row = sqlx::query_as::<_, WorkflowRow>(
            "SELECT definition FROM insight_workflow WHERE id = $1 AND kind = 'recipe'",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map_err(unavailable)?;
        row.map(|row| parse_json(row.definition, "recipe definition"))
            .transpose()
    }

    async fn list_recipes(&self, limit: u32, offset: u64) -> Result<Vec<Recipe>, RepositoryError> {
        let offset = bounded_offset(offset)?;
        let rows = sqlx::query_as::<_, WorkflowRow>(
            "SELECT definition FROM insight_workflow WHERE kind = 'recipe' ORDER BY updated_at DESC, id DESC LIMIT $1 OFFSET $2",
        )
        .bind(bounded_limit(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter()
            .map(|row| parse_json(row.definition, "recipe definition"))
            .collect()
    }

    async fn delete_recipe(&self, id: Uuid) -> Result<bool, RepositoryError> {
        let result = sqlx::query("DELETE FROM insight_workflow WHERE id = $1 AND kind = 'recipe'")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(unavailable)?;
        Ok(result.rows_affected() > 0)
    }

    async fn insert_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError> {
        let definition = to_json(&task.workflow, "task definition")?;
        let metadata = to_json(&task.metadata, "task metadata")?;
        let inputs = to_json(&task.inputs, "task inputs")?;
        let outputs = to_json(&task.outputs, "task outputs")?;
        let progress = to_json(&task.progress, "task progress")?;
        sqlx::query(
            "INSERT INTO insight_workflow_task (id, workflow_id, workflow_name, stage, status, room_id, live_session_id, recording_segment_id, definition, metadata, inputs, outputs, progress, failure, created_at, started_at, completed_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
        )
        .bind(task.id)
        .bind(task.workflow_id)
        .bind(&task.workflow_name)
        .bind(task.stage.as_str())
        .bind(task.status.as_str())
        .bind(task.room_id)
        .bind(task.live_session_id)
        .bind(task.recording_segment_id)
        .bind(definition)
        .bind(metadata)
        .bind(inputs)
        .bind(outputs)
        .bind(progress)
        .bind(&task.failure)
        .bind(task.created_at)
        .bind(task.started_at)
        .bind(task.completed_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn update_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError> {
        let outputs = to_json(&task.outputs, "task outputs")?;
        let progress = to_json(&task.progress, "task progress")?;
        let metadata = to_json(&task.metadata, "task metadata")?;
        let result = sqlx::query(
            "UPDATE insight_workflow_task SET status = $2, metadata = $3, outputs = $4, progress = $5, failure = $6, started_at = $7, completed_at = $8 WHERE id = $1",
        )
        .bind(task.id)
        .bind(task.status.as_str())
        .bind(metadata)
        .bind(outputs)
        .bind(progress)
        .bind(&task.failure)
        .bind(task.started_at)
        .bind(task.completed_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        if result.rows_affected() == 0 {
            return Err(invalid_data(format!(
                "workflow task {} was not found",
                task.id
            )));
        }
        Ok(())
    }

    async fn find_task(&self, id: Uuid) -> Result<Option<WorkflowTask>, RepositoryError> {
        let row = sqlx::query_as::<_, TaskRow>(
            "SELECT id, workflow_id, workflow_name, stage, status, room_id, live_session_id, recording_segment_id, definition, metadata, inputs, outputs, progress, failure, created_at, started_at, completed_at FROM insight_workflow_task WHERE id = $1",
        )
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(unavailable)?;
        row.map(TaskRow::into_task).transpose()
    }

    async fn list_tasks(
        &self,
        filter: TaskListFilter,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<WorkflowTask>, RepositoryError> {
        let offset = bounded_offset(offset)?;
        let status = filter.status.map(TaskStatus::as_str);
        let stage = filter.stage.map(TriggerStage::as_str);
        let rows = sqlx::query_as::<_, TaskRow>(
            "SELECT id, workflow_id, workflow_name, stage, status, room_id, live_session_id, recording_segment_id, definition, metadata, inputs, outputs, progress, failure, created_at, started_at, completed_at FROM insight_workflow_task WHERE ($1::uuid IS NULL OR workflow_id = $1) AND ($2::text IS NULL OR status = $2) AND ($3::text IS NULL OR stage = $3) ORDER BY created_at DESC, id DESC LIMIT $4 OFFSET $5",
        )
        .bind(filter.workflow_id)
        .bind(status)
        .bind(stage)
        .bind(bounded_limit(limit))
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(TaskRow::into_task).collect()
    }

    async fn count_tasks(&self, filter: TaskListFilter) -> Result<u64, RepositoryError> {
        let status = filter.status.map(TaskStatus::as_str);
        let stage = filter.stage.map(TriggerStage::as_str);
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM insight_workflow_task WHERE ($1::uuid IS NULL OR workflow_id = $1) AND ($2::text IS NULL OR status = $2) AND ($3::text IS NULL OR stage = $3)",
        )
        .bind(filter.workflow_id)
        .bind(status)
        .bind(stage)
        .fetch_one(&self.pool)
        .await
        .map_err(unavailable)?;
        u64::try_from(count).map_err(|_| invalid_data("task count is negative".to_string()))
    }

    async fn insert_step_run(&self, run: &StepRun) -> Result<(), RepositoryError> {
        let inputs = to_json(&run.inputs, "step inputs")?;
        let outputs = to_json(&run.outputs, "step outputs")?;
        let produced = to_json(&run.produced, "step produced files")?;
        let removed = to_json(&run.removed, "step removed files")?;
        let skipped = to_json(&run.skipped, "step skipped files")?;
        let progress = to_json(&run.progress, "step progress")?;
        let attempt = i32::try_from(run.attempt)
            .map_err(|_| invalid_data(format!("step attempt is out of range: {}", run.attempt)))?;
        sqlx::query(
            "INSERT INTO insight_workflow_step_run (id, task_id, step_id, processor, status, attempt, inputs, outputs, produced, removed, skipped, progress, logs, metadata, failure, reason, started_at, completed_at, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)",
        )
        .bind(run.id)
        .bind(run.task_id)
        .bind(&run.step_id)
        .bind(run.processor.as_str())
        .bind(run.status.as_str())
        .bind(attempt)
        .bind(inputs)
        .bind(outputs)
        .bind(produced)
        .bind(removed)
        .bind(skipped)
        .bind(progress)
        .bind(&run.logs)
        .bind(&run.metadata)
        .bind(&run.failure)
        .bind(&run.reason)
        .bind(run.started_at)
        .bind(run.completed_at)
        .bind(run.created_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        Ok(())
    }

    async fn update_step_run(&self, run: &StepRun) -> Result<(), RepositoryError> {
        let outputs = to_json(&run.outputs, "step outputs")?;
        let produced = to_json(&run.produced, "step produced files")?;
        let removed = to_json(&run.removed, "step removed files")?;
        let skipped = to_json(&run.skipped, "step skipped files")?;
        let progress = to_json(&run.progress, "step progress")?;
        let attempt = i32::try_from(run.attempt)
            .map_err(|_| invalid_data(format!("step attempt is out of range: {}", run.attempt)))?;
        let result = sqlx::query(
            "UPDATE insight_workflow_step_run SET status = $2, attempt = $3, outputs = $4, produced = $5, removed = $6, skipped = $7, progress = $8, logs = $9, metadata = $10, failure = $11, reason = $12, started_at = $13, completed_at = $14 WHERE id = $1",
        )
        .bind(run.id)
        .bind(run.status.as_str())
        .bind(attempt)
        .bind(outputs)
        .bind(produced)
        .bind(removed)
        .bind(skipped)
        .bind(progress)
        .bind(&run.logs)
        .bind(&run.metadata)
        .bind(&run.failure)
        .bind(&run.reason)
        .bind(run.started_at)
        .bind(run.completed_at)
        .execute(&self.pool)
        .await
        .map_err(unavailable)?;
        if result.rows_affected() == 0 {
            return Err(invalid_data(format!(
                "workflow step run {} was not found",
                run.id
            )));
        }
        Ok(())
    }

    async fn list_step_runs(&self, task_id: Uuid) -> Result<Vec<StepRun>, RepositoryError> {
        let rows = sqlx::query_as::<_, StepRunRow>(
            "SELECT id, task_id, step_id, processor, status, attempt, inputs, outputs, produced, removed, skipped, progress, logs, metadata, failure, reason, started_at, completed_at, created_at FROM insight_workflow_step_run WHERE task_id = $1 ORDER BY created_at ASC, step_id ASC",
        )
        .bind(task_id)
        .fetch_all(&self.pool)
        .await
        .map_err(unavailable)?;
        rows.into_iter().map(StepRunRow::into_run).collect()
    }
}
