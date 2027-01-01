//! Video-analysis adapters, including the real-time face-box detector.

mod frame_extractor;
mod live_frames;
mod vision;
mod yunet_face_detector;

pub use frame_extractor::FfmpegFrameExtractor;
pub use live_frames::FfmpegLiveFrameSampler;
pub use vision::OrtVisionEngine;
pub use yunet_face_detector::YuNetFaceDetector;
