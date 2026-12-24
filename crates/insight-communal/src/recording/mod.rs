//! FFmpeg recorder and object-storage adapter for finalized segments.

mod ffmpeg;
mod storage;

pub use ffmpeg::FfmpegLiveRecorder;
pub use storage::{OpenDalRecordingStorage, OpenDalRecordingStorageFactory};
