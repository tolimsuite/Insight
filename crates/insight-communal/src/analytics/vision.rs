//! ONNX Runtime vision engine for offline person detection, face detection, and host embedding.

use std::sync::{Mutex, OnceLock};

use image::{Rgb, RgbImage, imageops};
use insight_application::analytics::{
    AnalyticsError, DetectedFace, FrameAnalysis, ModelDescriptor, RawVisualDetection,
    ReferenceFace, SampledFrame, VisionEngine, VisionModels,
};
use insight_domain::analytics::NormalizedBox;
use insight_shared::config::{AnalyticsSettings, ModelSettings};
use ort::environment::Environment;
use ort::session::Session;
use ort::value::Tensor;
use sha2::{Digest, Sha256};

const YOLOX_INPUT_SIZE: u32 = 416;
const YOLOX_NUM_CLASSES: usize = 80;
const YOLOX_OUTPUT_STRIDE: usize = 5 + YOLOX_NUM_CLASSES;
const YOLOX_STRIDES: [usize; 3] = [8, 16, 32];
const YOLOX_NMS_IOU_THRESHOLD: f32 = 0.45;

const SCRFD_INPUT_SIZE: u32 = 640;
const SCRFD_STRIDES: [usize; 3] = [8, 16, 32];
const SCRFD_NMS_IOU_THRESHOLD: f32 = 0.4;
const MAX_FACES_PER_FRAME: usize = 20;

const ARCFACE_INPUT_SIZE: u32 = 112;
const ARCFACE_TEMPLATE: [[f64; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

static ORT_ENVIRONMENT: OnceLock<Environment> = OnceLock::new();

/// CPU ONNX Runtime engine using the pinned YOLOX-nano, SCRFD-2.5g-bnkps, and MobileFaceNet artifacts.
pub struct OrtVisionEngine {
    person: Mutex<Session>,
    face: Mutex<Session>,
    embedding: Mutex<Session>,
    models: VisionModels,
    person_confidence_threshold: f32,
    face_confidence_threshold: f32,
}

struct Letterboxed {
    image: RgbImage,
    scale_x: f32,
    scale_y: f32,
}

struct FaceCandidate {
    bounds: NormalizedBox,
    confidence: f32,
    landmarks: [f32; 10],
}

fn inference_error(context: &str, error: impl std::fmt::Display) -> AnalyticsError {
    AnalyticsError::Inference(format!("{context}: {error}"))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut result = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut result, "{byte:02x}");
    }
    result
}

fn ort_environment() -> Result<&'static Environment, AnalyticsError> {
    if let Some(environment) = ORT_ENVIRONMENT.get() {
        return Ok(environment);
    }
    let built = ort::init()
        .with_name("insight-analytics")
        .build()
        .map_err(|error| inference_error("initialize ONNX Runtime", error))?;
    let _ = ORT_ENVIRONMENT.set(built);
    ORT_ENVIRONMENT.get().ok_or_else(|| {
        AnalyticsError::Inference("ONNX Runtime environment is unavailable".to_string())
    })
}

fn load_pinned_session(
    environment: &Environment,
    label: &str,
    model: &ModelSettings,
) -> Result<Session, AnalyticsError> {
    let bytes = std::fs::read(&model.path)
        .map_err(|error| inference_error(&format!("read {label} model"), error))?;
    let actual = sha256_hex(&bytes);
    if !actual.eq_ignore_ascii_case(model.sha256.trim()) {
        return Err(AnalyticsError::Inference(format!(
            "{label} model SHA-256 does not match the pinned digest"
        )));
    }
    drop(bytes);
    let mut builder = Session::builder(environment)
        .map_err(|error| inference_error(&format!("create {label} session builder"), error))?;
    let session = builder
        .commit_from_file(&model.path)
        .map_err(|error| inference_error(&format!("load {label} model"), error))?;
    Ok(session)
}

impl OrtVisionEngine {
    /// Verify pinned artifacts and load the three ONNX sessions.
    pub fn from_settings(settings: &AnalyticsSettings) -> Result<Self, AnalyticsError> {
        let environment = ort_environment()?;
        let person = load_pinned_session(environment, "person", &settings.person_model)?;
        let face = load_pinned_session(environment, "face", &settings.face_model)?;
        let embedding = load_pinned_session(
            environment,
            "face embedding",
            &settings.face_embedding_model,
        )?;
        let models = VisionModels {
            person: ModelDescriptor {
                name: settings.person_model.name.clone(),
                version: settings.person_model.version.clone(),
            },
            face: ModelDescriptor {
                name: settings.face_model.name.clone(),
                version: settings.face_model.version.clone(),
            },
            embedding: ModelDescriptor {
                name: settings.face_embedding_model.name.clone(),
                version: settings.face_embedding_model.version.clone(),
            },
        };
        Ok(Self {
            person: Mutex::new(person),
            face: Mutex::new(face),
            embedding: Mutex::new(embedding),
            models,
            person_confidence_threshold: settings.person_confidence_threshold,
            face_confidence_threshold: settings.face_confidence_threshold,
        })
    }

    fn detect_persons(&self, image: &RgbImage) -> Result<Vec<RawVisualDetection>, AnalyticsError> {
        let letterbox = letterbox(image, YOLOX_INPUT_SIZE, 114);
        let area = (YOLOX_INPUT_SIZE * YOLOX_INPUT_SIZE) as usize;
        let mut data = vec![0.0_f32; area * 3];
        let raw = letterbox.image.as_raw();
        for (index, pixel) in raw.as_chunks::<3>().0.iter().enumerate() {
            data[index] = f32::from(pixel[2]);
            data[area + index] = f32::from(pixel[1]);
            data[area * 2 + index] = f32::from(pixel[0]);
        }
        let tensor = Tensor::from_array((
            [
                1usize,
                3,
                YOLOX_INPUT_SIZE as usize,
                YOLOX_INPUT_SIZE as usize,
            ],
            data.into_boxed_slice(),
        ))
        .map_err(|error| inference_error("create YOLOX input tensor", error))?;
        let mut session = self
            .person
            .lock()
            .map_err(|_| AnalyticsError::Inference("YOLOX session lock was poisoned".into()))?;
        let outputs = session
            .run(ort::inputs!["images" => &tensor])
            .map_err(|error| inference_error("run YOLOX", error))?;
        let output = match outputs.get("output") {
            Some(value) => value,
            None => &outputs[0],
        };
        let (_, values) = output
            .try_extract_tensor::<f32>()
            .map_err(|error| inference_error("read YOLOX output", error))?;
        let detections = decode_yolox(
            values,
            self.person_confidence_threshold,
            image.width(),
            image.height(),
            letterbox.scale_x,
            letterbox.scale_y,
        )?;
        Ok(nms_detections(detections, YOLOX_NMS_IOU_THRESHOLD))
    }

    fn detect_faces(&self, image: &RgbImage) -> Result<Vec<FaceCandidate>, AnalyticsError> {
        let letterbox = letterbox(image, SCRFD_INPUT_SIZE, 0);
        let area = (SCRFD_INPUT_SIZE * SCRFD_INPUT_SIZE) as usize;
        let mut data = vec![0.0_f32; area * 3];
        for (index, pixel) in letterbox
            .image
            .as_raw()
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
        {
            data[index] = (f32::from(pixel[0]) - 127.5) / 128.0;
            data[area + index] = (f32::from(pixel[1]) - 127.5) / 128.0;
            data[area * 2 + index] = (f32::from(pixel[2]) - 127.5) / 128.0;
        }
        let tensor = Tensor::from_array((
            [
                1usize,
                3,
                SCRFD_INPUT_SIZE as usize,
                SCRFD_INPUT_SIZE as usize,
            ],
            data.into_boxed_slice(),
        ))
        .map_err(|error| inference_error("create SCRFD input tensor", error))?;
        let mut session = self
            .face
            .lock()
            .map_err(|_| AnalyticsError::Inference("SCRFD session lock was poisoned".into()))?;
        let outputs = session
            .run(ort::inputs!["input.1" => &tensor])
            .map_err(|error| inference_error("run SCRFD", error))?;
        let mut candidates = Vec::new();
        for stride in SCRFD_STRIDES {
            let score_name = format!("score_{stride}");
            let bbox_name = format!("bbox_{stride}");
            let kps_name = format!("kps_{stride}");
            let scores = outputs.get(&score_name).ok_or_else(|| {
                AnalyticsError::Inference(format!("SCRFD output {score_name} is missing"))
            })?;
            let boxes = outputs.get(&bbox_name).ok_or_else(|| {
                AnalyticsError::Inference(format!("SCRFD output {bbox_name} is missing"))
            })?;
            let keypoints = outputs.get(&kps_name).ok_or_else(|| {
                AnalyticsError::Inference(format!("SCRFD output {kps_name} is missing"))
            })?;
            let (_, scores) = scores
                .try_extract_tensor::<f32>()
                .map_err(|error| inference_error("read SCRFD scores", error))?;
            let (_, boxes) = boxes
                .try_extract_tensor::<f32>()
                .map_err(|error| inference_error("read SCRFD boxes", error))?;
            let (_, keypoints) = keypoints
                .try_extract_tensor::<f32>()
                .map_err(|error| inference_error("read SCRFD keypoints", error))?;
            decode_scrfd_stride(
                stride,
                scores,
                boxes,
                keypoints,
                self.face_confidence_threshold,
                image.width(),
                image.height(),
                letterbox.scale_x,
                letterbox.scale_y,
                &mut candidates,
            )?;
        }
        let selected = nms_faces(candidates, SCRFD_NMS_IOU_THRESHOLD);
        Ok(selected.into_iter().take(MAX_FACES_PER_FRAME).collect())
    }

    fn embed_aligned(&self, image: &RgbImage) -> Result<Vec<f32>, AnalyticsError> {
        let side = ARCFACE_INPUT_SIZE as usize;
        let area = side * side;
        let mut data = vec![0.0_f32; area * 3];
        for (index, pixel) in image.as_raw().as_chunks::<3>().0.iter().enumerate() {
            data[index] = f32::from(pixel[0]) / 255.0;
            data[area + index] = f32::from(pixel[1]) / 255.0;
            data[area * 2 + index] = f32::from(pixel[2]) / 255.0;
        }
        let tensor = Tensor::from_array(([1usize, 3, side, side], data.into_boxed_slice()))
            .map_err(|error| inference_error("create face-embedding tensor", error))?;
        let mut session = self.embedding.lock().map_err(|_| {
            AnalyticsError::Inference("face-embedding session lock was poisoned".into())
        })?;
        let outputs = session
            .run(ort::inputs!["img1" => &tensor, "img2" => &tensor])
            .map_err(|error| inference_error("run face embedding", error))?;
        let output = match outputs.get("embeddings") {
            Some(value) => value,
            None => &outputs[0],
        };
        let (_, values) = output
            .try_extract_tensor::<f32>()
            .map_err(|error| inference_error("read face embedding", error))?;
        if values.len() < 128 {
            return Err(AnalyticsError::Inference(format!(
                "face embedding output is too short: {} values",
                values.len()
            )));
        }
        let mut embedding = values[..128].to_vec();
        if embedding.iter().any(|value| !value.is_finite()) {
            return Err(AnalyticsError::Inference(
                "face embedding contains non-finite values".to_string(),
            ));
        }
        let norm = embedding
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();
        if norm <= f32::EPSILON {
            return Err(AnalyticsError::Inference(
                "face embedding has zero norm".to_string(),
            ));
        }
        for value in &mut embedding {
            *value /= norm;
        }
        Ok(embedding)
    }
}

impl VisionEngine for OrtVisionEngine {
    fn models(&self) -> &VisionModels {
        &self.models
    }

    fn analyze_frame(&self, frame: &SampledFrame) -> Result<FrameAnalysis, AnalyticsError> {
        let image = frame_to_image(frame)?;
        let persons = self.detect_persons(&image)?;
        let faces = self.detect_faces(&image)?;
        let mut detected_faces = Vec::with_capacity(faces.len());
        for face in faces {
            let aligned = align_face(&image, &face.landmarks)?;
            let embedding = self.embed_aligned(&aligned)?;
            detected_faces.push(DetectedFace {
                bounds: face.bounds,
                confidence: face.confidence,
                landmarks: face.landmarks,
                embedding,
            });
        }
        Ok(FrameAnalysis {
            persons,
            faces: detected_faces,
        })
    }

    fn embed_reference_face(
        &self,
        image_bytes: &[u8],
    ) -> Result<Option<ReferenceFace>, AnalyticsError> {
        let decoded = image::load_from_memory(image_bytes).map_err(|error| {
            AnalyticsError::Enrollment(format!("decode host reference image: {error}"))
        })?;
        let image = decoded.to_rgb8();
        let faces = self.detect_faces(&image)?;
        let Some(face) = faces.into_iter().next() else {
            return Ok(None);
        };
        let aligned = align_face(&image, &face.landmarks)?;
        let embedding = self.embed_aligned(&aligned)?;
        Ok(Some(ReferenceFace {
            bounds: face.bounds,
            confidence: face.confidence,
            embedding,
        }))
    }
}

fn frame_to_image(frame: &SampledFrame) -> Result<RgbImage, AnalyticsError> {
    let expected: usize = (u64::from(frame.width) * u64::from(frame.height) * 3)
        .try_into()
        .map_err(|_| AnalyticsError::Inference("frame dimensions are too large".into()))?;
    if frame.width == 0 || frame.height == 0 || frame.rgb.len() != expected {
        return Err(AnalyticsError::Inference(
            "sampled frame pixel data does not match its dimensions".into(),
        ));
    }
    RgbImage::from_raw(frame.width, frame.height, frame.rgb.clone())
        .ok_or_else(|| AnalyticsError::Inference("invalid sampled frame buffer".into()))
}

fn letterbox(image: &RgbImage, target: u32, pad: u8) -> Letterboxed {
    let width = image.width().max(1);
    let height = image.height().max(1);
    let ratio = (target as f32 / width as f32).min(target as f32 / height as f32);
    let new_width = ((width as f32 * ratio) as u32).clamp(1, target);
    let new_height = ((height as f32 * ratio) as u32).clamp(1, target);
    let resized = imageops::resize(image, new_width, new_height, imageops::FilterType::Triangle);
    let mut canvas = RgbImage::from_pixel(target, target, Rgb([pad, pad, pad]));
    for y in 0..new_height {
        for x in 0..new_width {
            canvas.put_pixel(x, y, *resized.get_pixel(x, y));
        }
    }
    Letterboxed {
        image: canvas,
        scale_x: new_width as f32 / width as f32,
        scale_y: new_height as f32 / height as f32,
    }
}

fn normalized_box(
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    width: u32,
    height: u32,
) -> Option<NormalizedBox> {
    if width == 0
        || height == 0
        || !(x1.is_finite() && y1.is_finite() && x2.is_finite() && y2.is_finite())
    {
        return None;
    }
    let w = width as f32;
    let h = height as f32;
    let x1 = x1.clamp(0.0, w);
    let y1 = y1.clamp(0.0, h);
    let x2 = x2.clamp(0.0, w);
    let y2 = y2.clamp(0.0, h);
    if x2 <= x1 || y2 <= y1 {
        return None;
    }
    Some(NormalizedBox {
        x1: (x1 / w).clamp(0.0, 1.0),
        y1: (y1 / h).clamp(0.0, 1.0),
        x2: (x2 / w).clamp(0.0, 1.0),
        y2: (y2 / h).clamp(0.0, 1.0),
    })
}

fn iou(left: &NormalizedBox, right: &NormalizedBox) -> f32 {
    let x1 = left.x1.max(right.x1);
    let y1 = left.y1.max(right.y1);
    let x2 = left.x2.min(right.x2);
    let y2 = left.y2.min(right.y2);
    let intersection = (x2 - x1).max(0.0) * (y2 - y1).max(0.0);
    let left_area = (left.x2 - left.x1).max(0.0) * (left.y2 - left.y1).max(0.0);
    let right_area = (right.x2 - right.x1).max(0.0) * (right.y2 - right.y1).max(0.0);
    let union = left_area + right_area - intersection;
    if union <= 0.0 {
        0.0
    } else {
        intersection / union
    }
}

fn nms_detections(
    mut detections: Vec<RawVisualDetection>,
    iou_threshold: f32,
) -> Vec<RawVisualDetection> {
    detections.sort_by(|left, right| right.confidence.total_cmp(&left.confidence));
    let mut kept: Vec<RawVisualDetection> = Vec::new();
    for detection in detections {
        if kept
            .iter()
            .all(|existing| iou(&existing.bounds, &detection.bounds) <= iou_threshold)
        {
            kept.push(detection);
        }
    }
    kept
}

fn nms_faces(mut faces: Vec<FaceCandidate>, iou_threshold: f32) -> Vec<FaceCandidate> {
    faces.sort_by(|left, right| right.confidence.total_cmp(&left.confidence));
    let mut kept: Vec<FaceCandidate> = Vec::new();
    for face in faces {
        if kept
            .iter()
            .all(|existing| iou(&existing.bounds, &face.bounds) <= iou_threshold)
        {
            kept.push(face);
        }
    }
    kept
}

fn decode_yolox(
    values: &[f32],
    threshold: f32,
    image_width: u32,
    image_height: u32,
    scale_x: f32,
    scale_y: f32,
) -> Result<Vec<RawVisualDetection>, AnalyticsError> {
    let mut detections = Vec::new();
    let mut offset = 0usize;
    for stride in YOLOX_STRIDES {
        let grid = YOLOX_INPUT_SIZE as usize / stride;
        let stride = stride as f32;
        for y in 0..grid {
            for x in 0..grid {
                let base = (offset + y * grid + x) * YOLOX_OUTPUT_STRIDE;
                if base + YOLOX_OUTPUT_STRIDE > values.len() {
                    return Err(AnalyticsError::Inference(
                        "YOLOX output is shorter than expected".to_string(),
                    ));
                }
                let objectness = values[base + 4];
                let person_score = values[base + 5];
                let score = objectness * person_score;
                if !score.is_finite() || score < threshold {
                    continue;
                }
                let cx = (values[base] + x as f32) * stride;
                let cy = (values[base + 1] + y as f32) * stride;
                let width = values[base + 2].exp() * stride;
                let height = values[base + 3].exp() * stride;
                let Some(bounds) = normalized_box(
                    (cx - width / 2.0) / scale_x,
                    (cy - height / 2.0) / scale_y,
                    (cx + width / 2.0) / scale_x,
                    (cy + height / 2.0) / scale_y,
                    image_width,
                    image_height,
                ) else {
                    continue;
                };
                detections.push(RawVisualDetection {
                    bounds,
                    confidence: score.clamp(0.0, 1.0),
                });
            }
        }
        offset += grid * grid;
    }
    Ok(detections)
}

#[allow(clippy::too_many_arguments)]
fn decode_scrfd_stride(
    stride: usize,
    scores: &[f32],
    boxes: &[f32],
    keypoints: &[f32],
    threshold: f32,
    image_width: u32,
    image_height: u32,
    scale_x: f32,
    scale_y: f32,
    candidates: &mut Vec<FaceCandidate>,
) -> Result<(), AnalyticsError> {
    let grid = SCRFD_INPUT_SIZE as usize / stride;
    let anchors = grid * grid * 2;
    if scores.len() < anchors || boxes.len() < anchors * 4 || keypoints.len() < anchors * 10 {
        return Err(AnalyticsError::Inference(
            "SCRFD output is shorter than its anchors".to_string(),
        ));
    }
    let stride = stride as f32;
    let mut anchor_index = 0usize;
    for y in 0..grid {
        for x in 0..grid {
            let center_x = x as f32 * stride;
            let center_y = y as f32 * stride;
            for _ in 0..2 {
                let score = scores[anchor_index];
                if !score.is_finite() || score < threshold {
                    anchor_index += 1;
                    continue;
                }
                let box_base = anchor_index * 4;
                let x1 = (center_x - boxes[box_base] * stride) / scale_x;
                let y1 = (center_y - boxes[box_base + 1] * stride) / scale_y;
                let x2 = (center_x + boxes[box_base + 2] * stride) / scale_x;
                let y2 = (center_y + boxes[box_base + 3] * stride) / scale_y;
                if let Some(bounds) = normalized_box(x1, y1, x2, y2, image_width, image_height) {
                    let kbase = anchor_index * 10;
                    let mut landmarks = [0.0_f32; 10];
                    for point in 0..5 {
                        landmarks[point * 2] =
                            (center_x + keypoints[kbase + point * 2] * stride) / scale_x;
                        landmarks[point * 2 + 1] =
                            (center_y + keypoints[kbase + point * 2 + 1] * stride) / scale_y;
                    }
                    candidates.push(FaceCandidate {
                        bounds,
                        confidence: score.clamp(0.0, 1.0),
                        landmarks,
                    });
                }
                anchor_index += 1;
            }
        }
    }
    Ok(())
}

fn align_face(image: &RgbImage, landmarks: &[f32; 10]) -> Result<RgbImage, AnalyticsError> {
    if landmarks.iter().any(|value| !value.is_finite()) {
        return Err(AnalyticsError::Inference(
            "face landmarks contain non-finite values".to_string(),
        ));
    }
    let mut source_mean = [0.0_f64; 2];
    let mut target_mean = [0.0_f64; 2];
    for point in 0..5 {
        source_mean[0] += f64::from(landmarks[point * 2]);
        source_mean[1] += f64::from(landmarks[point * 2 + 1]);
        target_mean[0] += ARCFACE_TEMPLATE[point][0];
        target_mean[1] += ARCFACE_TEMPLATE[point][1];
    }
    source_mean[0] /= 5.0;
    source_mean[1] /= 5.0;
    target_mean[0] /= 5.0;
    target_mean[1] /= 5.0;
    let mut denominator = 0.0_f64;
    let mut sum_a = 0.0_f64;
    let mut sum_b = 0.0_f64;
    for point in 0..5 {
        let dx = f64::from(landmarks[point * 2]) - source_mean[0];
        let dy = f64::from(landmarks[point * 2 + 1]) - source_mean[1];
        let du = ARCFACE_TEMPLATE[point][0] - target_mean[0];
        let dv = ARCFACE_TEMPLATE[point][1] - target_mean[1];
        denominator += dx * dx + dy * dy;
        sum_a += dx * du + dy * dv;
        sum_b += dx * dv - dy * du;
    }
    if denominator <= 1e-9 {
        return Err(AnalyticsError::Inference(
            "face landmarks are degenerate".to_string(),
        ));
    }
    let a = sum_a / denominator;
    let b = sum_b / denominator;
    let tx = target_mean[0] - a * source_mean[0] + b * source_mean[1];
    let ty = target_mean[1] - b * source_mean[0] - a * source_mean[1];
    let determinant = a * a + b * b;
    if determinant <= 1e-12 {
        return Err(AnalyticsError::Inference(
            "face alignment transform is degenerate".to_string(),
        ));
    }
    let width = image.width() as i64;
    let height = image.height() as i64;
    if width == 0 || height == 0 {
        return Err(AnalyticsError::Inference(
            "face alignment source image is empty".to_string(),
        ));
    }
    let side = ARCFACE_INPUT_SIZE;
    let mut aligned = RgbImage::new(side, side);
    for target_y in 0..side {
        for target_x in 0..side {
            let u = f64::from(target_x);
            let v = f64::from(target_y);
            let source_x = (a * (u - tx) + b * (v - ty)) / determinant;
            let source_y = (-b * (u - tx) + a * (v - ty)) / determinant;
            if !source_x.is_finite() || !source_y.is_finite() {
                continue;
            }
            let mut x0 = source_x.floor() as i64;
            let mut y0 = source_y.floor() as i64;
            x0 = x0.clamp(0, width - 1);
            y0 = y0.clamp(0, height - 1);
            let x1 = (x0 + 1).min(width - 1);
            let y1 = (y0 + 1).min(height - 1);
            let dx = (source_x - x0 as f64).clamp(0.0, 1.0);
            let dy = (source_y - y0 as f64).clamp(0.0, 1.0);
            let p00 = image.get_pixel(x0 as u32, y0 as u32).0;
            let p01 = image.get_pixel(x1 as u32, y0 as u32).0;
            let p10 = image.get_pixel(x0 as u32, y1 as u32).0;
            let mut pixel = [0_u8; 3];
            for channel in 0..3 {
                let top = f64::from(p00[channel]) * (1.0 - dx) + f64::from(p01[channel]) * dx;
                let bottom = f64::from(p10[channel]) * (1.0 - dx)
                    + f64::from(image.get_pixel(x1 as u32, y1 as u32).0[channel]) * dx;
                pixel[channel] = (top * (1.0 - dy) + bottom * dy).clamp(0.0, 255.0) as u8;
            }
            aligned.put_pixel(target_x, target_y, Rgb(pixel));
        }
    }
    Ok(aligned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn letterbox_preserves_aspect_ratio_and_uses_padding() {
        let image = RgbImage::from_pixel(800, 400, Rgb([200, 100, 50]));
        let letterbox = letterbox(&image, 416, 114);
        assert_eq!(letterbox.image.dimensions(), (416, 416));
        assert_eq!(letterbox.image.get_pixel(10, 10).0, [200, 100, 50]);
        assert_eq!(letterbox.image.get_pixel(10, 400).0, [114, 114, 114]);
        assert_close(letterbox.scale_x, 0.52);
        assert_close(letterbox.scale_y, 0.52);
    }

    #[test]
    fn yolox_decode_reads_grid_offsets_and_only_person_class() {
        let mut values = vec![0.0_f32; 3549 * 85];
        let grid = 52;
        let base = (20 * grid + 10) * 85;
        values[base] = 0.5;
        values[base + 1] = 0.25;
        values[base + 2] = 0.0;
        values[base + 3] = 0.0;
        values[base + 4] = 0.9;
        values[base + 5] = 0.8;
        // High confidence for a non-person class must not create a person detection.
        let other = (21 * grid + 11) * 85;
        values[other + 4] = 0.9;
        values[other + 6] = 0.9;
        let detections = decode_yolox(&values, 0.5, 832, 832, 0.5, 0.5).unwrap();
        assert_eq!(detections.len(), 1);
        assert_close(detections[0].confidence, 0.72);
        let bounds = detections[0].bounds;
        assert_close(bounds.x1, 160.0 / 832.0);
        assert_close(bounds.y1, 316.0 / 832.0);
        assert_close(bounds.x2, 176.0 / 832.0);
        assert_close(bounds.y2, 332.0 / 832.0);
        assert!(decode_yolox(&values[..10], 0.5, 832, 832, 0.5, 0.5).is_err());
    }

    #[test]
    fn scrfd_decode_reads_interleaved_anchors_and_scales_landmarks() {
        let stride = 32;
        let grid = 20;
        let anchors = grid * grid * 2;
        let mut scores = vec![0.0_f32; anchors];
        let mut boxes = vec![0.0_f32; anchors * 4];
        let mut keypoints = vec![0.0_f32; anchors * 10];
        let location = 5 * grid + 7;
        let anchor = location * 2;
        scores[anchor] = 0.8;
        boxes[anchor * 4..anchor * 4 + 4].copy_from_slice(&[2.0, 3.0, 4.0, 5.0]);
        let points = [0.5_f32, 0.25, 1.0, 0.5, 1.5, 0.75, 2.0, 1.0, 2.5, 1.25];
        keypoints[anchor * 10..anchor * 10 + 10].copy_from_slice(&points);
        let mut candidates = Vec::new();
        decode_scrfd_stride(
            stride,
            &scores,
            &boxes,
            &keypoints,
            0.5,
            1280,
            1280,
            0.5,
            0.5,
            &mut candidates,
        )
        .unwrap();
        assert_eq!(candidates.len(), 1);
        assert_close(candidates[0].confidence, 0.8);
        assert_close(candidates[0].bounds.x1, 0.25);
        assert_close(candidates[0].bounds.y1, 0.1);
        assert_close(candidates[0].bounds.x2, 0.55);
        assert_close(candidates[0].bounds.y2, 0.5);
        assert_close(candidates[0].landmarks[0], 480.0);
        assert_close(candidates[0].landmarks[1], 336.0);
        assert_close(candidates[0].landmarks[8], 608.0);
        assert_close(candidates[0].landmarks[9], 400.0);
    }

    #[test]
    fn nms_keeps_highest_confidence_and_removes_duplicates() {
        let bounds = |x1: f32| NormalizedBox {
            x1,
            y1: 0.1,
            x2: x1 + 0.3,
            y2: 0.5,
        };
        let detections = vec![
            RawVisualDetection {
                bounds: bounds(0.1),
                confidence: 0.9,
            },
            RawVisualDetection {
                bounds: bounds(0.1),
                confidence: 0.8,
            },
            RawVisualDetection {
                bounds: bounds(0.6),
                confidence: 0.7,
            },
        ];
        let kept = nms_detections(detections, 0.4);
        assert_eq!(kept.len(), 2);
        assert_close(kept[0].confidence, 0.9);
        assert_close(kept[1].confidence, 0.7);
    }

    #[test]
    fn align_face_rejects_degenerate_landmarks() {
        let image = RgbImage::new(32, 32);
        let error = align_face(&image, &[4.0; 10]).unwrap_err();
        assert!(error.to_string().contains("degenerate"));
    }
}
