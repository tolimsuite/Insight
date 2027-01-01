//! Infrastructure processor runner implementing the application step port.

use std::collections::HashSet;
use std::path::Path;

use async_trait::async_trait;

use insight_application::workflow::{
    ProcessContext, ProcessError, ProcessOutcome, ProcessRequest, StepProcessor,
};
use insight_domain::workflow::{
    ArchiveConfig, AssBurninConfig, AudioExtractConfig, CopyMoveConfig, DanmakuToAssConfig,
    DeleteConfig, FileKind, MergeConfig, MetadataConfig, ProcessorKind, RemuxConfig, SkippedFile,
    StepProgress, StrmConfig, ThumbnailConfig, decode_step_config, deduplicate_paths,
};

use super::archive;
use super::danmaku::{convert_one, default_ass_output, resolve_canvas};
use super::execute;
use super::files;
use super::media::{self, MediaTools};
use super::paths::lower_extension;
use super::redact::Redactor;

/// Configurable external tool settings for workflow processors.
#[derive(Debug, Clone)]
pub struct WorkflowToolConfig {
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub shell_path: Option<String>,
    pub default_execute_timeout_secs: u64,
    pub max_output_bytes: usize,
    pub redact_secrets: Vec<String>,
}

impl Default for WorkflowToolConfig {
    fn default() -> Self {
        let ffmpeg_path = std::env::var("FFMPEG_PATH")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "ffmpeg".to_owned());
        let ffprobe_path = std::env::var("FFPROBE_PATH")
            .ok()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| "ffprobe".to_owned());
        Self {
            ffmpeg_path,
            ffprobe_path,
            shell_path: None,
            default_execute_timeout_secs: 3600,
            max_output_bytes: 256 * 1024,
            redact_secrets: Vec::new(),
        }
    }
}

impl WorkflowToolConfig {
    /// Set the FFmpeg binary path.
    pub fn with_ffmpeg_path(mut self, path: impl Into<String>) -> Self {
        self.ffmpeg_path = path.into();
        self
    }

    /// Set the FFprobe binary path.
    pub fn with_ffprobe_path(mut self, path: impl Into<String>) -> Self {
        self.ffprobe_path = path.into();
        self
    }

    /// Add literal secret values that must be redacted from logs and errors.
    pub fn with_redact_secrets(mut self, secrets: Vec<String>) -> Self {
        self.redact_secrets = secrets;
        self
    }
}

/// Processor runner executing all post-processing operations.
#[derive(Debug, Clone)]
pub struct WorkflowProcessorRunner {
    tools: WorkflowToolConfig,
}

impl Default for WorkflowProcessorRunner {
    fn default() -> Self {
        Self::new(WorkflowToolConfig::default())
    }
}

impl WorkflowProcessorRunner {
    /// Create a runner with the supplied external tool configuration.
    pub fn new(tools: WorkflowToolConfig) -> Self {
        Self { tools }
    }

    /// Borrow the tool configuration.
    pub fn tool_config(&self) -> &WorkflowToolConfig {
        &self.tools
    }
}

fn decode_config<T>(value: &serde_json::Value, kind: ProcessorKind) -> Result<T, ProcessError>
where
    T: serde::de::DeserializeOwned + Default,
{
    decode_step_config::<T>(value).map_err(|error| {
        ProcessError::InvalidConfig(format!("invalid {} config: {error}", kind.as_str()))
    })
}

async fn process_danmaku_to_ass(
    config: &DanmakuToAssConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: &WorkflowToolConfig,
    redactor: &Redactor,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    let mut xml_inputs = Vec::new();
    let mut passthrough = Vec::new();
    let mut skipped = Vec::new();
    for input in &request.inputs {
        if FileKind::of_path(input) == FileKind::Chat && lower_extension(input) == "xml" {
            xml_inputs.push(input.clone());
        } else {
            passthrough.push(input.clone());
            skipped.push(SkippedFile::new(input.clone(), "wrong_kind", true));
        }
    }
    if xml_inputs.is_empty() {
        return Ok(ProcessOutcome {
            outputs: deduplicate_paths(request.inputs.clone()),
            skipped,
            metadata: Some(serde_json::json!({
                "status": "skipped",
                "reason": "no_danmaku_inputs",
            })),
            ..ProcessOutcome::default()
        });
    }
    let mut produced = Vec::new();
    let mut removed = Vec::new();
    let total_files = xml_inputs.len() as u64;
    for (index, input) in xml_inputs.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if !Path::new(input).is_file() {
            return Err(ProcessError::MissingInput(input.clone()));
        }
        let output = default_ass_output(input);
        if !config.overwrite && tokio::fs::try_exists(&output).await.unwrap_or(false) {
            return Err(ProcessError::NonRetryable(format!(
                "ASS output already exists and overwrite is disabled: {output}"
            )));
        }
        let canvas = resolve_canvas(
            config,
            input,
            &request.inputs,
            &tools.ffprobe_path,
            context,
            redactor,
            tools.max_output_bytes,
        )
        .await;
        convert_one(config, canvas, input, &output, config.overwrite, context).await?;
        produced.push(output.clone());
        if config.delete_source_xml_on_success {
            tokio::fs::remove_file(input).await.map_err(|error| {
                ProcessError::Failed(format!("removing source danmaku {input}: {error}"))
            })?;
            removed.push(input.clone());
        }
        context.report_progress(StepProgress {
            percent: Some(((index + 1) as f64 / total_files as f64 * 100.0) as f32),
            bytes_done: None,
            bytes_total: None,
            files_done: Some((index + 1) as u64),
            files_total: Some(total_files),
            message: None,
        });
    }
    let removed_set: HashSet<&str> = removed.iter().map(String::as_str).collect();
    let mut outputs = produced.clone();
    outputs.extend(passthrough);
    if config.passthrough_inputs {
        for input in &xml_inputs {
            if !removed_set.contains(input.as_str()) {
                outputs.push(input.clone());
            }
        }
    }
    Ok(ProcessOutcome {
        outputs: deduplicate_paths(outputs),
        produced: deduplicate_paths(produced),
        removed: deduplicate_paths(removed),
        skipped,
        input_size_bytes: None,
        output_size_bytes: None,
        metadata: Some(serde_json::json!({
            "converted": xml_inputs.len(),
        })),
    })
}

#[async_trait]
impl StepProcessor for WorkflowProcessorRunner {
    async fn process(
        &self,
        request: &ProcessRequest,
        context: &ProcessContext,
    ) -> Result<ProcessOutcome, ProcessError> {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let redactor = Redactor::new(self.tools.redact_secrets.clone());
        let media_tools = MediaTools {
            ffmpeg_path: &self.tools.ffmpeg_path,
            ffprobe_path: &self.tools.ffprobe_path,
            max_output_bytes: self.tools.max_output_bytes,
            redactor: &redactor,
        };
        match request.processor {
            ProcessorKind::Remux => {
                let config: RemuxConfig = decode_config(&request.config, ProcessorKind::Remux)?;
                media::process_remux(&config, request, context, media_tools).await
            }
            ProcessorKind::Merge => {
                let config: MergeConfig = decode_config(&request.config, ProcessorKind::Merge)?;
                media::process_merge(&config, request, context, media_tools).await
            }
            ProcessorKind::Thumbnail => {
                let config: ThumbnailConfig =
                    decode_config(&request.config, ProcessorKind::Thumbnail)?;
                media::process_thumbnail(&config, request, context, media_tools).await
            }
            ProcessorKind::AudioExtract => {
                let config: AudioExtractConfig =
                    decode_config(&request.config, ProcessorKind::AudioExtract)?;
                media::process_audio_extract(&config, request, context, media_tools).await
            }
            ProcessorKind::Archive => {
                let config: ArchiveConfig = decode_config(&request.config, ProcessorKind::Archive)?;
                archive::create_archive(
                    config,
                    request.inputs.clone(),
                    &request.metadata,
                    request.created_at,
                    context,
                )
                .await
            }
            ProcessorKind::Metadata => {
                let config: MetadataConfig =
                    decode_config(&request.config, ProcessorKind::Metadata)?;
                media::process_metadata(&config, request, context, media_tools).await
            }
            ProcessorKind::DanmakuToAss => {
                let config: DanmakuToAssConfig =
                    decode_config(&request.config, ProcessorKind::DanmakuToAss)?;
                process_danmaku_to_ass(&config, request, context, &self.tools, &redactor).await
            }
            ProcessorKind::AssBurnin => {
                let config: AssBurninConfig =
                    decode_config(&request.config, ProcessorKind::AssBurnin)?;
                media::process_ass_burnin(&config, request, context, media_tools).await
            }
            ProcessorKind::CopyMove => {
                let config: CopyMoveConfig =
                    decode_config(&request.config, ProcessorKind::CopyMove)?;
                files::process_copy_move(
                    &config,
                    request.inputs.clone(),
                    &request.metadata,
                    request.created_at,
                    context,
                )
                .await
            }
            ProcessorKind::Strm => {
                let config: StrmConfig = decode_config(&request.config, ProcessorKind::Strm)?;
                files::process_strm(
                    &config,
                    request.inputs.clone(),
                    &request.metadata,
                    request.created_at,
                    context,
                )
                .await
            }
            ProcessorKind::Delete => {
                let config: DeleteConfig = decode_config(&request.config, ProcessorKind::Delete)?;
                files::process_delete(&config, request.inputs.clone(), &request.metadata, context)
                    .await
            }
            ProcessorKind::Execute => {
                let config = execute::parse_execute_config(&request.config)?;
                execute::process_execute(
                    &config,
                    request,
                    context,
                    self.tools.shell_path.as_deref(),
                    self.tools.default_execute_timeout_secs,
                    self.tools.max_output_bytes,
                    &redactor,
                )
                .await
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_config_reports_processor_name() {
        let error = decode_config::<ArchiveConfig>(
            &serde_json::json!({ "compression_level": "many" }),
            ProcessorKind::Archive,
        )
        .unwrap_err();
        assert!(error.to_string().contains("archive"));
    }
}
