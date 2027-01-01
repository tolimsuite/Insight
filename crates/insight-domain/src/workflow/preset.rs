//! Reusable operation presets and multi-stage recipes.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use super::definition::{TriggerStage, WorkflowDefinition, WorkflowValidationError};
use super::processor::{ProcessorKind, decode_execute_config};

const MAX_PRESET_NAME_LEN: usize = 200;
const MAX_RECIPE_STAGES: usize = 3;

fn default_preset_id() -> Uuid {
    Uuid::now_v7()
}

fn default_now() -> DateTime<Utc> {
    Utc::now()
}

/// Reusable single-step processor configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OperationPreset {
    #[serde(default = "default_preset_id")]
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub processor: ProcessorKind,
    pub config: Value,
    pub built_in: bool,
    #[serde(default = "default_now")]
    pub created_at: DateTime<Utc>,
    #[serde(default = "default_now")]
    pub updated_at: DateTime<Utc>,
}

impl Default for OperationPreset {
    fn default() -> Self {
        Self {
            id: default_preset_id(),
            name: String::new(),
            description: None,
            processor: ProcessorKind::Remux,
            config: Value::Null,
            built_in: false,
            created_at: default_now(),
            updated_at: default_now(),
        }
    }
}

impl OperationPreset {
    /// Create a custom preset with a fresh identifier.
    pub fn new(name: impl Into<String>, processor: ProcessorKind, config: Value) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::now_v7(),
            name: name.into(),
            description: None,
            processor,
            config,
            built_in: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// Validate the preset name and processor configuration.
    pub fn validate(&self) -> Result<(), RecipeValidationError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(RecipeValidationError::EmptyPresetName);
        }
        if name.chars().count() > MAX_PRESET_NAME_LEN {
            return Err(RecipeValidationError::PresetNameTooLong);
        }
        let result = match self.processor {
            ProcessorKind::Execute => decode_execute_config(&self.config)
                .map_err(|error| error.to_string())
                .and_then(|config| config.validate()),
            _ => self.processor.validate_config(&self.config),
        };
        result.map_err(|message| RecipeValidationError::InvalidPresetConfig {
            preset: self.id,
            message,
        })
    }
}

/// A workflow tied to one trigger stage inside a recipe.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeStage {
    pub stage: TriggerStage,
    pub workflow: WorkflowDefinition,
}

/// Reusable multi-stage post-processing plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    #[serde(default = "default_preset_id")]
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub stages: Vec<RecipeStage>,
    pub built_in: bool,
    #[serde(default = "default_now")]
    pub created_at: DateTime<Utc>,
    #[serde(default = "default_now")]
    pub updated_at: DateTime<Utc>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            id: default_preset_id(),
            name: String::new(),
            description: None,
            stages: Vec::new(),
            built_in: false,
            created_at: default_now(),
            updated_at: default_now(),
        }
    }
}

impl Recipe {
    /// Create a recipe with a fresh identifier.
    pub fn new(name: impl Into<String>, stages: Vec<RecipeStage>) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::now_v7(),
            name: name.into(),
            description: None,
            stages,
            built_in: false,
            created_at: now,
            updated_at: now,
        }
    }

    /// Return the workflow configured for `stage`, if any.
    pub fn workflow_for(&self, stage: TriggerStage) -> Option<&WorkflowDefinition> {
        self.stages
            .iter()
            .find(|entry| entry.stage == stage)
            .map(|entry| &entry.workflow)
    }

    /// Validate the recipe name, unique stages, and each stage workflow.
    pub fn validate(&self) -> Result<(), RecipeValidationError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(RecipeValidationError::EmptyRecipeName);
        }
        if name.chars().count() > MAX_PRESET_NAME_LEN {
            return Err(RecipeValidationError::RecipeNameTooLong);
        }
        if self.stages.is_empty() {
            return Err(RecipeValidationError::EmptyStages);
        }
        if self.stages.len() > MAX_RECIPE_STAGES {
            return Err(RecipeValidationError::TooManyStages);
        }
        let mut seen = Vec::with_capacity(self.stages.len());
        for entry in &self.stages {
            if seen.contains(&entry.stage) {
                return Err(RecipeValidationError::DuplicateStage(entry.stage));
            }
            seen.push(entry.stage);
            if entry.workflow.trigger_stage != entry.stage {
                return Err(RecipeValidationError::StageMismatch {
                    stage: entry.stage,
                    workflow_id: entry.workflow.id,
                });
            }
            entry.workflow.validate()?;
        }
        Ok(())
    }
}

/// Validation failures for operation presets and recipes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RecipeValidationError {
    #[error("operation preset name must not be empty")]
    EmptyPresetName,
    #[error("operation preset name exceeds {MAX_PRESET_NAME_LEN} characters")]
    PresetNameTooLong,
    #[error("operation preset `{preset}` has invalid configuration: {message}")]
    InvalidPresetConfig { preset: Uuid, message: String },
    #[error("recipe name must not be empty")]
    EmptyRecipeName,
    #[error("recipe name exceeds {MAX_PRESET_NAME_LEN} characters")]
    RecipeNameTooLong,
    #[error("recipe must contain at least one stage")]
    EmptyStages,
    #[error("recipe exceeds {MAX_RECIPE_STAGES} stages")]
    TooManyStages,
    #[error("recipe stage `{}` appears more than once", .0.as_str())]
    DuplicateStage(TriggerStage),
    #[error(
        "recipe stage `{}` does not match workflow `{workflow_id}` trigger stage",
        .stage.as_str()
    )]
    StageMismatch {
        stage: TriggerStage,
        workflow_id: Uuid,
    },
    #[error(transparent)]
    Workflow(#[from] WorkflowValidationError),
}

impl RecipeValidationError {
    /// Stable machine-readable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::EmptyPresetName => "OPERATION_PRESET_NAME_EMPTY",
            Self::PresetNameTooLong => "OPERATION_PRESET_NAME_TOO_LONG",
            Self::InvalidPresetConfig { .. } => "OPERATION_PRESET_CONFIG_INVALID",
            Self::EmptyRecipeName => "RECIPE_NAME_EMPTY",
            Self::RecipeNameTooLong => "RECIPE_NAME_TOO_LONG",
            Self::EmptyStages => "RECIPE_STAGES_EMPTY",
            Self::TooManyStages => "RECIPE_STAGES_TOO_MANY",
            Self::DuplicateStage(_) => "RECIPE_STAGE_DUPLICATE",
            Self::StageMismatch { .. } => "RECIPE_STAGE_MISMATCH",
            Self::Workflow(error) => error.code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::{ProcessorKind, WorkflowStep};

    fn workflow(stage: TriggerStage) -> WorkflowDefinition {
        WorkflowDefinition::new(
            "stage workflow",
            stage,
            vec![WorkflowStep {
                id: "delete".into(),
                processor: ProcessorKind::Delete,
                config: serde_json::json!({}),
                ..WorkflowStep::default()
            }],
        )
    }

    #[test]
    fn preset_validates_processor_config() {
        let preset = OperationPreset::new(
            "zip",
            ProcessorKind::Archive,
            serde_json::json!({ "compression_level": 3 }),
        );
        assert!(preset.validate().is_ok());

        let invalid = OperationPreset::new(
            "zip",
            ProcessorKind::Archive,
            serde_json::json!({ "compression_level": 99 }),
        );
        assert!(matches!(
            invalid.validate().unwrap_err(),
            RecipeValidationError::InvalidPresetConfig { .. }
        ));
    }

    #[test]
    fn recipe_validates_unique_stages_and_trigger_match() {
        let recipe = Recipe::new(
            "archive",
            vec![RecipeStage {
                stage: TriggerStage::Segment,
                workflow: workflow(TriggerStage::Segment),
            }],
        );
        assert!(recipe.validate().is_ok());

        let mismatch = Recipe::new(
            "archive",
            vec![RecipeStage {
                stage: TriggerStage::Segment,
                workflow: workflow(TriggerStage::SessionComplete),
            }],
        );
        assert!(matches!(
            mismatch.validate().unwrap_err(),
            RecipeValidationError::StageMismatch { .. }
        ));

        let duplicate = Recipe::new(
            "archive",
            vec![
                RecipeStage {
                    stage: TriggerStage::Segment,
                    workflow: workflow(TriggerStage::Segment),
                },
                RecipeStage {
                    stage: TriggerStage::Segment,
                    workflow: workflow(TriggerStage::Segment),
                },
            ],
        );
        assert_eq!(
            duplicate.validate().unwrap_err(),
            RecipeValidationError::DuplicateStage(TriggerStage::Segment)
        );
    }
}
