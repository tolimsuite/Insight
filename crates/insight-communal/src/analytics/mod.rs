//! Video-analysis adapters, including the real-time face-box detector.

mod frame_extractor;
mod live_frames;
mod opencv_face_detector;
mod vision;

pub use frame_extractor::FfmpegFrameExtractor;
pub use live_frames::FfmpegLiveFrameSampler;
pub use opencv_face_detector::OpenCvFaceDetector;
pub use vision::OrtVisionEngine;
