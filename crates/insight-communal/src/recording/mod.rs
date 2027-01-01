//! FFmpeg/Mesio recorders, direct download adapters and object storage.

mod direct_download;
mod ffmpeg;
mod mesio;
mod mesio_config;
mod storage;

use std::path::PathBuf;
use std::sync::Arc;

use insight_application::recording::{LiveRecorder, RecordingEngineRegistry};
use insight_domain::engine::{EngineConfig, EngineKind, EngineSelectionConfig};

pub use direct_download::{
    DirectDownloadExecutorRouter, FfmpegDirectDownloadExecutor, HttpDirectDownloadProbe,
    MesioDirectDownloadExecutor, default_direct_download_executor,
};
pub use ffmpeg::FfmpegLiveRecorder;
pub use mesio::MesioLiveRecorder;
pub use storage::{OpenDalRecordingStorage, OpenDalRecordingStorageFactory};

/// Build a recording engine registry with both FFmpeg and Mesio recorders and
/// layered engine selection.
pub fn recording_engine_registry(
    spool_root: PathBuf,
    mesio_config: EngineConfig,
    selection: EngineSelectionConfig,
) -> RecordingEngineRegistry {
    let ffmpeg: Arc<dyn LiveRecorder> = Arc::new(FfmpegLiveRecorder::new(spool_root.clone()));
    let mesio: Arc<dyn LiveRecorder> = Arc::new(MesioLiveRecorder::new(spool_root, mesio_config));
    RecordingEngineRegistry::new(EngineKind::Ffmpeg, Arc::clone(&ffmpeg))
        .with_recorder(EngineKind::Mesio, mesio)
        .with_recorder(EngineKind::Ffmpeg, ffmpeg)
        .with_selection(selection)
}
