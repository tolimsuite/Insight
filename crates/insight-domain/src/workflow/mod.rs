//! Post-processing workflows: processor configuration, DAG definitions, routing,
//! presets, recipes, and persisted task records.

mod definition;
mod preset;
mod processor;
mod routing;
mod task;

pub use definition::{
    DEFAULT_MAX_CONCURRENCY, MAX_CONCURRENCY, MAX_WORKFLOW_STEPS, RetryPolicy, TriggerStage,
    WorkflowDefinition, WorkflowSettings, WorkflowStep, WorkflowValidationError,
};
pub use preset::{OperationPreset, Recipe, RecipeStage, RecipeValidationError};
pub use processor::{
    ArchiveConfig, ArchiveFormat, AssBurninConfig, AssMatchStrategy, AudioCodec,
    AudioExtractConfig, AudioFormat, CopyMoveConfig, CopyMoveOperation, DanmakuResolutionMode,
    DanmakuToAssConfig, DeleteConfig, EncoderFamily, EncoderPreset, ExecuteConfig,
    HardwareAcceleration, MergeConfig, MetadataConfig, ProcessorKind, RemuxConfig, StrmConfig,
    ThumbnailConfig, TimeAnchor, VideoCodec, decode_step_config,
};
pub use routing::{
    FileKind, FileRouting, OutputMode, deduplicate_paths, resolve_step_inputs, terminal_outputs,
};
pub use task::{
    MAX_STEP_LOG_BYTES, SkippedFile, StepProgress, StepRun, StepRunStatus, TaskMetadata,
    TaskProgress, TaskStatus, WorkflowTask,
};
