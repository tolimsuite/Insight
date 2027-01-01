//! Workflow DAG definition, trigger stages, retry/timeout settings, and validation.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use super::processor::{ProcessorKind, decode_execute_config};

/// Maximum number of steps accepted in one workflow.
pub const MAX_WORKFLOW_STEPS: usize = 256;
/// Default maximum number of concurrently running steps in one task.
pub const DEFAULT_MAX_CONCURRENCY: u16 = 2;
/// Maximum configurable step concurrency.
pub const MAX_CONCURRENCY: u16 = 32;
const MAX_STEP_ID_LEN: usize = 128;
const MAX_WORKFLOW_NAME_LEN: usize = 200;

/// Stage at which a workflow is triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerStage {
    /// One file finished arriving for a segment (video or danmaku separately).
    #[default]
    Segment,
    /// Both video and danmaku for a segment are ready.
    PairedSegment,
    /// The live session ended and all earlier stage outputs are available.
    SessionComplete,
}

impl TriggerStage {
    /// Stable value stored in PostgreSQL.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Segment => "segment",
            Self::PairedSegment => "paired_segment",
            Self::SessionComplete => "session_complete",
        }
    }

    /// Parse a stored or wire stage name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "segment" => Some(Self::Segment),
            "paired_segment" | "paired" => Some(Self::PairedSegment),
            "session_complete" | "session" => Some(Self::SessionComplete),
            _ => None,
        }
    }
}

/// Bounded exponential retry policy for a workflow or a single step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RetryPolicy {
    /// Total attempts including the first one. `1` disables retries.
    pub max_attempts: u32,
    /// Delay before the second attempt in milliseconds.
    pub initial_delay_ms: u64,
    /// Upper bound for any retry delay in milliseconds.
    pub max_delay_ms: u64,
    /// Exponential multiplier applied for each subsequent attempt.
    pub multiplier: f64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 1,
            initial_delay_ms: 1_000,
            max_delay_ms: 30_000,
            multiplier: 2.0,
        }
    }
}

impl RetryPolicy {
    /// Validate policy bounds.
    pub fn validate(&self) -> Result<(), WorkflowValidationError> {
        if !(1..=32).contains(&self.max_attempts) {
            return Err(WorkflowValidationError::InvalidRetry(
                "max_attempts must be between 1 and 32".into(),
            ));
        }
        if self.max_delay_ms < self.initial_delay_ms {
            return Err(WorkflowValidationError::InvalidRetry(
                "max_delay_ms must be greater than or equal to initial_delay_ms".into(),
            ));
        }
        if !self.multiplier.is_finite() || self.multiplier < 1.0 || self.multiplier > 10.0 {
            return Err(WorkflowValidationError::InvalidRetry(
                "multiplier must be a finite number between 1.0 and 10.0".into(),
            ));
        }
        Ok(())
    }

    /// Delay before retrying after `attempt` (1-based attempt number that just failed).
    pub fn delay_after_attempt(&self, attempt: u32) -> Duration {
        let exponent = attempt.saturating_sub(1).min(32) as i32;
        let raw = (self.initial_delay_ms as f64) * self.multiplier.powi(exponent);
        let capped = if raw.is_finite() {
            raw.min(self.max_delay_ms as f64).max(0.0)
        } else {
            self.max_delay_ms as f64
        };
        Duration::from_millis(capped as u64)
    }
}

/// Workflow-level concurrency, retry, and timeout settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowSettings {
    /// Maximum number of steps that may run concurrently in one task.
    pub max_concurrency: u16,
    /// Default retry policy for steps without their own policy.
    pub retry: RetryPolicy,
    /// Default timeout in seconds for each step attempt.
    pub timeout_secs: Option<u64>,
}

impl Default for WorkflowSettings {
    fn default() -> Self {
        Self {
            max_concurrency: DEFAULT_MAX_CONCURRENCY,
            retry: RetryPolicy::default(),
            timeout_secs: None,
        }
    }
}

impl WorkflowSettings {
    /// Validate concurrency, retry, and timeout bounds.
    pub fn validate(&self) -> Result<(), WorkflowValidationError> {
        if self.max_concurrency == 0 || self.max_concurrency > MAX_CONCURRENCY {
            return Err(WorkflowValidationError::InvalidMaxConcurrency(
                self.max_concurrency,
            ));
        }
        self.retry.validate()?;
        if self.timeout_secs == Some(0) {
            return Err(WorkflowValidationError::InvalidTimeout);
        }
        Ok(())
    }
}

/// One step in a workflow DAG.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowStep {
    /// Unique step identifier within the workflow.
    pub id: String,
    /// Optional display name.
    pub name: Option<String>,
    /// Processor executed by this step.
    pub processor: ProcessorKind,
    /// Processor configuration JSON.
    pub config: Value,
    /// Direct dependencies whose outputs become this step's inputs.
    pub depends_on: Vec<String>,
    /// Step-level retry override.
    pub retry: Option<RetryPolicy>,
    /// Step-level timeout override in seconds.
    pub timeout_secs: Option<u64>,
    /// Also hand this step's outputs to the next stage even when it is not a leaf.
    pub forward_to_next_stage: bool,
}

/// Validated post-processing workflow DAG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkflowDefinition {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub trigger_stage: TriggerStage,
    pub steps: Vec<WorkflowStep>,
    pub settings: WorkflowSettings,
}

impl Default for WorkflowDefinition {
    fn default() -> Self {
        Self {
            id: Uuid::now_v7(),
            name: String::new(),
            description: None,
            trigger_stage: TriggerStage::Segment,
            steps: Vec::new(),
            settings: WorkflowSettings::default(),
        }
    }
}

impl WorkflowDefinition {
    /// Create a workflow definition with a fresh identifier.
    pub fn new(
        name: impl Into<String>,
        trigger_stage: TriggerStage,
        steps: Vec<WorkflowStep>,
    ) -> Self {
        Self {
            id: Uuid::now_v7(),
            name: name.into(),
            description: None,
            trigger_stage,
            steps,
            settings: WorkflowSettings::default(),
        }
    }

    /// Find a step by identifier.
    pub fn step(&self, id: &str) -> Option<&WorkflowStep> {
        self.steps.iter().find(|step| step.id == id)
    }

    fn validate_structure(&self) -> Result<(), WorkflowValidationError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(WorkflowValidationError::EmptyName);
        }
        if name.chars().count() > MAX_WORKFLOW_NAME_LEN {
            return Err(WorkflowValidationError::NameTooLong);
        }
        if self.steps.len() > MAX_WORKFLOW_STEPS {
            return Err(WorkflowValidationError::TooManySteps);
        }
        self.settings.validate()?;

        let mut ids = HashSet::new();
        for (index, step) in self.steps.iter().enumerate() {
            let id = step.id.trim();
            if id.is_empty() {
                return Err(WorkflowValidationError::EmptyStepId { index });
            }
            if id.chars().count() > MAX_STEP_ID_LEN {
                return Err(WorkflowValidationError::StepIdTooLong {
                    step: id.to_owned(),
                });
            }
            if !ids.insert(step.id.as_str()) {
                return Err(WorkflowValidationError::DuplicateStepId(step.id.clone()));
            }
            if step.timeout_secs == Some(0) {
                return Err(WorkflowValidationError::InvalidTimeout);
            }
            if let Some(retry) = &step.retry {
                retry.validate()?;
            }
        }

        for step in &self.steps {
            let mut dependencies = HashSet::new();
            for dependency in &step.depends_on {
                if dependency == &step.id {
                    return Err(WorkflowValidationError::SelfDependency(step.id.clone()));
                }
                if !dependencies.insert(dependency.as_str()) {
                    return Err(WorkflowValidationError::DuplicateDependency {
                        step: step.id.clone(),
                        dependency: dependency.clone(),
                    });
                }
                if !ids.contains(dependency.as_str()) {
                    return Err(WorkflowValidationError::UnknownDependency {
                        step: step.id.clone(),
                        dependency: dependency.clone(),
                    });
                }
            }
            let config_result = match step.processor {
                ProcessorKind::Execute => decode_execute_config(&step.config)
                    .map_err(|error| error.to_string())
                    .and_then(|config| config.validate()),
                _ => step.processor.validate_config(&step.config),
            };
            config_result.map_err(|message| WorkflowValidationError::InvalidProcessorConfig {
                step: step.id.clone(),
                message,
            })?;
        }
        Ok(())
    }

    /// Validate the workflow and return step indices in a deterministic topological order.
    pub fn topological_indices(&self) -> Result<Vec<usize>, WorkflowValidationError> {
        self.validate_structure()?;
        let mut index_by_id: HashMap<&str, usize> = HashMap::with_capacity(self.steps.len());
        for (index, step) in self.steps.iter().enumerate() {
            index_by_id.insert(step.id.as_str(), index);
        }
        let mut indegree = vec![0_usize; self.steps.len()];
        let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); self.steps.len()];
        for (index, step) in self.steps.iter().enumerate() {
            indegree[index] = step.depends_on.len();
            for dependency in &step.depends_on {
                let Some(&dependency_index) = index_by_id.get(dependency.as_str()) else {
                    return Err(WorkflowValidationError::UnknownDependency {
                        step: step.id.clone(),
                        dependency: dependency.clone(),
                    });
                };
                dependents[dependency_index].push(index);
            }
        }
        let mut queue: VecDeque<usize> = indegree
            .iter()
            .enumerate()
            .filter_map(|(index, degree)| (*degree == 0).then_some(index))
            .collect();
        let mut order = Vec::with_capacity(self.steps.len());
        while let Some(index) = queue.pop_front() {
            order.push(index);
            for &dependent in &dependents[index] {
                indegree[dependent] -= 1;
                if indegree[dependent] == 0 {
                    queue.push_back(dependent);
                }
            }
        }
        if order.len() != self.steps.len() {
            let cycle = indegree
                .iter()
                .enumerate()
                .filter_map(|(index, degree)| {
                    if *degree > 0 {
                        Some(self.steps[index].id.clone())
                    } else {
                        None
                    }
                })
                .collect();
            return Err(WorkflowValidationError::Cycle(cycle));
        }
        Ok(order)
    }

    /// Validate the workflow and return its steps in deterministic topological order.
    pub fn topological_order(&self) -> Result<Vec<&WorkflowStep>, WorkflowValidationError> {
        let indices = self.topological_indices()?;
        Ok(indices
            .into_iter()
            .map(|index| &self.steps[index])
            .collect())
    }

    /// Validate the workflow definition.
    pub fn validate(&self) -> Result<(), WorkflowValidationError> {
        self.topological_indices().map(|_| ())
    }
}

/// Workflow definition validation failures.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum WorkflowValidationError {
    #[error("workflow name must not be empty")]
    EmptyName,
    #[error("workflow name exceeds {MAX_WORKFLOW_NAME_LEN} characters")]
    NameTooLong,
    #[error("workflow exceeds {MAX_WORKFLOW_STEPS} steps")]
    TooManySteps,
    #[error("step at index {index} has an empty id")]
    EmptyStepId { index: usize },
    #[error("step id `{step}` exceeds {MAX_STEP_ID_LEN} characters")]
    StepIdTooLong { step: String },
    #[error("duplicate step id `{0}`")]
    DuplicateStepId(String),
    #[error("step `{step}` depends on missing step `{dependency}`")]
    UnknownDependency { step: String, dependency: String },
    #[error("step `{0}` cannot depend on itself")]
    SelfDependency(String),
    #[error("step `{step}` lists dependency `{dependency}` more than once")]
    DuplicateDependency { step: String, dependency: String },
    #[error("workflow contains a dependency cycle: {0:?}")]
    Cycle(Vec<String>),
    #[error("max_concurrency {0} must be between 1 and {MAX_CONCURRENCY}")]
    InvalidMaxConcurrency(u16),
    #[error("invalid retry policy: {0}")]
    InvalidRetry(String),
    #[error("timeout_secs must be greater than zero")]
    InvalidTimeout,
    #[error("step `{step}` has invalid processor configuration: {message}")]
    InvalidProcessorConfig { step: String, message: String },
}

impl WorkflowValidationError {
    /// Stable machine-readable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::EmptyName => "WORKFLOW_NAME_EMPTY",
            Self::NameTooLong => "WORKFLOW_NAME_TOO_LONG",
            Self::TooManySteps => "WORKFLOW_TOO_MANY_STEPS",
            Self::EmptyStepId { .. } => "WORKFLOW_STEP_ID_EMPTY",
            Self::StepIdTooLong { .. } => "WORKFLOW_STEP_ID_TOO_LONG",
            Self::DuplicateStepId(_) => "WORKFLOW_STEP_ID_DUPLICATE",
            Self::UnknownDependency { .. } => "WORKFLOW_DEPENDENCY_UNKNOWN",
            Self::SelfDependency(_) => "WORKFLOW_DEPENDENCY_SELF",
            Self::DuplicateDependency { .. } => "WORKFLOW_DEPENDENCY_DUPLICATE",
            Self::Cycle(_) => "WORKFLOW_DEPENDENCY_CYCLE",
            Self::InvalidMaxConcurrency(_) => "WORKFLOW_CONCURRENCY_INVALID",
            Self::InvalidRetry(_) => "WORKFLOW_RETRY_INVALID",
            Self::InvalidTimeout => "WORKFLOW_TIMEOUT_INVALID",
            Self::InvalidProcessorConfig { .. } => "WORKFLOW_PROCESSOR_CONFIG_INVALID",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::ProcessorKind;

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
        WorkflowDefinition::new("test", TriggerStage::Segment, steps)
    }

    #[test]
    fn topological_order_places_dependencies_first() {
        let definition = workflow(vec![
            step("thumb", &["remux"]),
            step("archive", &["thumb"]),
            step("remux", &[]),
        ]);
        let order = definition
            .topological_order()
            .unwrap()
            .into_iter()
            .map(|step| step.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(order, ["remux", "thumb", "archive"]);
    }

    #[test]
    fn topological_order_is_stable_for_independent_steps() {
        let definition = workflow(vec![step("first", &[]), step("second", &[])]);
        let order: Vec<_> = definition
            .topological_order()
            .unwrap()
            .into_iter()
            .map(|step| step.id.as_str())
            .collect();
        assert_eq!(order, ["first", "second"]);
    }

    #[test]
    fn cycle_is_rejected_with_involved_steps() {
        let definition = workflow(vec![
            step("a", &["c"]),
            step("b", &["a"]),
            step("c", &["b"]),
        ]);
        assert_eq!(
            definition.validate().unwrap_err(),
            WorkflowValidationError::Cycle(vec!["a".into(), "b".into(), "c".into()])
        );
    }

    #[test]
    fn missing_dependency_is_rejected() {
        let definition = workflow(vec![step("a", &["missing"])]);
        assert_eq!(
            definition.validate().unwrap_err(),
            WorkflowValidationError::UnknownDependency {
                step: "a".into(),
                dependency: "missing".into()
            }
        );
    }

    #[test]
    fn duplicate_and_self_dependencies_are_rejected() {
        let duplicate = workflow(vec![step("a", &[]), step("b", &["a", "a"])]);
        assert!(matches!(
            duplicate.validate().unwrap_err(),
            WorkflowValidationError::DuplicateDependency { .. }
        ));
        let own = WorkflowDefinition::new("self", TriggerStage::Segment, vec![step("a", &["a"])]);
        assert_eq!(
            own.validate().unwrap_err(),
            WorkflowValidationError::SelfDependency("a".into())
        );
    }

    #[test]
    fn duplicate_step_ids_are_rejected() {
        let definition = workflow(vec![step("a", &[]), step("a", &[])]);
        assert_eq!(
            definition.validate().unwrap_err(),
            WorkflowValidationError::DuplicateStepId("a".into())
        );
    }

    #[test]
    fn retry_delay_backs_off_and_caps() {
        let policy = RetryPolicy {
            max_attempts: 5,
            initial_delay_ms: 100,
            max_delay_ms: 350,
            multiplier: 2.0,
        };
        assert_eq!(policy.delay_after_attempt(0), Duration::from_millis(100));
        assert_eq!(policy.delay_after_attempt(1), Duration::from_millis(100));
        assert_eq!(policy.delay_after_attempt(2), Duration::from_millis(200));
        assert_eq!(policy.delay_after_attempt(3), Duration::from_millis(350));
        assert_eq!(policy.delay_after_attempt(10), Duration::from_millis(350));
    }

    #[test]
    fn invalid_processor_config_is_rejected() {
        let definition = workflow(vec![WorkflowStep {
            id: "enc".into(),
            processor: ProcessorKind::Archive,
            config: serde_json::json!({ "compression_level": 12 }),
            ..WorkflowStep::default()
        }]);
        assert!(matches!(
            definition.validate().unwrap_err(),
            WorkflowValidationError::InvalidProcessorConfig { .. }
        ));
    }
}
