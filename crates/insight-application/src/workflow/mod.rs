//! Post-processing workflow service, DAG executor, task queue, and processor ports.

mod event;
mod ports;
mod processor;
mod queue;
mod service;
mod stage;

#[cfg(test)]
mod tests;

pub use event::{WorkflowEvent, WorkflowEventHook, WorkflowEventKind};
pub use ports::{TaskListFilter, WorkflowError, WorkflowRepository, WorkflowService};
pub use processor::{
    ProcessContext, ProcessError, ProcessOutcome, ProcessRequest, StepEvent, StepLogLevel,
    StepProcessor,
};
pub use queue::{QueuedTask, TaskQueue};
pub use stage::{
    SessionSegmentArtifacts, paired_segment_stage_inputs, paired_stage_is_runnable,
    resolve_step_inputs, segment_stage_inputs, session_complete_stage_inputs,
    split_segment_stage_inputs, stage_runs, step_routing, terminal_outputs,
};
