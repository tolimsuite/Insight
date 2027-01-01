//! Post-processing workflow execution.
//!
//! The runner implements the application step processor port using external
//! FFmpeg/FFprobe binaries for media operations and in-process Rust for file,
//! archive, danmaku, and command steps.

mod archive;
mod danmaku;
mod execute;
mod ffmpeg;
mod files;
mod media;
mod paths;
mod process;
mod processor;
mod redact;

pub use processor::{WorkflowProcessorRunner, WorkflowToolConfig};
