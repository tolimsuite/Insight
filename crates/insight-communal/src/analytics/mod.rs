//! Offline video-analysis adapters.

mod frame_extractor;
mod live_frames;
mod vision;

pub use frame_extractor::FfmpegFrameExtractor;
pub use live_frames::FfmpegLiveFrameSampler;
pub use vision::OrtVisionEngine;
