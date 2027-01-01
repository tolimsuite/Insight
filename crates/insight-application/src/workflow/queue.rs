//! Bounded-concurrency task queue backed by [`WorkflowService`].

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use insight_domain::workflow::{TaskMetadata, WorkflowDefinition, WorkflowTask};

use super::ports::WorkflowError;
use super::service::WorkflowService;

/// Handle to a task submitted to the queue.
pub struct QueuedTask {
    task_id: Uuid,
    cancellation: CancellationToken,
    handle: JoinHandle<Result<WorkflowTask, WorkflowError>>,
}

impl QueuedTask {
    /// Identifier of the persisted task.
    pub fn task_id(&self) -> Uuid {
        self.task_id
    }

    /// Request cancellation of the running task.
    pub fn cancel(&self) {
        self.cancellation.cancel();
    }

    /// Wait until the task finishes.
    pub async fn wait(self) -> Result<WorkflowTask, WorkflowError> {
        self.handle
            .await
            .map_err(|error| WorkflowError::Execution(format!("task join failed: {error}")))?
    }
}

/// Queue that bounds concurrently executing tasks and tracks cancellation.
#[derive(Clone)]
pub struct TaskQueue {
    service: Arc<WorkflowService>,
    permits: Arc<Semaphore>,
    active: Arc<Mutex<HashMap<Uuid, CancellationToken>>>,
}

impl TaskQueue {
    /// Create a queue allowing at most `max_concurrent_tasks` running tasks.
    pub fn new(service: Arc<WorkflowService>, max_concurrent_tasks: usize) -> Self {
        Self {
            service,
            permits: Arc::new(Semaphore::new(max_concurrent_tasks.max(1))),
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn active_guard(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, CancellationToken>> {
        self.active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Create a task and enqueue it for execution.
    pub async fn submit(
        &self,
        workflow: &WorkflowDefinition,
        inputs: Vec<String>,
        metadata: TaskMetadata,
    ) -> Result<QueuedTask, WorkflowError> {
        let task = self.service.create_task(workflow, inputs, metadata).await?;
        Ok(self.spawn_task(task.id))
    }

    /// Enqueue an already persisted task id for execution.
    pub fn submit_task(&self, task_id: Uuid) -> QueuedTask {
        self.spawn_task(task_id)
    }

    fn spawn_task(&self, task_id: Uuid) -> QueuedTask {
        let cancellation = CancellationToken::new();
        self.active_guard().insert(task_id, cancellation.clone());
        let service = Arc::clone(&self.service);
        let permits = Arc::clone(&self.permits);
        let active = Arc::clone(&self.active);
        let token = cancellation.clone();
        let handle = tokio::spawn(async move {
            let result = async {
                let _permit = permits
                    .acquire_owned()
                    .await
                    .map_err(|_| WorkflowError::Execution("task queue was closed".into()))?;
                service.execute_task_with_cancel(task_id, token).await
            }
            .await;
            active
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .remove(&task_id);
            result
        });
        QueuedTask {
            task_id,
            cancellation,
            handle,
        }
    }

    /// Request cancellation of an active task. Returns whether it was active.
    pub fn cancel(&self, task_id: Uuid) -> bool {
        let guard = self.active_guard();
        match guard.get(&task_id) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    /// Whether a task is currently queued or running.
    pub fn is_active(&self, task_id: Uuid) -> bool {
        self.active_guard().contains_key(&task_id)
    }

    /// Number of tasks waiting for or holding a permit.
    pub fn active_count(&self) -> usize {
        self.active_guard().len()
    }
}
