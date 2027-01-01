use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use insight_domain::ports::RepositoryError;
use insight_domain::workflow::{
    OperationPreset, ProcessorKind, Recipe, StepProgress, StepRun, StepRunStatus, TaskMetadata,
    TaskStatus, TriggerStage, WorkflowDefinition, WorkflowStep, WorkflowTask,
    WorkflowValidationError,
};

use super::event::{WorkflowEvent, WorkflowEventHook, WorkflowEventKind};
use super::ports::{TaskListFilter, WorkflowError, WorkflowRepository};
use super::processor::{
    ProcessContext, ProcessError, ProcessOutcome, ProcessRequest, StepProcessor,
};
use super::service::WorkflowService;
use super::stage::{
    SessionSegmentArtifacts, paired_segment_stage_inputs, segment_stage_inputs,
    session_complete_stage_inputs, split_segment_stage_inputs, stage_runs,
};

#[derive(Default)]
struct MemoryRepository {
    workflows: Mutex<HashMap<Uuid, WorkflowDefinition>>,
    presets: Mutex<HashMap<Uuid, OperationPreset>>,
    recipes: Mutex<HashMap<Uuid, Recipe>>,
    tasks: Mutex<HashMap<Uuid, WorkflowTask>>,
    step_runs: Mutex<HashMap<Uuid, StepRun>>,
}

#[async_trait]
impl WorkflowRepository for MemoryRepository {
    async fn save_workflow(
        &self,
        workflow: &WorkflowDefinition,
        _now: DateTime<Utc>,
    ) -> Result<(), RepositoryError> {
        self.workflows
            .lock()
            .unwrap()
            .insert(workflow.id, workflow.clone());
        Ok(())
    }

    async fn find_workflow(&self, id: Uuid) -> Result<Option<WorkflowDefinition>, RepositoryError> {
        Ok(self.workflows.lock().unwrap().get(&id).cloned())
    }

    async fn list_workflows(
        &self,
        _limit: u32,
        _offset: u64,
    ) -> Result<Vec<WorkflowDefinition>, RepositoryError> {
        Ok(self.workflows.lock().unwrap().values().cloned().collect())
    }

    async fn delete_workflow(&self, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.workflows.lock().unwrap().remove(&id).is_some())
    }

    async fn save_preset(&self, preset: &OperationPreset) -> Result<(), RepositoryError> {
        self.presets
            .lock()
            .unwrap()
            .insert(preset.id, preset.clone());
        Ok(())
    }

    async fn find_preset(&self, id: Uuid) -> Result<Option<OperationPreset>, RepositoryError> {
        Ok(self.presets.lock().unwrap().get(&id).cloned())
    }

    async fn list_presets(
        &self,
        _limit: u32,
        _offset: u64,
    ) -> Result<Vec<OperationPreset>, RepositoryError> {
        Ok(self.presets.lock().unwrap().values().cloned().collect())
    }

    async fn delete_preset(&self, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.presets.lock().unwrap().remove(&id).is_some())
    }

    async fn save_recipe(&self, recipe: &Recipe) -> Result<(), RepositoryError> {
        self.recipes
            .lock()
            .unwrap()
            .insert(recipe.id, recipe.clone());
        Ok(())
    }

    async fn find_recipe(&self, id: Uuid) -> Result<Option<Recipe>, RepositoryError> {
        Ok(self.recipes.lock().unwrap().get(&id).cloned())
    }

    async fn list_recipes(
        &self,
        _limit: u32,
        _offset: u64,
    ) -> Result<Vec<Recipe>, RepositoryError> {
        Ok(self.recipes.lock().unwrap().values().cloned().collect())
    }

    async fn delete_recipe(&self, id: Uuid) -> Result<bool, RepositoryError> {
        Ok(self.recipes.lock().unwrap().remove(&id).is_some())
    }

    async fn insert_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError> {
        self.tasks.lock().unwrap().insert(task.id, task.clone());
        Ok(())
    }

    async fn update_task(&self, task: &WorkflowTask) -> Result<(), RepositoryError> {
        self.tasks.lock().unwrap().insert(task.id, task.clone());
        Ok(())
    }

    async fn find_task(&self, id: Uuid) -> Result<Option<WorkflowTask>, RepositoryError> {
        Ok(self.tasks.lock().unwrap().get(&id).cloned())
    }

    async fn list_tasks(
        &self,
        filter: TaskListFilter,
        _limit: u32,
        _offset: u64,
    ) -> Result<Vec<WorkflowTask>, RepositoryError> {
        let tasks = self.tasks.lock().unwrap();
        Ok(tasks
            .values()
            .filter(|task| {
                filter
                    .workflow_id
                    .is_none_or(|workflow_id| task.workflow_id == Some(workflow_id))
                    && filter.status.is_none_or(|status| task.status == status)
                    && filter.stage.is_none_or(|stage| task.stage == stage)
            })
            .cloned()
            .collect())
    }

    async fn count_tasks(&self, filter: TaskListFilter) -> Result<u64, RepositoryError> {
        Ok(self.list_tasks(filter, u32::MAX, 0).await?.len() as u64)
    }

    async fn insert_step_run(&self, run: &StepRun) -> Result<(), RepositoryError> {
        self.step_runs.lock().unwrap().insert(run.id, run.clone());
        Ok(())
    }

    async fn update_step_run(&self, run: &StepRun) -> Result<(), RepositoryError> {
        self.step_runs.lock().unwrap().insert(run.id, run.clone());
        Ok(())
    }

    async fn list_step_runs(&self, task_id: Uuid) -> Result<Vec<StepRun>, RepositoryError> {
        let mut runs: Vec<StepRun> = self
            .step_runs
            .lock()
            .unwrap()
            .values()
            .filter(|run| run.task_id == task_id)
            .cloned()
            .collect();
        runs.sort_by_key(|run| run.created_at);
        Ok(runs)
    }
}

#[derive(Debug, Clone)]
struct Call {
    step_id: String,
    inputs: Vec<String>,
    attempt: u32,
}

#[derive(Default)]
struct TestProcessor {
    calls: Mutex<Vec<Call>>,
    attempts: Mutex<HashMap<String, u32>>,
    fail_until: Mutex<HashMap<String, u32>>,
    non_retryable: Mutex<HashSet<String>>,
    active: AtomicUsize,
    max_active: AtomicUsize,
    delay: Mutex<Duration>,
}

impl TestProcessor {
    fn with_delay(delay: Duration) -> Self {
        Self {
            delay: Mutex::new(delay),
            ..Self::default()
        }
    }

    fn fail_step(&self, step_id: &str, times: u32) {
        self.fail_until
            .lock()
            .unwrap()
            .insert(step_id.to_owned(), times);
    }

    fn non_retryable_step(&self, step_id: &str) {
        self.non_retryable
            .lock()
            .unwrap()
            .insert(step_id.to_owned());
    }

    fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl StepProcessor for TestProcessor {
    async fn process(
        &self,
        request: &ProcessRequest,
        context: &ProcessContext,
    ) -> Result<ProcessOutcome, ProcessError> {
        let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(active, Ordering::SeqCst);
        let delay = *self.delay.lock().unwrap();
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let attempt = context.attempt;
        let count = {
            let mut attempts = self.attempts.lock().unwrap();
            let entry = attempts.entry(request.step_id.clone()).or_insert(0);
            *entry += 1;
            *entry
        };
        self.calls.lock().unwrap().push(Call {
            step_id: request.step_id.clone(),
            inputs: request.inputs.clone(),
            attempt,
        });
        context.info(format!("processing {}", request.step_id));
        context.report_progress(StepProgress {
            percent: Some(50.0),
            message: Some(format!("step {}", request.step_id)),
            ..StepProgress::default()
        });
        self.active.fetch_sub(1, Ordering::SeqCst);

        if self
            .non_retryable
            .lock()
            .unwrap()
            .contains(&request.step_id)
        {
            return Err(ProcessError::NonRetryable(format!(
                "{} failed permanently",
                request.step_id
            )));
        }
        let fail_until = self
            .fail_until
            .lock()
            .unwrap()
            .get(&request.step_id)
            .copied()
            .unwrap_or(0);
        if count <= fail_until {
            return Err(ProcessError::Failed(format!(
                "{} transient failure {count}",
                request.step_id
            )));
        }

        let outputs = request
            .inputs
            .iter()
            .map(|input| format!("{input}->{}", request.step_id))
            .collect::<Vec<_>>();
        Ok(ProcessOutcome {
            outputs: outputs.clone(),
            produced: outputs,
            metadata: Some(serde_json::json!({ "step": request.step_id })),
            ..ProcessOutcome::default()
        })
    }
}

#[derive(Default)]
struct RecordingEvents {
    events: Mutex<Vec<WorkflowEvent>>,
}

#[async_trait]
impl WorkflowEventHook for RecordingEvents {
    async fn record(&self, event: &WorkflowEvent) {
        self.events.lock().unwrap().push(event.clone());
    }
}

fn step(id: &str, depends_on: &[&str]) -> WorkflowStep {
    WorkflowStep {
        id: id.into(),
        processor: ProcessorKind::Thumbnail,
        config: serde_json::json!({}),
        depends_on: depends_on.iter().map(|value| (*value).into()).collect(),
        ..WorkflowStep::default()
    }
}

fn workflow(steps: Vec<WorkflowStep>) -> WorkflowDefinition {
    let mut definition = WorkflowDefinition::new("test workflow", TriggerStage::Segment, steps);
    definition.settings.max_concurrency = 2;
    definition
}

async fn service(
    processor: Arc<TestProcessor>,
) -> (WorkflowService, Arc<MemoryRepository>, Arc<RecordingEvents>) {
    let repository = Arc::new(MemoryRepository::default());
    let events = Arc::new(RecordingEvents::default());
    let service =
        WorkflowService::new(repository.clone(), processor).with_event_hook(events.clone());
    (service, repository, events)
}

#[tokio::test]
async fn dag_runs_in_dependency_order_and_routes_outputs() {
    let processor = Arc::new(TestProcessor::default());
    let (service, repository, _) = service(processor.clone()).await;
    let mut definition = workflow(vec![
        step("upload", &["remux", "thumb"]),
        step("thumb", &["remux"]),
        step("remux", &[]),
    ]);
    definition.settings.max_concurrency = 1;

    let task = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(task.status, TaskStatus::Succeeded);
    let calls = processor.calls();
    let order: Vec<&str> = calls.iter().map(|call| call.step_id.as_str()).collect();
    assert_eq!(order, ["remux", "thumb", "upload"]);
    assert_eq!(calls[0].inputs, ["/rec/a.flv"]);
    assert_eq!(calls[1].inputs, ["/rec/a.flv->remux"]);
    assert_eq!(
        calls[2].inputs,
        ["/rec/a.flv->remux", "/rec/a.flv->remux->thumb"]
    );
    assert_eq!(
        task.outputs,
        [
            "/rec/a.flv->remux->upload",
            "/rec/a.flv->remux->thumb->upload"
        ]
    );
    assert_eq!(task.progress.percent, 100.0);

    let runs = repository.list_step_runs(task.id).await.unwrap();
    assert_eq!(runs.len(), 3);
    assert!(
        runs.iter()
            .all(|run| run.status == StepRunStatus::Succeeded)
    );
    assert!(runs.iter().all(|run| !run.logs.is_empty()));
    assert!(runs.iter().all(|run| run.attempt == 1));
}

#[tokio::test]
async fn cycle_is_rejected_before_a_task_is_created() {
    let processor = Arc::new(TestProcessor::default());
    let (service, repository, _) = service(processor).await;
    let definition = workflow(vec![step("a", &["b"]), step("b", &["a"])]);
    let error = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        WorkflowError::Validation(WorkflowValidationError::Cycle(_))
    ));
    assert!(
        repository
            .list_tasks(TaskListFilter::default(), 100, 0)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn transient_failures_retry_with_backoff_and_record_attempts() {
    let processor = Arc::new(TestProcessor::default());
    processor.fail_step("thumb", 2);
    let (service, repository, events) = service(processor.clone()).await;
    let mut definition = workflow(vec![step("thumb", &[])]);
    definition.settings.retry.max_attempts = 3;
    definition.settings.retry.initial_delay_ms = 1;
    definition.settings.retry.max_delay_ms = 5;

    let task = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(task.status, TaskStatus::Succeeded);
    let calls = processor.calls();
    assert_eq!(calls.len(), 3);
    assert_eq!(
        calls.iter().map(|call| call.attempt).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let runs = repository.list_step_runs(task.id).await.unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].attempt, 3);
    assert_eq!(runs[0].status, StepRunStatus::Succeeded);
    assert!(runs[0].logs.contains("failed"));
    assert!(
        events
            .events
            .lock()
            .unwrap()
            .iter()
            .any(|event| event.kind == WorkflowEventKind::StepRetried)
    );
}

#[tokio::test]
async fn non_retryable_failure_stops_immediately_and_fails_dependents() {
    let processor = Arc::new(TestProcessor::default());
    processor.non_retryable_step("broken");
    let (service, repository, _) = service(processor.clone()).await;
    let mut definition = workflow(vec![
        step("broken", &[]),
        step("after", &["broken"]),
        step("independent", &[]),
    ]);
    definition.settings.retry.max_attempts = 4;
    definition.settings.retry.initial_delay_ms = 1;
    definition.settings.retry.max_delay_ms = 2;
    definition.settings.max_concurrency = 1;

    let task = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(task.status, TaskStatus::Failed);
    assert!(task.failure.as_deref().unwrap_or("").contains("broken"));
    assert_eq!(processor.calls().len(), 2);
    let runs = repository.list_step_runs(task.id).await.unwrap();
    let by_id: HashMap<&str, &StepRun> =
        runs.iter().map(|run| (run.step_id.as_str(), run)).collect();
    assert_eq!(by_id["broken"].status, StepRunStatus::Failed);
    assert_eq!(by_id["broken"].attempt, 1);
    assert_eq!(by_id["after"].status, StepRunStatus::Skipped);
    assert_eq!(by_id["after"].reason.as_deref(), Some("dependency_failed"));
    assert_eq!(by_id["independent"].status, StepRunStatus::Succeeded);
    assert_eq!(task.outputs, ["/rec/a.flv->independent"]);
}

#[tokio::test]
async fn concurrency_is_bounded_by_workflow_settings() {
    let processor = Arc::new(TestProcessor::with_delay(Duration::from_millis(20)));
    let (service, _, _) = service(processor.clone()).await;
    let steps = (0..4)
        .map(|index| step(&format!("step{index}"), &[]))
        .collect();
    let mut definition = workflow(steps);
    definition.settings.max_concurrency = 2;

    let task = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(task.status, TaskStatus::Succeeded);
    assert_eq!(processor.calls().len(), 4);
    assert!(processor.max_active.load(Ordering::SeqCst) <= 2);
    assert_eq!(processor.max_active.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn empty_inputs_skip_normal_steps_but_execute_runs() {
    let processor = Arc::new(TestProcessor::default());
    let (service, repository, _) = service(processor.clone()).await;
    let execute_step = WorkflowStep {
        id: "notify".into(),
        processor: ProcessorKind::Execute,
        config: serde_json::json!({ "command": "echo done" }),
        ..WorkflowStep::default()
    };
    let definition = workflow(vec![step("thumb", &[]), execute_step]);

    let task = service
        .execute_definition(
            &definition,
            Vec::new(),
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(task.status, TaskStatus::Succeeded);
    let calls = processor.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].step_id, "notify");
    assert!(calls[0].inputs.is_empty());
    let runs = repository.list_step_runs(task.id).await.unwrap();
    let by_id: HashMap<&str, &StepRun> =
        runs.iter().map(|run| (run.step_id.as_str(), run)).collect();
    assert_eq!(by_id["thumb"].status, StepRunStatus::Skipped);
    assert_eq!(by_id["thumb"].reason.as_deref(), Some("no_inputs"));
    assert_eq!(by_id["notify"].status, StepRunStatus::Succeeded);
}

#[tokio::test]
async fn step_progress_and_logs_are_persisted() {
    let processor = Arc::new(TestProcessor::default());
    let (service, repository, _) = service(processor).await;
    let definition = workflow(vec![step("thumb", &[])]);

    let task = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    let runs = repository.list_step_runs(task.id).await.unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].progress.message.as_deref(), Some("step thumb"));
    assert!(runs[0].logs.contains("processing thumb"));
    assert_eq!(
        runs[0].metadata,
        Some(serde_json::json!({ "step": "thumb" }))
    );
}

#[tokio::test]
async fn cancelled_task_marks_unstarted_steps_cancelled() {
    let processor = Arc::new(TestProcessor::default());
    let (service, repository, _) = service(processor.clone()).await;
    let definition = workflow(vec![step("a", &[]), step("b", &["a"])]);
    let cancellation = CancellationToken::new();
    cancellation.cancel();

    let task = service
        .execute_definition(
            &definition,
            vec!["/rec/a.flv".into()],
            TaskMetadata::default(),
            cancellation,
        )
        .await
        .unwrap();

    assert_eq!(task.status, TaskStatus::Cancelled);
    assert!(processor.calls().is_empty());
    let runs = repository.list_step_runs(task.id).await.unwrap();
    assert_eq!(runs.len(), 2);
    assert!(
        runs.iter()
            .all(|run| run.status == StepRunStatus::Cancelled)
    );
}

#[tokio::test]
async fn preset_validation_rejects_bad_configuration() {
    let processor = Arc::new(TestProcessor::default());
    let (service, _, _) = service(processor).await;
    let preset = OperationPreset::new(
        "bad zip",
        ProcessorKind::Archive,
        serde_json::json!({ "compression_level": 42 }),
    );
    let error = service.save_preset(&preset).await.unwrap_err();
    assert_eq!(error.code(), "OPERATION_PRESET_CONFIG_INVALID");
}

#[test]
fn stage_input_selection_helpers_route_files() {
    assert_eq!(segment_stage_inputs("/rec/a.flv"), ["/rec/a.flv"]);
    assert_eq!(
        split_segment_stage_inputs(&["/rec/a.flv".into(), "/rec/a.xml".into()]),
        vec![vec!["/rec/a.flv"], vec!["/rec/a.xml"]]
    );
    assert_eq!(
        paired_segment_stage_inputs(&["/rec/a.flv".into()], &["/rec/a.xml".into()]),
        ["/rec/a.flv", "/rec/a.xml"]
    );

    let segments = vec![
        SessionSegmentArtifacts {
            segment_index: 0,
            files: vec!["/rec/a.flv".into(), "/rec/a.xml".into()],
            paired_outputs: vec!["/rec/a_burnin.mp4".into()],
        },
        SessionSegmentArtifacts {
            segment_index: 1,
            files: vec!["/rec/b.flv".into(), "/rec/b.xml".into()],
            paired_outputs: Vec::new(),
        },
    ];
    assert_eq!(
        session_complete_stage_inputs(&segments, &["/rec/a.flv".into()]),
        [
            "/rec/a.xml",
            "/rec/a_burnin.mp4",
            "/rec/b.flv",
            "/rec/b.xml"
        ]
    );
    assert_eq!(
        stage_runs(
            TriggerStage::SessionComplete,
            &[],
            &[],
            &[],
            &segments,
            &["/rec/a.xml".into(), "/rec/b.xml".into()],
        ),
        vec![vec![
            "/rec/a.flv".to_string(),
            "/rec/a_burnin.mp4".to_string(),
            "/rec/b.flv".to_string()
        ]]
    );
    assert_eq!(
        stage_runs(
            TriggerStage::PairedSegment,
            &[],
            &["/rec/a.flv".into()],
            &[],
            &[],
            &[],
        ),
        Vec::<Vec<String>>::new()
    );
}
