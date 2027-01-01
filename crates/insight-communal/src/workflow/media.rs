//! Remux, merge, thumbnail, audio extract, metadata, and ASS burn-in processors.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use insight_application::workflow::{ProcessContext, ProcessError, ProcessOutcome, ProcessRequest};
use insight_domain::workflow::{
    AssBurninConfig, AudioExtractConfig, FileKind, MergeConfig, MetadataConfig, RemuxConfig,
    SkippedFile, ThumbnailConfig, deduplicate_paths,
};

use super::ffmpeg::{
    ass_burnin_output_path, audio_extract_output_path, build_ass_burnin_args,
    build_audio_extract_args, build_concat_manifest, build_merge_args, build_metadata_args,
    build_remux_args, build_thumbnail_args, expand_metadata_tags, merge_output_path,
    metadata_output_path, probe_audio_codec, probe_duration, remux_output_path, run_ffmpeg,
    thumbnail_output_path,
};
use super::paths::{absolute_path, lower_extension};
use super::process::{CommandOutput, FfmpegProgress};
use super::redact::Redactor;

/// Shared tool configuration for media processors.
#[derive(Clone, Copy)]
pub(crate) struct MediaTools<'a> {
    pub ffmpeg_path: &'a str,
    pub ffprobe_path: &'a str,
    pub max_output_bytes: usize,
    pub redactor: &'a Redactor,
}

const METADATA_EXTENSIONS: &[&str] = &[
    "mp4", "m4a", "m4v", "mkv", "webm", "mov", "flv", "avi", "mp3", "ogg", "opus", "flac",
];

async fn ensure_parent_dir(path: &str) -> Result<(), ProcessError> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        tokio::fs::create_dir_all(parent).await.map_err(|error| {
            ProcessError::Failed(format!(
                "creating output directory {}: {error}",
                parent.display()
            ))
        })?;
    }
    Ok(())
}

async fn file_size(path: &str) -> Option<u64> {
    tokio::fs::metadata(path)
        .await
        .ok()
        .map(|metadata| metadata.len())
}

async fn ensure_missing_or_overwrite(output: &str, overwrite: bool) -> Result<(), ProcessError> {
    if !overwrite && tokio::fs::try_exists(output).await.unwrap_or(false) {
        return Err(ProcessError::NonRetryable(format!(
            "output already exists and overwrite is disabled: {output}"
        )));
    }
    Ok(())
}

async fn remove_path(path: &str) -> Result<(), ProcessError> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ProcessError::Failed(format!(
            "removing input {path}: {error}"
        ))),
    }
}

async fn expected_duration(
    config_duration: Option<f64>,
    start: Option<f64>,
    end: Option<f64>,
    ffprobe_path: &str,
    input: &str,
    context: &ProcessContext,
    tools: &MediaTools<'_>,
) -> Option<f64> {
    if let Some(duration) = config_duration {
        return Some(duration);
    }
    if let (Some(start), Some(end)) = (start, end)
        && end > start
    {
        return Some(end - start);
    }
    let duration = probe_duration(
        ffprobe_path,
        input,
        context,
        tools.redactor,
        tools.max_output_bytes,
    )
    .await?;
    Some(match (start, end) {
        (_, Some(end)) => (end - start.unwrap_or(0.0)).max(0.0),
        (Some(start), None) => (duration - start).max(0.0),
        _ => duration,
    })
}

fn failed_command(
    context: &ProcessContext,
    program: &str,
    command: &CommandOutput,
) -> ProcessError {
    let message = command.failure_message(program);
    context.error(message.clone());
    ProcessError::Failed(message)
}

/// Execute a remux/transcode step.
pub(crate) async fn process_remux(
    config: &RemuxConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: MediaTools<'_>,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    let mut accepted = Vec::new();
    let mut passthrough = Vec::new();
    let mut skipped = Vec::new();
    for input in &request.inputs {
        if matches!(FileKind::of_path(input), FileKind::Video | FileKind::Audio) {
            accepted.push(input.clone());
        } else {
            passthrough.push(input.clone());
            skipped.push(SkippedFile::new(input.clone(), "wrong_kind", true));
        }
    }
    if accepted.is_empty() {
        return Ok(ProcessOutcome {
            outputs: deduplicate_paths(passthrough),
            skipped,
            ..ProcessOutcome::default()
        });
    }
    let mut outputs = Vec::new();
    let mut produced = Vec::new();
    let mut removed = Vec::new();
    let mut input_size = 0_u64;
    let mut output_size = 0_u64;
    let total_files = accepted.len() as u64;

    for (index, input) in accepted.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if !Path::new(input).is_file() {
            return Err(ProcessError::MissingInput(input.clone()));
        }
        let output = remux_output_path(config, input, &request.metadata, request.created_at)?;
        ensure_missing_or_overwrite(&output, config.overwrite).await?;
        ensure_parent_dir(&output).await?;
        let source_size = file_size(input).await.unwrap_or(0);
        input_size = input_size.saturating_add(source_size);
        let duration = expected_duration(
            config.duration,
            config.start_time,
            config.end_time,
            tools.ffprobe_path,
            input,
            context,
            &tools,
        )
        .await;
        let args = build_remux_args(
            config,
            input,
            &output,
            &request.metadata,
            request.created_at,
        );
        context.info(format!("Remuxing {input} -> {output}"));
        let command = run_ffmpeg(
            tools.ffmpeg_path,
            &args,
            context,
            tools.redactor,
            tools.max_output_bytes,
            Some(FfmpegProgress {
                total_duration_secs: duration,
                files_done: index as u64,
                files_total: total_files,
            }),
        )
        .await?;
        if !command.success {
            return Err(failed_command(context, tools.ffmpeg_path, &command));
        }
        let Some(size) = tokio::fs::metadata(&output)
            .await
            .ok()
            .map(|metadata| metadata.len())
        else {
            return Err(ProcessError::Failed(format!(
                "ffmpeg reported success but output is missing: {output}"
            )));
        };
        output_size = output_size.saturating_add(size);
        produced.push(output.clone());
        outputs.push(output.clone());
        context.info(format!("Remux completed: {output}"));
        if config.remove_input_on_success {
            remove_path(input).await?;
            removed.push(input.clone());
            context.info(format!("Removed input file: {input}"));
        }
    }
    outputs.extend(passthrough);
    let produced_count = produced.len();
    let removed_count = removed.len();
    Ok(ProcessOutcome {
        outputs: deduplicate_paths(outputs),
        produced: deduplicate_paths(produced),
        removed: deduplicate_paths(removed),
        skipped,
        input_size_bytes: Some(input_size),
        output_size_bytes: Some(output_size),
        metadata: Some(serde_json::json!({
            "produced": produced_count,
            "removed": removed_count,
        })),
    })
}

/// Execute a lossless merge step.
pub(crate) async fn process_merge(
    config: &MergeConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: MediaTools<'_>,
) -> Result<ProcessOutcome, ProcessError> {
    let mut videos = Vec::new();
    let mut non_videos = Vec::new();
    for input in &request.inputs {
        if FileKind::of_path(input) == FileKind::Video {
            videos.push(input.clone());
        } else {
            non_videos.push(input.clone());
        }
    }
    let mut skipped = Vec::new();
    if !config.passthrough_non_video {
        for path in &non_videos {
            skipped.push(SkippedFile::new(path.clone(), "non_video", false));
        }
    }
    if videos.len() < 2 {
        if videos.len() == 1 {
            skipped.push(SkippedFile::new(videos[0].clone(), "single_input", true));
        }
        context.info(format!(
            "Merge received {} video(s); skipping merge and passing inputs through",
            videos.len()
        ));
        return Ok(ProcessOutcome {
            outputs: deduplicate_paths(request.inputs.clone()),
            skipped,
            metadata: Some(serde_json::json!({
                "status": "skipped",
                "reason": "single_input",
            })),
            ..ProcessOutcome::default()
        });
    }
    for video in &videos {
        if !Path::new(video).is_file() {
            return Err(ProcessError::MissingInput(video.clone()));
        }
    }
    let output = merge_output_path(config, &videos, &request.metadata, request.created_at)?;
    ensure_missing_or_overwrite(&output, config.overwrite).await?;
    ensure_parent_dir(&output).await?;
    let output_path = Path::new(&output);
    let parent = output_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let list_path = parent.join(format!(".concat-{}.txt", uuid::Uuid::now_v7()));
    let absolute_videos: Vec<String> = videos.iter().map(|video| absolute_path(video)).collect();
    let manifest = build_concat_manifest(&absolute_videos)?;
    tokio::fs::write(&list_path, manifest)
        .await
        .map_err(|error| {
            ProcessError::Failed(format!(
                "writing merge concat list {}: {error}",
                list_path.display()
            ))
        })?;
    let extension = lower_extension(&output);
    let args = build_merge_args(config, &list_path.to_string_lossy(), &output, &extension);
    context.info(format!("Merging {} segments -> {output}", videos.len()));
    let command_result = run_ffmpeg(
        tools.ffmpeg_path,
        &args,
        context,
        tools.redactor,
        tools.max_output_bytes,
        Some(FfmpegProgress {
            total_duration_secs: None,
            files_done: 0,
            files_total: 1,
        }),
    )
    .await;
    let _ = tokio::fs::remove_file(&list_path).await;
    let command = command_result?;
    if !command.success {
        return Err(failed_command(context, tools.ffmpeg_path, &command));
    }
    let Some(size) = file_size(&output).await else {
        return Err(ProcessError::Failed(format!(
            "ffmpeg reported success but merged output is missing: {output}"
        )));
    };
    let mut input_size = 0_u64;
    let mut removed = Vec::new();
    for video in &videos {
        input_size = input_size.saturating_add(file_size(video).await.unwrap_or(0));
        if config.remove_input_on_success {
            remove_path(video).await?;
            removed.push(video.clone());
        }
    }
    let mut outputs = vec![output.clone()];
    if config.passthrough_non_video {
        outputs.extend(non_videos);
    }
    Ok(ProcessOutcome {
        outputs: deduplicate_paths(outputs),
        produced: vec![output],
        removed: deduplicate_paths(removed),
        skipped,
        input_size_bytes: Some(input_size),
        output_size_bytes: Some(size),
        metadata: Some(serde_json::json!({
            "segments": videos.len(),
            "format": extension,
        })),
    })
}

/// Execute a thumbnail extraction step.
pub(crate) async fn process_thumbnail(
    config: &ThumbnailConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: MediaTools<'_>,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    let mut outputs = Vec::new();
    let mut produced = Vec::new();
    let mut skipped = Vec::new();
    let videos: Vec<String> = request
        .inputs
        .iter()
        .filter(|input| FileKind::of_path(input) == FileKind::Video)
        .cloned()
        .collect();
    let mut passthrough = Vec::new();
    for input in &request.inputs {
        if FileKind::of_path(input) != FileKind::Video {
            let reason = if FileKind::of_path(input) == FileKind::Image {
                "already_image"
            } else {
                "wrong_kind"
            };
            skipped.push(SkippedFile::new(input.clone(), reason, true));
            passthrough.push(input.clone());
        }
    }
    let total_files = videos.len() as u64;
    let mut output_size = 0_u64;
    for (index, input) in videos.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if !Path::new(input).is_file() {
            return Err(ProcessError::MissingInput(input.clone()));
        }
        let output = thumbnail_output_path(config, input);
        ensure_missing_or_overwrite(&output, config.overwrite).await?;
        if tokio::fs::try_exists(&output).await.unwrap_or(false) {
            let _ = tokio::fs::remove_file(&output).await;
        }
        ensure_parent_dir(&output).await?;
        let mut seek_secs = config.timestamp_secs;
        loop {
            let args = build_thumbnail_args(config, input, &output, seek_secs);
            context.info(format!(
                "Extracting thumbnail from {input} at {seek_secs:.2}s"
            ));
            let command = run_ffmpeg(
                tools.ffmpeg_path,
                &args,
                context,
                tools.redactor,
                tools.max_output_bytes,
                Some(FfmpegProgress {
                    total_duration_secs: None,
                    files_done: index as u64,
                    files_total: total_files,
                }),
            )
            .await?;
            let produced_nonempty = tokio::fs::metadata(&output)
                .await
                .map(|metadata| metadata.is_file() && metadata.len() > 0)
                .unwrap_or(false);
            if !command.success {
                if seek_secs > 0.0 && !produced_nonempty {
                    let _ = tokio::fs::remove_file(&output).await;
                    context.info(format!(
                        "No frame at {seek_secs:.2}s; retrying with the first frame"
                    ));
                    seek_secs = 0.0;
                    continue;
                }
                let stderr = &command.stderr;
                let no_frames = stderr.contains("does not contain any stream")
                    || stderr.contains("Output file is empty")
                    || stderr.contains("Nothing was written into output file")
                    || stderr.contains("Invalid data found")
                    || stderr.contains("no video stream");
                if no_frames {
                    let _ = tokio::fs::remove_file(&output).await;
                    skipped.push(SkippedFile::new(input.clone(), "no_video_frames", true));
                    passthrough.push(input.clone());
                    break;
                }
                let _ = tokio::fs::remove_file(&output).await;
                return Err(failed_command(context, tools.ffmpeg_path, &command));
            }
            if !produced_nonempty {
                let _ = tokio::fs::remove_file(&output).await;
                if seek_secs > 0.0 {
                    seek_secs = 0.0;
                    continue;
                }
                skipped.push(SkippedFile::new(input.clone(), "no_video_frames", true));
                passthrough.push(input.clone());
                break;
            }
            let size = file_size(&output).await.unwrap_or(0);
            output_size = output_size.saturating_add(size);
            produced.push(output.clone());
            outputs.push(output.clone());
            context.info(format!("Thumbnail extracted: {output}"));
            break;
        }
    }
    outputs.extend(passthrough);
    let thumbnail_count = produced.len();
    Ok(ProcessOutcome {
        outputs: deduplicate_paths(outputs),
        produced: deduplicate_paths(produced),
        removed: Vec::new(),
        skipped,
        input_size_bytes: None,
        output_size_bytes: Some(output_size),
        metadata: Some(serde_json::json!({
            "thumbnails": thumbnail_count,
        })),
    })
}

fn has_no_audio_error(stderr: &str) -> bool {
    stderr.contains("does not contain any stream")
        || stderr.contains("Output file does not contain any stream")
        || stderr.contains("no audio")
}

/// Execute an audio extraction step.
pub(crate) async fn process_audio_extract(
    config: &AudioExtractConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: MediaTools<'_>,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    let mut accepted = Vec::new();
    let mut passthrough = Vec::new();
    let mut skipped = Vec::new();
    for input in &request.inputs {
        if matches!(FileKind::of_path(input), FileKind::Video | FileKind::Audio) {
            accepted.push(input.clone());
        } else {
            passthrough.push(input.clone());
            skipped.push(SkippedFile::new(input.clone(), "wrong_kind", true));
        }
    }
    let mut outputs = Vec::new();
    let mut produced = Vec::new();
    let mut input_size = 0_u64;
    let mut output_size = 0_u64;
    let total_files = accepted.len() as u64;
    for (index, input) in accepted.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if !Path::new(input).is_file() {
            return Err(ProcessError::MissingInput(input.clone()));
        }
        let source_codec = match probe_audio_codec(
            tools.ffprobe_path,
            input,
            context,
            tools.redactor,
            tools.max_output_bytes,
        )
        .await
        {
            Ok(Some(codec)) => Some(codec),
            Ok(None) => {
                skipped.push(SkippedFile::new(input.clone(), "no_audio_stream", true));
                passthrough.push(input.clone());
                continue;
            }
            Err(error) => {
                context.warn(format!(
                    "Could not probe audio stream for {input}: {error}; trying ffmpeg"
                ));
                None
            }
        };
        let output = audio_extract_output_path(
            config,
            input,
            source_codec.as_deref(),
            &request.metadata,
            request.created_at,
        )?;
        ensure_missing_or_overwrite(&output, config.overwrite).await?;
        ensure_parent_dir(&output).await?;
        let duration =
            expected_duration(None, None, None, tools.ffprobe_path, input, context, &tools).await;
        let args = build_audio_extract_args(config, input, &output);
        context.info(format!("Extracting audio {input} -> {output}"));
        let command = run_ffmpeg(
            tools.ffmpeg_path,
            &args,
            context,
            tools.redactor,
            tools.max_output_bytes,
            Some(FfmpegProgress {
                total_duration_secs: duration,
                files_done: index as u64,
                files_total: total_files,
            }),
        )
        .await?;
        if !command.success {
            if has_no_audio_error(&command.stderr) {
                let _ = tokio::fs::remove_file(&output).await;
                skipped.push(SkippedFile::new(input.clone(), "no_audio_stream", true));
                passthrough.push(input.clone());
                continue;
            }
            return Err(failed_command(context, tools.ffmpeg_path, &command));
        }
        let Some(size) = file_size(&output).await else {
            return Err(ProcessError::Failed(format!(
                "ffmpeg reported success but audio output is missing: {output}"
            )));
        };
        input_size = input_size.saturating_add(file_size(input).await.unwrap_or(0));
        output_size = output_size.saturating_add(size);
        produced.push(output.clone());
        outputs.push(output);
        context.info(format!("Audio extracted in {input}"));
    }
    outputs.extend(passthrough);
    let audio_count = produced.len();
    Ok(ProcessOutcome {
        outputs: deduplicate_paths(outputs),
        produced: deduplicate_paths(produced),
        removed: Vec::new(),
        skipped,
        input_size_bytes: Some(input_size),
        output_size_bytes: Some(output_size),
        metadata: Some(serde_json::json!({
            "audio_files": audio_count,
        })),
    })
}

/// Execute a metadata embedding step.
pub(crate) async fn process_metadata(
    config: &MetadataConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: MediaTools<'_>,
) -> Result<ProcessOutcome, ProcessError> {
    let expanded = expand_metadata_tags(config, &request.metadata, request.created_at);
    let mut outputs = Vec::new();
    let mut produced = Vec::new();
    let mut removed = Vec::new();
    let mut skipped = Vec::new();
    let mut passthrough = Vec::new();
    let mut input_size = 0_u64;
    let mut output_size = 0_u64;
    let supported: Vec<String> = request
        .inputs
        .iter()
        .filter(|input| METADATA_EXTENSIONS.contains(&lower_extension(input).as_str()))
        .cloned()
        .collect();
    for input in &request.inputs {
        if !METADATA_EXTENSIONS.contains(&lower_extension(input).as_str()) {
            skipped.push(SkippedFile::new(input.clone(), "unsupported_format", true));
            passthrough.push(input.clone());
        }
    }
    let total_files = supported.len() as u64;
    for (index, input) in supported.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if !Path::new(input).is_file() {
            return Err(ProcessError::MissingInput(input.clone()));
        }
        let output = metadata_output_path(&expanded, input, &request.metadata, request.created_at)?;
        ensure_missing_or_overwrite(&output, expanded.overwrite).await?;
        ensure_parent_dir(&output).await?;
        let source_size = file_size(input).await.unwrap_or(0);
        let args = build_metadata_args(&expanded, input, &output);
        context.info(format!("Writing metadata {input} -> {output}"));
        let command = run_ffmpeg(
            tools.ffmpeg_path,
            &args,
            context,
            tools.redactor,
            tools.max_output_bytes,
            Some(FfmpegProgress {
                total_duration_secs: None,
                files_done: index as u64,
                files_total: total_files,
            }),
        )
        .await?;
        if !command.success {
            let unsupported_format = command.stderr.contains("Invalid data found")
                || command.stderr.contains("could not find codec");
            if unsupported_format {
                let _ = tokio::fs::remove_file(&output).await;
                skipped.push(SkippedFile::new(input.clone(), "unsupported_format", true));
                passthrough.push(input.clone());
                continue;
            }
            return Err(failed_command(context, tools.ffmpeg_path, &command));
        }
        let Some(size) = file_size(&output).await else {
            return Err(ProcessError::Failed(format!(
                "ffmpeg reported success but metadata output is missing: {output}"
            )));
        };
        input_size = input_size.saturating_add(source_size);
        output_size = output_size.saturating_add(size);
        produced.push(output.clone());
        outputs.push(output);
        if expanded.remove_input_on_success {
            remove_path(input).await?;
            removed.push(input.clone());
        }
    }
    outputs.extend(passthrough);
    let metadata_count = produced.len();
    Ok(ProcessOutcome {
        outputs: deduplicate_paths(outputs),
        produced: deduplicate_paths(produced),
        removed: deduplicate_paths(removed),
        skipped,
        input_size_bytes: Some(input_size),
        output_size_bytes: Some(output_size),
        metadata: Some(serde_json::json!({
            "metadata_files": metadata_count,
        })),
    })
}

fn lower_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|value| value.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn build_ass_index(inputs: &[String]) -> HashMap<String, String> {
    let mut index = HashMap::new();
    for input in inputs {
        if lower_extension(input) == "ass" {
            index.insert(lower_stem(input), input.clone());
        }
    }
    index
}

fn match_ass_by_stem(video_path: &str, ass_by_stem: &HashMap<String, String>) -> Option<String> {
    let stem = lower_stem(video_path);
    if let Some(ass) = ass_by_stem.get(&stem) {
        return Some(ass.clone());
    }
    let alternate = format!("{stem}_danmaku");
    ass_by_stem.get(&alternate).cloned()
}

async fn resolve_ass_for_video(
    video_path: &str,
    strategy: insight_domain::workflow::AssMatchStrategy,
    ass_by_stem: &HashMap<String, String>,
) -> Option<String> {
    if let Some(ass) = match_ass_by_stem(video_path, ass_by_stem) {
        return Some(ass);
    }
    if strategy == insight_domain::workflow::AssMatchStrategy::Manifest {
        let stem = lower_stem(video_path);
        let parent = Path::new(video_path)
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty());
        for candidate in [format!("{stem}.ass"), format!("{stem}_danmaku.ass")] {
            let path = match parent {
                Some(parent) => parent.join(&candidate),
                None => Path::new(&candidate).to_path_buf(),
            };
            if tokio::fs::try_exists(&path).await.unwrap_or(false) {
                return Some(path.to_string_lossy().into_owned());
            }
        }
    }
    None
}

/// Execute an ASS burn-in step.
pub(crate) async fn process_ass_burnin(
    config: &AssBurninConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    tools: MediaTools<'_>,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    let videos: Vec<String> = request
        .inputs
        .iter()
        .filter(|input| FileKind::of_path(input) == FileKind::Video)
        .cloned()
        .collect();
    let mut skipped = Vec::new();
    for input in &request.inputs {
        if FileKind::of_path(input) != FileKind::Video && lower_extension(input) != "ass" {
            skipped.push(SkippedFile::new(
                input.clone(),
                "wrong_kind",
                config.passthrough_inputs,
            ));
        }
    }
    if videos.is_empty() {
        return Ok(ProcessOutcome {
            outputs: if config.passthrough_inputs {
                deduplicate_paths(request.inputs.clone())
            } else {
                Vec::new()
            },
            skipped,
            metadata: Some(serde_json::json!({
                "status": "skipped",
                "reason": "no_video_inputs",
            })),
            ..ProcessOutcome::default()
        });
    }
    let ass_by_stem = build_ass_index(&request.inputs);
    let mut consumed_ass: HashSet<String> = HashSet::new();
    let mut produced = Vec::new();
    let mut passed_through_videos = Vec::new();
    let mut succeeded_videos = Vec::new();
    let mut matched_ass = Vec::new();
    let mut input_size = 0_u64;
    let mut output_size = 0_u64;
    let total_files = videos.len() as u64;

    for (index, video) in videos.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if !Path::new(video).is_file() {
            return Err(ProcessError::MissingInput(video.clone()));
        }
        let Some(ass_path) =
            resolve_ass_for_video(video, config.match_strategy, &ass_by_stem).await
        else {
            if config.require_ass {
                return Err(ProcessError::Failed(format!(
                    "No ASS subtitle found for video input: {video}"
                )));
            }
            skipped.push(SkippedFile::new(
                video.clone(),
                "no_matching_subtitle",
                true,
            ));
            passed_through_videos.push(video.clone());
            continue;
        };
        if !Path::new(&ass_path).is_file() {
            if config.require_ass {
                return Err(ProcessError::Failed(format!(
                    "Matched ASS subtitle does not exist for video {video}: {ass_path}"
                )));
            }
            skipped.push(SkippedFile::new(video.clone(), "subtitle_missing", true));
            passed_through_videos.push(video.clone());
            continue;
        }
        let consumed_key = absolute_path(&ass_path);
        if !consumed_ass.insert(consumed_key) {
            context.warn(format!(
                "Skipping {video}: subtitle {ass_path} was already burned into an earlier video"
            ));
            skipped.push(SkippedFile::new(
                video.clone(),
                "subtitle_already_used",
                true,
            ));
            passed_through_videos.push(video.clone());
            continue;
        }
        let output = ass_burnin_output_path(config, video)?;
        ensure_missing_or_overwrite(&output, config.overwrite).await?;
        ensure_parent_dir(&output).await?;
        let duration =
            expected_duration(None, None, None, tools.ffprobe_path, video, context, &tools).await;
        let args = build_ass_burnin_args(config, video, &ass_path, &output);
        context.info(format!("Burning ASS {ass_path} into {video} -> {output}"));
        let command = run_ffmpeg(
            tools.ffmpeg_path,
            &args,
            context,
            tools.redactor,
            tools.max_output_bytes,
            Some(FfmpegProgress {
                total_duration_secs: duration,
                files_done: index as u64,
                files_total: total_files,
            }),
        )
        .await?;
        if !command.success {
            return Err(failed_command(context, tools.ffmpeg_path, &command));
        }
        let Some(size) = file_size(&output).await else {
            return Err(ProcessError::Failed(format!(
                "ffmpeg reported success but burn-in output is missing: {output}"
            )));
        };
        input_size = input_size.saturating_add(file_size(video).await.unwrap_or(0));
        output_size = output_size.saturating_add(size);
        produced.push(output);
        succeeded_videos.push(video.clone());
        matched_ass.push(ass_path);
    }

    let mut removed = Vec::new();
    if config.delete_source_videos_on_success {
        for video in &succeeded_videos {
            remove_path(video).await?;
            removed.push(video.clone());
        }
    }
    if config.delete_source_ass_on_success {
        let mut seen = HashSet::new();
        for ass_path in &matched_ass {
            if seen.insert(ass_path.clone()) {
                remove_path(ass_path).await?;
                removed.push(ass_path.clone());
            }
        }
    }
    let removed_set: HashSet<&str> = removed.iter().map(String::as_str).collect();
    let outputs = if config.passthrough_inputs {
        let mut outputs = Vec::new();
        for input in &request.inputs {
            if removed_set.contains(input.as_str()) {
                continue;
            }
            if config.exclude_ass_from_passthrough && lower_extension(input) == "ass" {
                continue;
            }
            outputs.push(input.clone());
        }
        outputs.extend(produced.iter().cloned());
        deduplicate_paths(outputs)
    } else {
        let mut outputs = produced.clone();
        for video in &passed_through_videos {
            if !removed_set.contains(video.as_str()) {
                outputs.push(video.clone());
            }
        }
        deduplicate_paths(outputs)
    };
    Ok(ProcessOutcome {
        outputs,
        produced: deduplicate_paths(produced),
        removed: deduplicate_paths(removed),
        skipped,
        input_size_bytes: Some(input_size),
        output_size_bytes: Some(output_size),
        metadata: Some(serde_json::json!({
            "burned": succeeded_videos.len(),
            "videos": videos.len(),
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ass_index_matches_video_stem_and_danmaku_variant() {
        let inputs = vec![
            "/rec/part.flv".to_owned(),
            "/rec/part.ass".to_owned(),
            "/rec/other.mp4".to_owned(),
            "/rec/other_danmaku.ass".to_owned(),
        ];
        let index = build_ass_index(&inputs);
        assert_eq!(
            match_ass_by_stem("/rec/part.flv", &index).as_deref(),
            Some("/rec/part.ass")
        );
        assert_eq!(
            match_ass_by_stem("/rec/other.mp4", &index).as_deref(),
            Some("/rec/other_danmaku.ass")
        );
        assert_eq!(match_ass_by_stem("/rec/missing.mp4", &index), None);
    }

    #[test]
    fn no_audio_error_patterns_are_recognized() {
        assert!(has_no_audio_error(
            "Output file does not contain any stream"
        ));
        assert!(has_no_audio_error(
            "Stream map '0:a' matches no audio stream"
        ));
        assert!(!has_no_audio_error(
            "Invalid data found when processing input"
        ));
    }

    #[test]
    fn metadata_extensions_are_case_insensitive() {
        let upper = lower_extension("/rec/a.MP4");
        assert!(METADATA_EXTENSIONS.contains(&upper.as_str()));
    }
}
