//! File routing between workflow steps and stages.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::definition::{WorkflowDefinition, WorkflowStep};

/// Coarse media kind used for input selection and passthrough routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    Video,
    Audio,
    Image,
    Chat,
    Subtitle,
    Archive,
    Other,
}

impl FileKind {
    /// Classify a path by its file extension.
    pub fn of_path(path: &str) -> Self {
        let lower = path.to_ascii_lowercase();
        if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
            return Self::Archive;
        }
        let Some(ext) = lower.rsplit('.').next().filter(|ext| *ext != lower) else {
            return Self::Other;
        };
        match ext {
            "flv" | "ts" | "m2ts" | "mts" | "mp4" | "m4v" | "mkv" | "mov" | "webm" | "avi"
            | "m4s" | "wmv" | "mpg" | "mpeg" => Self::Video,
            "mp3" | "m4a" | "aac" | "flac" | "opus" | "ogg" | "wav" | "wma" => Self::Audio,
            "jpg" | "jpeg" | "png" | "webp" | "bmp" | "gif" => Self::Image,
            "xml" => Self::Chat,
            "ass" | "srt" | "vtt" => Self::Subtitle,
            "zip" | "tar" | "gz" | "7z" | "rar" => Self::Archive,
            _ => Self::Other,
        }
    }

    /// Stable value stored in configuration and persistence.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Image => "image",
            Self::Chat => "chat",
            Self::Subtitle => "subtitle",
            Self::Archive => "archive",
            Self::Other => "other",
        }
    }

    /// Parse the stable wire name.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "video" => Some(Self::Video),
            "audio" => Some(Self::Audio),
            "image" => Some(Self::Image),
            "chat" | "danmaku" => Some(Self::Chat),
            "subtitle" | "sub" => Some(Self::Subtitle),
            "archive" => Some(Self::Archive),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// How a processor shapes the files that flow to its downstream steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputMode {
    /// Only files produced by the processor flow downstream.
    ProducedOnly,
    /// Produced files and the passthrough inputs flow downstream.
    ProducedAndInputs,
    /// Inputs flow downstream unchanged; generated files are side products.
    Passthrough,
    /// Inputs are relocated; downstream receives the new destination paths.
    Relocated,
    /// The step produces no downstream files.
    None,
}

/// File routing contract of one processor step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRouting {
    /// Kinds the processor works on. An empty list accepts every kind.
    pub accepted_kinds: Vec<FileKind>,
    /// Whether inputs the processor does not work on are passed through.
    pub passthrough_unsupported: bool,
    /// How outputs are formed.
    pub output_mode: OutputMode,
    /// Whether the step removes or moves the local inputs it processes.
    pub consumes_inputs: bool,
    /// Whether the step still runs when it receives no inputs.
    pub runs_without_inputs: bool,
}

impl FileRouting {
    /// Whether the processor works on `kind`.
    pub fn accepts(&self, kind: FileKind) -> bool {
        self.accepted_kinds.is_empty() || self.accepted_kinds.contains(&kind)
    }

    /// Partition inputs into files the processor works on and files passed through
    /// unchanged. Unsupported files are dropped when passthrough is disabled.
    pub fn partition(&self, inputs: &[String]) -> (Vec<String>, Vec<String>) {
        let mut accepted = Vec::new();
        let mut passthrough = Vec::new();
        for path in inputs {
            if self.accepts(FileKind::of_path(path)) {
                accepted.push(path.clone());
            } else if self.passthrough_unsupported {
                passthrough.push(path.clone());
            }
        }
        (accepted, passthrough)
    }
}

/// Remove duplicate paths while preserving first-seen order.
pub fn deduplicate_paths(paths: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for path in paths {
        if seen.insert(path.clone()) {
            result.push(path);
        }
    }
    result
}

/// Inputs received by `step`: root steps receive the stage inputs, other steps
/// receive the merged, deduplicated outputs of their direct dependencies in
/// `depends_on` order.
pub fn resolve_step_inputs(
    step: &WorkflowStep,
    stage_inputs: &[String],
    step_outputs: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    if step.depends_on.is_empty() {
        return deduplicate_paths(stage_inputs.iter().cloned());
    }
    let mut inputs = Vec::new();
    for dependency in &step.depends_on {
        if let Some(outputs) = step_outputs.get(dependency) {
            inputs.extend(outputs.iter().cloned());
        }
    }
    deduplicate_paths(inputs)
}

/// Files passed to the next stage: outputs of leaf steps plus outputs of steps
/// that explicitly forward their files to the next stage, in definition order.
pub fn terminal_outputs(
    workflow: &WorkflowDefinition,
    step_outputs: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    let mut depended_on = HashSet::new();
    for step in &workflow.steps {
        for dependency in &step.depends_on {
            depended_on.insert(dependency.as_str());
        }
    }
    let mut outputs = Vec::new();
    for step in &workflow.steps {
        let is_leaf = !depended_on.contains(step.id.as_str());
        if (is_leaf || step.forward_to_next_stage)
            && let Some(step_outputs) = step_outputs.get(&step.id)
        {
            outputs.extend(step_outputs.iter().cloned());
        }
    }
    deduplicate_paths(outputs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workflow::{ProcessorKind, TriggerStage, WorkflowSettings, WorkflowStep};

    fn step(id: &str, depends_on: &[&str]) -> WorkflowStep {
        WorkflowStep {
            id: id.to_owned(),
            processor: ProcessorKind::Delete,
            depends_on: depends_on.iter().map(|value| (*value).to_owned()).collect(),
            ..WorkflowStep::default()
        }
    }

    #[test]
    fn classifies_common_extensions() {
        assert_eq!(FileKind::of_path("/r/part.flv"), FileKind::Video);
        assert_eq!(FileKind::of_path("/r/part.xml"), FileKind::Chat);
        assert_eq!(FileKind::of_path("/r/part.ass"), FileKind::Subtitle);
        assert_eq!(FileKind::of_path("/r/part_thumb.jpg"), FileKind::Image);
        assert_eq!(FileKind::of_path("/r/backup.tar.gz"), FileKind::Archive);
        assert_eq!(FileKind::of_path("/r/notes.txt"), FileKind::Other);
        assert_eq!(FileKind::of_path("noext"), FileKind::Other);
    }

    #[test]
    fn partitions_accepted_and_passthrough_inputs() {
        let routing = FileRouting {
            accepted_kinds: vec![FileKind::Video],
            passthrough_unsupported: true,
            output_mode: OutputMode::ProducedOnly,
            consumes_inputs: false,
            runs_without_inputs: false,
        };
        let (accepted, passthrough) =
            routing.partition(&["/r/a.flv".into(), "/r/a.xml".into(), "/r/b.mp4".into()]);
        assert_eq!(accepted, ["/r/a.flv", "/r/b.mp4"]);
        assert_eq!(passthrough, ["/r/a.xml"]);
    }

    #[test]
    fn step_inputs_use_direct_dependencies_only() {
        let definition = WorkflowDefinition {
            id: uuid::Uuid::now_v7(),
            name: "route".into(),
            description: None,
            trigger_stage: TriggerStage::Segment,
            steps: vec![step("a", &[]), step("b", &["a"]), step("c", &["b"])],
            settings: WorkflowSettings::default(),
        };
        let stage_inputs = vec!["/r/in.flv".into()];
        let mut outputs = HashMap::new();
        outputs.insert("a".into(), vec!["/r/a.mp4".into()]);
        outputs.insert("b".into(), vec!["/r/b.jpg".into()]);
        assert_eq!(
            resolve_step_inputs(&definition.steps[0], &stage_inputs, &outputs),
            ["/r/in.flv"]
        );
        assert_eq!(
            resolve_step_inputs(&definition.steps[2], &stage_inputs, &outputs),
            ["/r/b.jpg"]
        );
    }

    #[test]
    fn fan_in_merges_outputs_in_dependency_order() {
        let definition = WorkflowDefinition {
            id: uuid::Uuid::now_v7(),
            name: "fan-in".into(),
            description: None,
            trigger_stage: TriggerStage::Segment,
            steps: vec![
                step("video", &[]),
                step("thumb", &[]),
                step("upload", &["video", "thumb"]),
            ],
            settings: WorkflowSettings::default(),
        };
        let mut outputs = HashMap::new();
        outputs.insert("video".into(), vec!["/r/v.mp4".into(), "/r/v.mp4".into()]);
        outputs.insert("thumb".into(), vec!["/r/v.jpg".into()]);
        assert_eq!(
            resolve_step_inputs(&definition.steps[2], &[], &outputs),
            ["/r/v.mp4", "/r/v.jpg"]
        );
    }

    #[test]
    fn terminal_outputs_include_leaves_and_forwarded_steps() {
        let mut forwarded = step("remux", &[]);
        forwarded.forward_to_next_stage = true;
        let definition = WorkflowDefinition {
            id: uuid::Uuid::now_v7(),
            name: "terminal".into(),
            description: None,
            trigger_stage: TriggerStage::Segment,
            steps: vec![forwarded, step("thumb", &["remux"]), step("extra", &[])],
            settings: WorkflowSettings::default(),
        };
        let mut outputs = HashMap::new();
        outputs.insert("remux".into(), vec!["/r/out.mp4".into()]);
        outputs.insert("thumb".into(), vec!["/r/out.jpg".into()]);
        outputs.insert("extra".into(), vec!["/r/extra.txt".into()]);
        assert_eq!(
            terminal_outputs(&definition, &outputs),
            ["/r/out.mp4", "/r/out.jpg", "/r/extra.txt"]
        );
    }
}
