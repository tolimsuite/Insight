//! Bundled OpenCV YuNet face-box detection for real-time host presence.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use insight_application::analytics::{
    AnalyticsError, FaceBoxDetector, RawVisualDetection, SampledFrame,
};
use insight_domain::analytics::NormalizedBox;
use opencv::core::{Mat, Ptr, Size, VecN};
use opencv::objdetect::FaceDetectorYN;
use opencv::prelude::*;
use sha2::{Digest, Sha256};

const MODEL_BYTES: &[u8] = include_bytes!("../../assets/face_detection_yunet_2023mar.onnx");
const MODEL_SHA256: &str = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4";
const SCORE_THRESHOLD: f32 = 0.85;
const NMS_THRESHOLD: f32 = 0.3;
const TOP_K: i32 = 5000;
const INITIAL_INPUT_SIZE: i32 = 320;
static NEXT_MODEL_FILE: AtomicU64 = AtomicU64::new(0);

/// OpenCV YuNet face-box detector for real-time presence.
///
/// The official OpenCV Zoo `face_detection_yunet_2023mar.onnx` model is bundled and needs no
/// model path, digest, embedding, or host-face enrollment from configuration.
pub struct OpenCvFaceDetector {
    detector: Mutex<Ptr<FaceDetectorYN>>,
}

fn read_face_value(faces: &Mat, row: i32, column: i32) -> Result<f32, AnalyticsError> {
    faces.at_2d::<f32>(row, column).copied().map_err(|error| {
        AnalyticsError::Inference(format!("read OpenCV YuNet face result: {error}"))
    })
}

fn model_digest_hex() -> String {
    use std::fmt::Write as _;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(MODEL_BYTES) {
        write!(&mut digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

impl OpenCvFaceDetector {
    /// Load the bundled YuNet model into a reusable OpenCV face detector.
    pub fn new() -> Result<Self, AnalyticsError> {
        if model_digest_hex() != MODEL_SHA256 {
            return Err(AnalyticsError::Inference(
                "bundled OpenCV YuNet model failed SHA-256 verification".to_string(),
            ));
        }
        let sequence = NEXT_MODEL_FILE.fetch_add(1, Ordering::Relaxed);
        let model_path = std::env::temp_dir().join(format!(
            "insight-yunet-{}-{sequence}.onnx",
            std::process::id()
        ));
        std::fs::write(&model_path, MODEL_BYTES).map_err(|error| {
            AnalyticsError::Inference(format!("prepare OpenCV YuNet model: {error}"))
        })?;
        let model_path = model_path.to_str().ok_or_else(|| {
            AnalyticsError::Inference("OpenCV YuNet model path is not valid UTF-8".to_string())
        })?;
        let detector = FaceDetectorYN::create(
            model_path,
            "",
            Size::new(INITIAL_INPUT_SIZE, INITIAL_INPUT_SIZE),
            SCORE_THRESHOLD,
            NMS_THRESHOLD,
            TOP_K,
            0,
            0,
        )
        .map_err(|error| AnalyticsError::Inference(format!("load OpenCV YuNet model: {error}")))?;
        Ok(Self {
            detector: Mutex::new(detector),
        })
    }
}

impl FaceBoxDetector for OpenCvFaceDetector {
    fn detect_face_boxes(
        &self,
        frame: &SampledFrame,
    ) -> Result<Vec<RawVisualDetection>, AnalyticsError> {
        let expected = (u64::from(frame.width) * u64::from(frame.height) * 3) as usize;
        if frame.width == 0 || frame.height == 0 || frame.rgb.len() != expected {
            return Err(AnalyticsError::Inference(
                "sampled frame pixel data does not match its dimensions".into(),
            ));
        }
        let width = i32::try_from(frame.width)
            .map_err(|_| AnalyticsError::Inference("sampled frame width is too large".into()))?;
        let height = i32::try_from(frame.height)
            .map_err(|_| AnalyticsError::Inference("sampled frame height is too large".into()))?;
        let pixels: Vec<VecN<u8, 3>> = frame
            .rgb
            .as_chunks::<3>()
            .0
            .iter()
            .map(|pixel| VecN([pixel[2], pixel[1], pixel[0]]))
            .collect();
        let image = Mat::new_rows_cols_with_data(height, width, &pixels).map_err(|error| {
            AnalyticsError::Inference(format!("create OpenCV YuNet input image: {error}"))
        })?;
        let mut detector = self.detector.lock().map_err(|_| {
            AnalyticsError::Inference("OpenCV YuNet detector lock was poisoned".into())
        })?;
        detector
            .set_input_size(Size::new(width, height))
            .map_err(|error| {
                AnalyticsError::Inference(format!("set OpenCV YuNet input size: {error}"))
            })?;
        let mut faces = Mat::default();
        detector.detect(&image, &mut faces).map_err(|error| {
            AnalyticsError::Inference(format!("run OpenCV YuNet detection: {error}"))
        })?;
        if faces.rows() > 0 && faces.cols() < 15 {
            return Err(AnalyticsError::Inference(
                "OpenCV YuNet returned a malformed face result".into(),
            ));
        }
        let frame_width = frame.width as f32;
        let frame_height = frame.height as f32;
        let mut detections = Vec::with_capacity(faces.rows().max(0) as usize);
        for row in 0..faces.rows() {
            let x = read_face_value(&faces, row, 0)?;
            let y = read_face_value(&faces, row, 1)?;
            let box_width = read_face_value(&faces, row, 2)?;
            let box_height = read_face_value(&faces, row, 3)?;
            let confidence = read_face_value(&faces, row, 14)?;
            if ![x, y, box_width, box_height, confidence]
                .iter()
                .all(|value| value.is_finite())
            {
                continue;
            }
            let x1 = (x / frame_width).clamp(0.0, 1.0);
            let y1 = (y / frame_height).clamp(0.0, 1.0);
            let x2 = ((x + box_width) / frame_width).clamp(0.0, 1.0);
            let y2 = ((y + box_height) / frame_height).clamp(0.0, 1.0);
            if x2 <= x1 || y2 <= y1 {
                continue;
            }
            detections.push(RawVisualDetection {
                bounds: NormalizedBox { x1, y1, x2, y2 },
                confidence: confidence.clamp(0.0, 1.0),
            });
        }
        Ok(detections)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, rgb: Vec<u8>) -> SampledFrame {
        SampledFrame {
            index: 0,
            timestamp: chrono::Utc::now(),
            width,
            height,
            rgb,
        }
    }

    #[test]
    fn bundled_yunet_model_matches_its_pinned_digest() {
        assert_eq!(model_digest_hex(), MODEL_SHA256);
    }

    #[test]
    fn bundled_yunet_model_loads_without_any_model_configuration() {
        let detector = OpenCvFaceDetector::new().expect("bundled YuNet model should load");
        let blank = frame(320, 320, vec![128; 320 * 320 * 3]);
        let faces = detector
            .detect_face_boxes(&blank)
            .expect("blank frame should run through OpenCV YuNet detection");
        assert!(
            faces.is_empty(),
            "a flat blank frame must not report a face"
        );
    }

    #[test]
    fn rejects_frame_whose_pixel_data_does_not_match_dimensions() {
        let detector = OpenCvFaceDetector::new().expect("bundled YuNet model should load");
        let malformed = frame(32, 32, vec![0; 16]);
        assert!(detector.detect_face_boxes(&malformed).is_err());
    }
}
