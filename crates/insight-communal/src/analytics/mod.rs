//! Offline video-analysis adapters.

mod frame_extractor;
mod vision;

pub use frame_extractor::FfmpegFrameExtractor;
pub use vision::OrtVisionEngine;
