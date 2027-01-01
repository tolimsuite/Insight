//! Built-in ONNX Runtime YuNet face-box detection for real-time host presence.

use std::sync::Mutex;

use image::imageops::{FilterType, resize};
use image::{Rgb, RgbImage};
use insight_application::analytics::{
    AnalyticsError, FaceBoxDetector, RawVisualDetection, SampledFrame,
};
use insight_domain::analytics::NormalizedBox;
use ort::session::Session;
use ort::value::Tensor;
use sha2::{Digest, Sha256};

use super::vision::ort_environment;

const MODEL_BYTES: &[u8] = include_bytes!("../../assets/face_detection_yunet_2023mar.onnx");
const MODEL_SHA256: &str = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4";
const SCORE_THRESHOLD: f32 = 0.85;
const NMS_IOU_THRESHOLD: f32 = 0.3;
const STRIDES: [usize; 3] = [8, 16, 32];
const MODEL_INPUT_SIZE: u32 = 640;

struct FaceCandidate {
    bounds: NormalizedBox,
    confidence: f32,
}

/// Built-in ONNX Runtime YuNet face-box detector for real-time presence.
///
/// The official OpenCV Zoo `face_detection_yunet_2023mar.onnx` model is bundled in the binary
/// and runs through the same ONNX Runtime environment as offline analytics. No system OpenCV,
/// pkg-config, model path, digest, embedding, or host-face enrollment is required.
pub struct YuNetFaceDetector {
    session: Mutex<Session>,
}

fn model_digest_hex() -> String {
    use std::fmt::Write as _;
    let mut digest = String::with_capacity(64);
    for byte in Sha256::digest(MODEL_BYTES) {
        write!(&mut digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    digest
}

impl YuNetFaceDetector {
    /// Load the bundled YuNet model into a reusable ONNX Runtime session.
    pub fn new() -> Result<Self, AnalyticsError> {
        if model_digest_hex() != MODEL_SHA256 {
            return Err(AnalyticsError::Inference(
                "bundled YuNet model failed SHA-256 verification".to_string(),
            ));
        }
        let environment = ort_environment()?;
        let mut builder = Session::builder(environment).map_err(|error| {
            AnalyticsError::Inference(format!("create YuNet session builder: {error}"))
        })?;
        let session = builder
            .commit_from_memory(MODEL_BYTES)
            .map_err(|error| AnalyticsError::Inference(format!("load YuNet model: {error}")))?;
        Ok(Self {
            session: Mutex::new(session),
        })
    }
}

fn iou(left: &NormalizedBox, right: &NormalizedBox) -> f32 {
    let x1 = left.x1.max(right.x1);
    let y1 = left.y1.max(right.y1);
    let x2 = left.x2.min(right.x2);
    let y2 = left.y2.min(right.y2);
    let intersection = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    if intersection <= 0.0 {
        return 0.0;
    }
    let left_area = (left.x2 - left.x1) * (left.y2 - left.y1);
    let right_area = (right.x2 - right.x1) * (right.y2 - right.y1);
    intersection / (left_area + right_area - intersection).max(f32::EPSILON)
}

fn non_maximum_suppression(mut candidates: Vec<FaceCandidate>) -> Vec<FaceCandidate> {
    candidates.sort_by(|a, b| b.confidence.total_cmp(&a.confidence));
    let mut selected: Vec<FaceCandidate> = Vec::new();
    for candidate in candidates {
        if selected
            .iter()
            .all(|kept| iou(&kept.bounds, &candidate.bounds) <= NMS_IOU_THRESHOLD)
        {
            selected.push(candidate);
        }
    }
    selected
}

fn tensor_value(
    outputs: &ort::session::SessionOutputs<'_>,
    name: &str,
) -> Result<Vec<f32>, AnalyticsError> {
    let value = outputs
        .get(name)
        .ok_or_else(|| AnalyticsError::Inference(format!("YuNet output {name} is missing")))?;
    let (_, values) = value
        .try_extract_tensor::<f32>()
        .map_err(|error| AnalyticsError::Inference(format!("read YuNet output {name}: {error}")))?;
    Ok(values.to_vec())
}

impl FaceBoxDetector for YuNetFaceDetector {
    fn detect_face_boxes(
        &self,
        frame: &SampledFrame,
    ) -> Result<Vec<RawVisualDetection>, AnalyticsError> {
        let width = usize::try_from(frame.width)
            .map_err(|_| AnalyticsError::Inference("sampled frame width is too large".into()))?;
        let height = usize::try_from(frame.height)
            .map_err(|_| AnalyticsError::Inference("sampled frame height is too large".into()))?;
        let expected = width
            .checked_mul(height)
            .and_then(|pixels| pixels.checked_mul(3))
            .ok_or_else(|| AnalyticsError::Inference("sampled frame dimensions overflow".into()))?;
        if width == 0 || height == 0 || frame.rgb.len() != expected {
            return Err(AnalyticsError::Inference(
                "sampled frame pixel data does not match its dimensions".into(),
            ));
        }
        let source = RgbImage::from_raw(frame.width, frame.height, frame.rgb.clone())
            .ok_or_else(|| AnalyticsError::Inference("sampled frame image is malformed".into()))?;
        let scale =
            (MODEL_INPUT_SIZE as f32 / width as f32).min(MODEL_INPUT_SIZE as f32 / height as f32);
        let scaled_width = ((width as f32 * scale).round() as u32).clamp(1, MODEL_INPUT_SIZE);
        let scaled_height = ((height as f32 * scale).round() as u32).clamp(1, MODEL_INPUT_SIZE);
        let resized = resize(&source, scaled_width, scaled_height, FilterType::Triangle);
        let pad_x = (MODEL_INPUT_SIZE - scaled_width) / 2;
        let pad_y = (MODEL_INPUT_SIZE - scaled_height) / 2;
        let mut canvas = RgbImage::from_pixel(MODEL_INPUT_SIZE, MODEL_INPUT_SIZE, Rgb([0, 0, 0]));
        image::imageops::replace(&mut canvas, &resized, i64::from(pad_x), i64::from(pad_y));
        let input_size = MODEL_INPUT_SIZE as usize;
        let area = input_size * input_size;
        let mut data = vec![0.0_f32; area * 3];
        for (index, pixel) in canvas.as_raw().as_chunks::<3>().0.iter().enumerate() {
            data[index] = f32::from(pixel[0]);
            data[area + index] = f32::from(pixel[1]);
            data[area * 2 + index] = f32::from(pixel[2]);
        }
        let padded_width = input_size;
        let padded_height = input_size;
        let tensor =
            Tensor::from_array(([1usize, 3, input_size, input_size], data.into_boxed_slice()))
                .map_err(|error| {
                    AnalyticsError::Inference(format!("create YuNet input tensor: {error}"))
                })?;
        let mut session = self
            .session
            .lock()
            .map_err(|_| AnalyticsError::Inference("YuNet session lock was poisoned".into()))?;
        let outputs = session
            .run(ort::inputs!["input" => &tensor])
            .map_err(|error| AnalyticsError::Inference(format!("run YuNet detection: {error}")))?;
        let mut candidates = Vec::new();
        let model_width_f = padded_width as f32;
        let model_height_f = padded_height as f32;
        let scaled_width_f = scaled_width as f32;
        let scaled_height_f = scaled_height as f32;
        let pad_x_f = pad_x as f32;
        let pad_y_f = pad_y as f32;
        for stride in STRIDES {
            let cls = tensor_value(&outputs, &format!("cls_{stride}"))?;
            let obj = tensor_value(&outputs, &format!("obj_{stride}"))?;
            let bbox = tensor_value(&outputs, &format!("bbox_{stride}"))?;
            let feature_width = padded_width / stride;
            let feature_height = padded_height / stride;
            let count = feature_width.saturating_mul(feature_height);
            if cls.len() < count || obj.len() < count || bbox.len() < count * 4 {
                return Err(AnalyticsError::Inference(format!(
                    "YuNet stride {stride} outputs are malformed"
                )));
            }
            let stride_f = stride as f32;
            for index in 0..count {
                let cls_score = cls[index].clamp(0.0, 1.0);
                let obj_score = obj[index].clamp(0.0, 1.0);
                let confidence = (cls_score * obj_score).sqrt();
                if !confidence.is_finite() || confidence < SCORE_THRESHOLD {
                    continue;
                }
                let row = index / feature_width;
                let column = index % feature_width;
                let base = index * 4;
                let dx = bbox[base];
                let dy = bbox[base + 1];
                let dw = bbox[base + 2];
                let dh = bbox[base + 3];
                if ![dx, dy, dw, dh].iter().all(|value| value.is_finite()) {
                    continue;
                }
                let center_x = (column as f32 + dx) * stride_f;
                let center_y = (row as f32 + dy) * stride_f;
                let box_width = dw.exp() * stride_f;
                let box_height = dh.exp() * stride_f;
                if !box_width.is_finite()
                    || !box_height.is_finite()
                    || box_width <= 0.0
                    || box_height <= 0.0
                {
                    continue;
                }
                let model_x1 =
                    ((center_x - box_width * 0.5) / model_width_f).clamp(0.0, 1.0) * model_width_f;
                let model_y1 = ((center_y - box_height * 0.5) / model_height_f).clamp(0.0, 1.0)
                    * model_height_f;
                let model_x2 =
                    ((center_x + box_width * 0.5) / model_width_f).clamp(0.0, 1.0) * model_width_f;
                let model_y2 = ((center_y + box_height * 0.5) / model_height_f).clamp(0.0, 1.0)
                    * model_height_f;
                let x1 = ((model_x1 - pad_x_f) / scaled_width_f).clamp(0.0, 1.0);
                let y1 = ((model_y1 - pad_y_f) / scaled_height_f).clamp(0.0, 1.0);
                let x2 = ((model_x2 - pad_x_f) / scaled_width_f).clamp(0.0, 1.0);
                let y2 = ((model_y2 - pad_y_f) / scaled_height_f).clamp(0.0, 1.0);
                if x2 <= x1 || y2 <= y1 {
                    continue;
                }
                candidates.push(FaceCandidate {
                    bounds: NormalizedBox { x1, y1, x2, y2 },
                    confidence,
                });
            }
        }
        Ok(non_maximum_suppression(candidates)
            .into_iter()
            .map(|candidate| RawVisualDetection {
                bounds: candidate.bounds,
                confidence: candidate.confidence,
            })
            .collect())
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
        let detector = YuNetFaceDetector::new().expect("bundled YuNet model should load");
        let blank = frame(320, 320, vec![128; 320 * 320 * 3]);
        let faces = detector
            .detect_face_boxes(&blank)
            .expect("blank frame should run through built-in YuNet detection");
        assert!(
            faces.is_empty(),
            "a flat blank frame must not report a face"
        );
    }

    #[test]
    fn accepts_frames_that_need_padding() {
        let detector = YuNetFaceDetector::new().expect("bundled YuNet model should load");
        let blank = frame(100, 100, vec![64; 100 * 100 * 3]);
        let faces = detector
            .detect_face_boxes(&blank)
            .expect("non-multiple-of-32 frame should be padded and run");
        assert!(faces.is_empty());
    }

    #[test]
    fn rejects_frame_whose_pixel_data_does_not_match_dimensions() {
        let detector = YuNetFaceDetector::new().expect("bundled YuNet model should load");
        let malformed = frame(32, 32, vec![0; 16]);
        assert!(detector.detect_face_boxes(&malformed).is_err());
    }
}
