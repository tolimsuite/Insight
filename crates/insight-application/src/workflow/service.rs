//! Workflow service: definition CRUD, task creation, DAG execution, retries,
//! progress persistence, and cancellation.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Utc;
use tokio::sync::mpsc;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use insight_domain::ports::RepositoryError;
use insight_domain::workflow::{
    OperationPreset, Recipe, RetryPolicy, StepProgress, StepRun, StepRunStatus, TaskMetadata,
    TaskProgress, TaskStatus, WorkflowDefinition, WorkflowStep, WorkflowTask, deduplicate_paths,
    resolve_step_inputs, terminal_outputs,
};

use super::event::{NoopWorkflowEventHook, WorkflowEvent, WorkflowEventHook, WorkflowEventKind};
use super::ports::{WorkflowError, WorkflowRepository};
use super::processor::{
    ProcessContext, ProcessError, ProcessOutcome, ProcessRequest, StepEvent, StepProcessor,
};

const PROGRESS_PERSIST_INTERVAL: Duration = Duration::from_millis(250);

/// Application service coordinating workflow definitions and task execution.
#[derive(Clone)]
pub struct WorkflowService {
    repository: Arc<dyn WorkflowRepository>,
    processor: Arc<dyn StepProcessor>,
    events: Arc<dyn WorkflowEventHook>,
}

impl WorkflowService {
    /// Create a service with no-op lifecycle event handling.
    pub fn new(repository: Arc<dyn WorkflowRepository>, processor: Arc<dyn StepProcessor>) -> Self {
        Self {
            repository,
            processor,
            events: Arc::new(NoopWorkflowEventHook),
        }
    }

    /// Replace the lifecycle event hook.
    pub fn with_event_hook(mut self, events: Arc<dyn WorkflowEventHook>) -> Self {
        self.events = events;
        self
    }

    /// Shared repository handle.
    pub fn repository(&self) -> Arc<dyn WorkflowRepository> {
        Arc::clone(&self.repository)
    }

    async fn emit(&self, event: WorkflowEvent) {
        self.events.record(&event).await;
    }

    /// Validate and persist a workflow definition.
    pub async fn save_workflow(&self, workflow: &WorkflowDefinition) -> Result<(), WorkflowError> {
        workflow.validate()?;
        self.repository.save_workflow(workflow, Utc::now()).await?;
        Ok(())
    }

    /// Find a workflow definition.
    pub async fn find_workflow(
        &self,
        id: Uuid,
    ) -> Result<Option<WorkflowDefinition>, WorkflowError> {
        Ok(self.repository.find_workflow(id).await?)
    }

    /// List workflow definitions.
    pub async fn list_workflows(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<WorkflowDefinition>, WorkflowError> {
        Ok(self.repository.list_workflows(limit, offset).await?)
    }

    /// Delete a workflow definition.
    pub async fn delete_workflow(&self, id: Uuid) -> Result<bool, WorkflowError> {
        Ok(self.repository.delete_workflow(id).await?)
    }

    /// Validate and persist an operation preset.
    pub async fn save_preset(&self, preset: &OperationPreset) -> Result<(), WorkflowError> {
        preset.validate()?;
        self.repository.save_preset(preset).await?;
        Ok(())
    }

    /// Find an operation preset.
    pub async fn find_preset(&self, id: Uuid) -> Result<Option<OperationPreset>, WorkflowError> {
        Ok(self.repository.find_preset(id).await?)
    }

    /// List operation presets.
    pub async fn list_presets(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<OperationPreset>, WorkflowError> {
        Ok(self.repository.list_presets(limit, offset).await?)
    }

    /// Delete an operation preset.
    pub async fn delete_preset(&self, id: Uuid) -> Result<bool, WorkflowError> {
        Ok(self.repository.delete_preset(id).await?)
    }

    /// Validate and persist a recipe.
    pub async fn save_recipe(&self, recipe: &Recipe) -> Result<(), WorkflowError> {
        recipe.validate()?;
        self.repository.save_recipe(recipe).await?;
        Ok(())
    }

    /// Find a recipe.
    pub async fn find_recipe(&self, id: Uuid) -> Result<Option<Recipe>, WorkflowError> {
        Ok(self.repository.find_recipe(id).await?)
    }

    /// List recipes.
    pub async fn list_recipes(
        &self,
        limit: u32,
        offset: u64,
    ) -> Result<Vec<Recipe>, WorkflowError> {
        Ok(self.repository.list_recipes(limit, offset).await?)
    }

    /// Delete a recipe.
    pub async fn delete_recipe(&self, id: Uuid) -> Result<bool, WorkflowError> {
        Ok(self.repository.delete_recipe(id).await?)
    }

    /// Create and persist a pending task for a validated workflow.
    pub async fn create_task(
        &self,
        workflow: &WorkflowDefinition,
        inputs: Vec<String>,
        metadata: TaskMetadata,
    ) -> Result<WorkflowTask, WorkflowError> {
        workflow.validate()?;
        let task = WorkflowTask::new(workflow.clone(), inputs, metadata);
        self.repository.insert_task(&task).await?;
        self.emit(WorkflowEvent::new(
            WorkflowEventKind::TaskQueued,
            task.id,
            workflow.id,
            task.stage,
        ))
        .await;
        Ok(task)
    }

    /// Create a task and run it to completion.
    pub async fn execute_definition(
        &self,
        workflow: &WorkflowDefinition,
        inputs: Vec<String>,
        metadata: TaskMetadata,
        cancellation: CancellationToken,
    ) -> Result<WorkflowTask, WorkflowError> {
        let task = self.create_task(workflow, inputs, metadata).await?;
        self.execute_task_with_cancel(task.id, cancellation).await
    }

    /// Load and execute a pending, failed, or cancelled task.
    pub async fn execute_task(&self, task_id: Uuid) -> Result<WorkflowTask, WorkflowError> {
        self.execute_task_with_cancel(task_id, CancellationToken::new())
            .await
    }

    /// Load and execute a task with a cancellation token.
    pub async fn execute_task_with_cancel(
        &self,
        task_id: Uuid,
        cancellation: CancellationToken,
    ) -> Result<WorkflowTask, WorkflowError> {
        let mut task = self
            .repository
            .find_task(task_id)
            .await?
            .ok_or(WorkflowError::TaskNotFound(task_id))?;
        match task.status {
            TaskStatus::Running => return Err(WorkflowError::TaskAlreadyRunning(task_id)),
            TaskStatus::Succeeded => return Err(WorkflowError::TaskAlreadySucceeded(task_id)),
            TaskStatus::Pending | TaskStatus::Failed | TaskStatus::Cancelled => {}
        }
        self.run_task(&mut task, &cancellation).await?;
        Ok(task)
    }

    /// Execute `task` from its workflow snapshot and persist every state change.
    pub async fn run_task(
        &self,
        task: &mut WorkflowTask,
        cancellation: &CancellationToken,
    ) -> Result<(), WorkflowError> {
        let workflow = task.workflow.clone();
        let order = workflow.topological_indices()?;
        task.status = TaskStatus::Running;
        task.started_at = Some(Utc::now());
        task.completed_at = None;
        task.failure = None;
        task.outputs.clear();
        let total_steps = workflow.steps.len();
        task.progress = TaskProgress::new(total_steps as u32);
        task.progress.recompute(
            std::iter::repeat_n(StepRunStatus::Pending, total_steps),
            None,
        );
        self.repository.update_task(task).await?;
        self.emit(WorkflowEvent::new(
            WorkflowEventKind::TaskStarted,
            task.id,
            workflow.id,
            task.stage,
        ))
        .await;
        self.execute_dag(task, &workflow, &order, cancellation)
            .await
    }

    async fn persist_step(&self, run: &StepRun, insert: bool) -> Result<(), WorkflowError> {
        if insert {
            self.repository.insert_step_run(run).await?;
        } else {
            self.repository.update_step_run(run).await?;
        }
        Ok(())
    }

    async fn create_skipped_run(
        &self,
        task: &WorkflowTask,
        step: &WorkflowStep,
        inputs: Vec<String>,
        status: StepRunStatus,
        reason: &str,
    ) -> Result<StepRun, WorkflowError> {
        let mut run = StepRun::pending(task.id, step, inputs);
        run.status = status;
        run.reason = Some(reason.to_owned());
        run.completed_at = Some(Utc::now());
        run.push_log("INFO", &format!("step {status:?}: {reason}"));
        self.persist_step(&run, true).await?;
        self.emit(
            WorkflowEvent::new(
                WorkflowEventKind::StepSkipped,
                task.id,
                task.workflow.id,
                task.stage,
            )
            .with_step(step.id.clone())
            .with_message(reason),
        )
        .await;
        Ok(run)
    }

    async fn execute_dag(
        &self,
        task: &mut WorkflowTask,
        workflow: &WorkflowDefinition,
        order: &[usize],
        cancellation: &CancellationToken,
    ) -> Result<(), WorkflowError> {
        let total = workflow.steps.len();
        let index_by_id: HashMap<&str, usize> = workflow
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| (step.id.as_str(), index))
            .collect();
        let mut statuses = vec![StepRunStatus::Pending; total];
        let mut step_outputs: HashMap<String, Vec<String>> = HashMap::new();
        let mut failures: Vec<String> = Vec::new();
        let mut running: JoinSet<Result<StepCompletion, RepositoryError>> = JoinSet::new();
        let max_concurrency = usize::from(workflow.settings.max_concurrency.max(1));

        loop {
            let mut dirty = false;
            let mut ready: Vec<usize> = Vec::new();

            for &index in order {
                if statuses[index] != StepRunStatus::Pending {
                    continue;
                }
                let step = &workflow.steps[index];
                if cancellation.is_cancelled() {
                    let inputs = resolve_step_inputs(step, &task.inputs, &step_outputs);
                    self.create_skipped_run(
                        task,
                        step,
                        inputs,
                        StepRunStatus::Cancelled,
                        "cancelled",
                    )
                    .await?;
                    statuses[index] = StepRunStatus::Cancelled;
                    dirty = true;
                    continue;
                }
                let mut dependency_failed = false;
                let mut all_done = true;
                for dependency in &step.depends_on {
                    let dependency_index = index_by_id[dependency.as_str()];
                    match statuses[dependency_index] {
                        StepRunStatus::Failed | StepRunStatus::Cancelled => {
                            dependency_failed = true;
                            all_done = true;
                            break;
                        }
                        StepRunStatus::Succeeded | StepRunStatus::Skipped => {}
                        StepRunStatus::Pending | StepRunStatus::Running => {
                            all_done = false;
                            break;
                        }
                    }
                }
                if dependency_failed {
                    let inputs = resolve_step_inputs(step, &task.inputs, &step_outputs);
                    self.create_skipped_run(
                        task,
                        step,
                        inputs,
                        StepRunStatus::Skipped,
                        "dependency_failed",
                    )
                    .await?;
                    statuses[index] = StepRunStatus::Skipped;
                    dirty = true;
                    continue;
                }
                if !all_done {
                    continue;
                }
                let inputs = resolve_step_inputs(step, &task.inputs, &step_outputs);
                let routing = step.processor.routing(&step.config);
                if inputs.is_empty() && !routing.runs_without_inputs {
                    self.create_skipped_run(
                        task,
                        step,
                        Vec::new(),
                        StepRunStatus::Skipped,
                        "no_inputs",
                    )
                    .await?;
                    statuses[index] = StepRunStatus::Skipped;
                    dirty = true;
                    continue;
                }
                ready.push(index);
            }

            for index in ready {
                if running.len() >= max_concurrency {
                    break;
                }
                let step = &workflow.steps[index];
                let inputs = resolve_step_inputs(step, &task.inputs, &step_outputs);
                let run = StepRun::pending(task.id, step, inputs.clone());
                self.persist_step(&run, true).await?;
                statuses[index] = StepRunStatus::Running;
                dirty = true;
                let retry = step
                    .retry
                    .clone()
                    .unwrap_or_else(|| workflow.settings.retry.clone());
                let timeout = step
                    .timeout_secs
                    .or(workflow.settings.timeout_secs)
                    .map(Duration::from_secs);
                let request = ProcessRequest {
                    task_id: task.id,
                    workflow_id: workflow.id,
                    stage: task.stage,
                    step_id: step.id.clone(),
                    processor: step.processor,
                    config: step.config.clone(),
                    inputs,
                    metadata: task.metadata.clone(),
                    created_at: task.created_at,
                    room_id: task.room_id,
                    live_session_id: task.live_session_id,
                    recording_segment_id: task.recording_segment_id,
                };
                let job = StepJob {
                    index,
                    processor: Arc::clone(&self.processor),
                    repository: Arc::clone(&self.repository),
                    events: Arc::clone(&self.events),
                    request,
                    run,
                    retry,
                    timeout,
                    cancellation: cancellation.child_token(),
                };
                running.spawn(async move { execute_step_job(job).await });
            }

            if dirty {
                self.refresh_task_progress(task, workflow, &statuses)
                    .await?;
            }

            if running.is_empty() {
                break;
            }
            let Some(joined) = running.join_next().await else {
                continue;
            };
            let completion = match joined {
                Ok(Ok(completion)) => completion,
                Ok(Err(error)) => return Err(WorkflowError::Repository(error)),
                Err(error) => {
                    return Err(WorkflowError::Execution(format!(
                        "step task failed to join: {error}"
                    )));
                }
            };
            let StepCompletion { index, run } = completion;
            statuses[index] = run.status;
            if run.status == StepRunStatus::Succeeded {
                step_outputs.insert(run.step_id.clone(), run.outputs.clone());
            } else if run.status == StepRunStatus::Failed {
                let detail = run
                    .failure
                    .clone()
                    .unwrap_or_else(|| format!("step `{}` failed", run.step_id));
                failures.push(format!("{}: {detail}", run.step_id));
            }
            self.refresh_task_progress(task, workflow, &statuses)
                .await?;
        }

        for &index in order {
            if statuses[index] != StepRunStatus::Pending {
                continue;
            }
            let step = &workflow.steps[index];
            let status = if cancellation.is_cancelled() {
                StepRunStatus::Cancelled
            } else {
                StepRunStatus::Skipped
            };
            let reason = if cancellation.is_cancelled() {
                "cancelled"
            } else {
                "not_run"
            };
            self.create_skipped_run(task, step, Vec::new(), status, reason)
                .await?;
            statuses[index] = status;
        }

        let cancelled = cancellation.is_cancelled() || statuses.contains(&StepRunStatus::Cancelled);
        let failed = statuses.contains(&StepRunStatus::Failed);
        task.outputs = terminal_outputs(workflow, &step_outputs);
        task.completed_at = Some(Utc::now());
        task.status = if cancelled {
            TaskStatus::Cancelled
        } else if failed {
            TaskStatus::Failed
        } else {
            TaskStatus::Succeeded
        };
        task.failure = if task.status == TaskStatus::Failed {
            Some(if failures.is_empty() {
                "one or more workflow steps failed".into()
            } else {
                failures.join("; ")
            })
        } else {
            None
        };
        let current_step = None;
        task.progress
            .recompute(statuses.iter().copied(), current_step);
        self.repository.update_task(task).await?;
        let (kind, message) = match task.status {
            TaskStatus::Cancelled => (WorkflowEventKind::TaskCancelled, None),
            TaskStatus::Failed => (WorkflowEventKind::TaskFailed, task.failure.clone()),
            _ => (WorkflowEventKind::TaskCompleted, None),
        };
        let mut event = WorkflowEvent::new(kind, task.id, workflow.id, task.stage);
        if let Some(message) = message {
            event = event.with_message(message);
        }
        self.emit(event).await;
        Ok(())
    }

    async fn refresh_task_progress(
        &self,
        task: &mut WorkflowTask,
        workflow: &WorkflowDefinition,
        statuses: &[StepRunStatus],
    ) -> Result<(), WorkflowError> {
        let current_step = workflow.steps.iter().enumerate().find_map(|(index, step)| {
            (statuses[index] == StepRunStatus::Running).then(|| step.id.clone())
        });
        task.progress
            .recompute(statuses.iter().copied(), current_step);
        self.repository.update_task(task).await?;
        self.emit(WorkflowEvent::new(
            WorkflowEventKind::TaskProgress,
            task.id,
            workflow.id,
            task.stage,
        ))
        .await;
        Ok(())
    }
}

struct StepCompletion {
    index: usize,
    run: StepRun,
}

struct StepJob {
    index: usize,
    processor: Arc<dyn StepProcessor>,
    repository: Arc<dyn WorkflowRepository>,
    events: Arc<dyn WorkflowEventHook>,
    request: ProcessRequest,
    run: StepRun,
    retry: RetryPolicy,
    timeout: Option<Duration>,
    cancellation: CancellationToken,
}

fn apply_step_event(run: &mut StepRun, event: StepEvent) {
    match event {
        StepEvent::Log { level, message } => run.push_log(level.as_str(), &message),
        StepEvent::Progress(progress) => run.progress = progress,
    }
}

async fn execute_step_job(job: StepJob) -> Result<StepCompletion, RepositoryError> {
    let StepJob {
        index,
        processor,
        repository,
        events,
        request,
        mut run,
        retry,
        timeout,
        cancellation,
    } = job;
    let task_id = request.task_id;
    let workflow_id = request.workflow_id;
    let stage = request.stage;
    let step_id = request.step_id.clone();
    let max_attempts = retry.max_attempts.max(1);
    let mut attempt = 1_u32;

    loop {
        run.status = StepRunStatus::Running;
        run.attempt = attempt;
        run.failure = None;
        run.reason = None;
        run.completed_at = None;
        if run.started_at.is_none() {
            run.started_at = Some(Utc::now());
        }
        repository.update_step_run(&run).await?;
        let started_kind = if attempt == 1 {
            WorkflowEventKind::StepStarted
        } else {
            WorkflowEventKind::StepRetried
        };
        events
            .record(
                &WorkflowEvent::new(started_kind, task_id, workflow_id, stage)
                    .with_step(step_id.clone())
                    .with_attempt(attempt),
            )
            .await;

        let (event_tx, mut event_rx) = mpsc::channel::<StepEvent>(64);
        let context = ProcessContext::new(
            task_id,
            step_id.clone(),
            attempt,
            cancellation.child_token(),
            event_tx,
        );

        let timeout_future = async {
            match timeout {
                Some(duration) => tokio::time::sleep(duration).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::pin!(timeout_future);
        let processor_future = processor.process(&request, &context);
        tokio::pin!(processor_future);

        let mut events_open = true;
        let mut last_persisted = Instant::now();
        let outcome: Result<ProcessOutcome, ProcessError> = loop {
            tokio::select! {
                biased;
                _ = cancellation.cancelled() => {
                    break Err(ProcessError::Cancelled);
                }
                _ = &mut timeout_future => {
                    break Err(ProcessError::TimedOut);
                }
                result = &mut processor_future => {
                    break result;
                }
                event = event_rx.recv(), if events_open => {
                    match event {
                        Some(event) => {
                            let is_progress = matches!(event, StepEvent::Progress(_));
                            apply_step_event(&mut run, event);
                            if is_progress {
                                let now = Instant::now();
                                if now.duration_since(last_persisted) >= PROGRESS_PERSIST_INTERVAL {
                                    last_persisted = now;
                                    repository.update_step_run(&run).await?;
                                    events
                                        .record(
                                            &WorkflowEvent::new(
                                                WorkflowEventKind::StepProgress,
                                                task_id,
                                                workflow_id,
                                                stage,
                                            )
                                            .with_step(step_id.clone())
                                            .with_attempt(attempt),
                                        )
                                        .await;
                                }
                            }
                        }
                        None => {
                            events_open = false;
                        }
                    }
                }
            }
        };
        while let Ok(event) = event_rx.try_recv() {
            apply_step_event(&mut run, event);
        }

        match outcome {
            Ok(outcome) => {
                run.status = StepRunStatus::Succeeded;
                run.outputs = deduplicate_paths(outcome.outputs);
                run.produced = deduplicate_paths(outcome.produced);
                run.removed = deduplicate_paths(outcome.removed);
                run.skipped = outcome.skipped;
                run.metadata = outcome.metadata;
                if run.progress.percent.is_none() {
                    run.progress.percent = Some(100.0);
                }
                if let Some(total) = outcome.output_size_bytes {
                    run.progress.bytes_total = Some(total);
                }
                run.completed_at = Some(Utc::now());
                repository.update_step_run(&run).await?;
                events
                    .record(
                        &WorkflowEvent::new(
                            WorkflowEventKind::StepCompleted,
                            task_id,
                            workflow_id,
                            stage,
                        )
                        .with_step(step_id)
                        .with_attempt(attempt),
                    )
                    .await;
                return Ok(StepCompletion { index, run });
            }
            Err(error) => {
                let cancelled =
                    matches!(error, ProcessError::Cancelled) || cancellation.is_cancelled();
                if cancelled {
                    run.status = StepRunStatus::Cancelled;
                    run.reason = Some("cancelled".into());
                    run.failure = None;
                    run.completed_at = Some(Utc::now());
                    repository.update_step_run(&run).await?;
                    events
                        .record(
                            &WorkflowEvent::new(
                                WorkflowEventKind::StepFailed,
                                task_id,
                                workflow_id,
                                stage,
                            )
                            .with_step(step_id)
                            .with_attempt(attempt)
                            .with_message("step cancelled"),
                        )
                        .await;
                    return Ok(StepCompletion { index, run });
                }
                run.push_log(
                    "WARN",
                    &format!("attempt {attempt}/{max_attempts} failed: {error}"),
                );
                if error.is_retryable() && attempt < max_attempts {
                    let delay = retry.delay_after_attempt(attempt);
                    let next_attempt = attempt + 1;
                    events
                        .record(
                            &WorkflowEvent::new(
                                WorkflowEventKind::StepRetried,
                                task_id,
                                workflow_id,
                                stage,
                            )
                            .with_step(step_id.clone())
                            .with_attempt(next_attempt)
                            .with_message(format!("retrying in {}ms: {error}", delay.as_millis())),
                        )
                        .await;
                    repository.update_step_run(&run).await?;
                    tokio::select! {
                        _ = cancellation.cancelled() => {
                            run.status = StepRunStatus::Cancelled;
                            run.reason = Some("cancelled".into());
                            run.completed_at = Some(Utc::now());
                            repository.update_step_run(&run).await?;
                            return Ok(StepCompletion { index, run });
                        }
                        _ = tokio::time::sleep(delay) => {}
                    }
                    attempt = next_attempt;
                    run.progress = StepProgress::default();
                    continue;
                }
                run.status = StepRunStatus::Failed;
                run.failure = Some(error.to_string());
                run.completed_at = Some(Utc::now());
                let message = error.to_string();
                repository.update_step_run(&run).await?;
                events
                    .record(
                        &WorkflowEvent::new(
                            WorkflowEventKind::StepFailed,
                            task_id,
                            workflow_id,
                            stage,
                        )
                        .with_step(step_id)
                        .with_attempt(attempt)
                        .with_message(message),
                    )
                    .await;
                return Ok(StepCompletion { index, run });
            }
        }
    }
}
