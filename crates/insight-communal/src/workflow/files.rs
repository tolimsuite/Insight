//! Local file operations: copy/move, STRM generation, and deletion.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use regex::RegexSet;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

use insight_application::workflow::{ProcessContext, ProcessError, ProcessOutcome};
use insight_domain::workflow::{
    CopyMoveConfig, CopyMoveOperation, DeleteConfig, FileKind, SkippedFile, StepProgress,
    StrmConfig, TaskMetadata, deduplicate_paths,
};

use super::ffmpeg::non_empty_trimmed;
use super::paths::{
    expand_path_placeholders, expand_time_tokens, fill_tokens, is_http_link, percent_encode_value,
    sanitize_filename_component,
};

const COPY_CHUNK_SIZE: usize = 64 * 1024;
const COPY_PROGRESS_BYTES: u64 = 1024 * 1024;
const COPY_PROGRESS_INTERVAL: Duration = Duration::from_millis(500);

fn same_path(left: &str, right: &str) -> bool {
    left == right
}

async fn copy_file_cancellable(
    source: &Path,
    temp: &Path,
    context: &ProcessContext,
    bytes_before: u64,
    total_bytes: u64,
    file_index: u64,
    files_total: u64,
) -> Result<u64, ProcessError> {
    let mut input = tokio::fs::File::open(source)
        .await
        .map_err(|error| ProcessError::Failed(format!("opening {}: {error}", source.display())))?;
    let mut output = tokio::fs::File::create(temp)
        .await
        .map_err(|error| ProcessError::Failed(format!("creating {}: {error}", temp.display())))?;
    let mut buffer = vec![0_u8; COPY_CHUNK_SIZE];
    let mut copied = 0_u64;
    let mut last_report_bytes = 0_u64;
    let mut last_report = Instant::now();
    loop {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let read = input.read(&mut buffer).await.map_err(|error| {
            ProcessError::Failed(format!("reading {}: {error}", source.display()))
        })?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read]).await.map_err(|error| {
            ProcessError::Failed(format!("writing {}: {error}", temp.display()))
        })?;
        copied = copied.saturating_add(read as u64);
        if copied.saturating_sub(last_report_bytes) >= COPY_PROGRESS_BYTES
            || last_report.elapsed() >= COPY_PROGRESS_INTERVAL
        {
            last_report_bytes = copied;
            last_report = Instant::now();
            let done = bytes_before.saturating_add(copied);
            let percent = if total_bytes == 0 {
                Some(100.0)
            } else {
                Some(((done as f64 / total_bytes as f64) * 100.0).clamp(0.0, 100.0) as f32)
            };
            context.report_progress(StepProgress {
                percent,
                bytes_done: Some(done),
                bytes_total: Some(total_bytes),
                files_done: Some(file_index),
                files_total: Some(files_total),
                message: None,
            });
        }
    }
    output
        .flush()
        .await
        .map_err(|error| ProcessError::Failed(format!("flushing {}: {error}", temp.display())))?;
    output
        .sync_all()
        .await
        .map_err(|error| ProcessError::Failed(format!("syncing {}: {error}", temp.display())))?;
    Ok(copied)
}

async fn publish_file(
    temp: &Path,
    destination: &Path,
    overwrite: bool,
) -> Result<(), ProcessError> {
    if destination.exists() {
        if !overwrite {
            return Err(ProcessError::NonRetryable(format!(
                "destination already exists and overwrite is disabled: {}",
                destination.display()
            )));
        }
        tokio::fs::remove_file(destination).await.map_err(|error| {
            ProcessError::Failed(format!(
                "replacing destination {}: {error}",
                destination.display()
            ))
        })?;
    }
    tokio::fs::rename(temp, destination).await.map_err(|error| {
        ProcessError::Failed(format!(
            "renaming {} to {}: {error}",
            temp.display(),
            destination.display()
        ))
    })
}

/// Execute a copy or move step.
pub(crate) async fn process_copy_move(
    config: &CopyMoveConfig,
    inputs: Vec<String>,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
    context: &ProcessContext,
) -> Result<ProcessOutcome, ProcessError> {
    let destination = non_empty_trimmed(config.destination.as_deref())
        .ok_or_else(|| ProcessError::InvalidConfig("copy_move destination is required".into()))?;
    let reference = metadata.reference_time(config.time_anchor, job_created);
    let destination_dir = PathBuf::from(expand_path_placeholders(destination, metadata, reference));
    let exclude_set = if config.exclude_patterns.is_empty() {
        None
    } else {
        Some(RegexSet::new(&config.exclude_patterns).map_err(|error| {
            ProcessError::InvalidConfig(format!("invalid exclude pattern: {error}"))
        })?)
    };

    let mut skipped: Vec<SkippedFile> = Vec::new();
    let mut included: Vec<String> = Vec::new();
    for input in &inputs {
        let file_name = Path::new(input)
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_default();
        let excluded = exclude_set.as_ref().is_some_and(|set| {
            set.is_match(input) || (!file_name.is_empty() && set.is_match(&file_name))
        });
        if excluded {
            skipped.push(SkippedFile::new(input.clone(), "excluded_by_filter", false));
        } else {
            included.push(input.clone());
        }
    }
    if included.is_empty() {
        return Ok(ProcessOutcome {
            skipped,
            ..ProcessOutcome::default()
        });
    }

    let mut planned: Vec<(String, PathBuf)> = Vec::with_capacity(included.len());
    let mut destinations: HashMap<String, String> = HashMap::new();
    for input in &included {
        let source = Path::new(input);
        let Some(file_name) = source.file_name() else {
            return Err(ProcessError::InvalidConfig(format!(
                "input has no file name: {input}"
            )));
        };
        let destination_path = destination_dir.join(file_name);
        let destination_text = destination_path.to_string_lossy().into_owned();
        if let Some(earlier) = destinations.insert(destination_text.clone(), input.clone()) {
            return Err(ProcessError::NonRetryable(format!(
                "inputs {earlier} and {input} would both be written to {destination_text}"
            )));
        }
        planned.push((input.clone(), destination_path));
    }

    if config.create_dirs {
        tokio::fs::create_dir_all(&destination_dir)
            .await
            .map_err(|error| {
                ProcessError::Failed(format!(
                    "creating destination directory {}: {error}",
                    destination_dir.display()
                ))
            })?;
    } else if !destination_dir.is_dir() {
        return Err(ProcessError::NonRetryable(format!(
            "destination directory does not exist: {}",
            destination_dir.display()
        )));
    }

    let mut total_bytes = 0_u64;
    for (input, destination) in &planned {
        let destination_text = destination.to_string_lossy().into_owned();
        if same_path(input, &destination_text) {
            continue;
        }
        let metadata = tokio::fs::metadata(input).await.map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ProcessError::MissingInput(input.clone())
            } else {
                ProcessError::Failed(format!("reading metadata for {input}: {error}"))
            }
        })?;
        if !metadata.is_file() {
            return Err(ProcessError::InvalidConfig(format!(
                "copy_move input is not a file: {input}"
            )));
        }
        if !config.overwrite && tokio::fs::try_exists(destination).await.unwrap_or(false) {
            return Err(ProcessError::NonRetryable(format!(
                "destination already exists and overwrite is disabled: {}",
                destination.display()
            )));
        }
        total_bytes = total_bytes.saturating_add(metadata.len());
    }

    let mut bytes_before = 0_u64;
    let mut outputs = Vec::with_capacity(planned.len());
    let mut produced = Vec::new();
    let mut removed = Vec::new();
    let files_total = planned.len() as u64;

    for (index, (input, destination)) in planned.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let destination_text = destination.to_string_lossy().into_owned();
        if same_path(input, &destination_text) {
            outputs.push(destination_text);
            continue;
        }
        let source_metadata = tokio::fs::metadata(input).await.map_err(|error| {
            ProcessError::Failed(format!("reading metadata for {input}: {error}"))
        })?;
        let source_size = source_metadata.len();
        let file_name = destination
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_owned());
        let temp = destination.with_file_name(format!(".{file_name}.tmp-{}", Uuid::now_v7()));
        let copied = match copy_file_cancellable(
            Path::new(input),
            &temp,
            context,
            bytes_before,
            total_bytes,
            index as u64,
            files_total,
        )
        .await
        {
            Ok(copied) => copied,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp).await;
                return Err(error);
            }
        };
        if config.verify_integrity && copied != source_size {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(ProcessError::Failed(format!(
                "copied size {copied} does not match source size {source_size} for {input}"
            )));
        }
        if let Err(error) = publish_file(&temp, destination, config.overwrite).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(error);
        }
        bytes_before = bytes_before.saturating_add(copied);
        produced.push(destination_text.clone());
        outputs.push(destination_text);
        if config.operation == CopyMoveOperation::Move {
            tokio::fs::remove_file(input).await.map_err(|error| {
                ProcessError::Failed(format!(
                    "removing moved source {input} after copy to {}: {error}",
                    destination.display()
                ))
            })?;
            removed.push(input.clone());
        }
        context.info(format!(
            "{} {} -> {}",
            match config.operation {
                CopyMoveOperation::Copy => "Copied",
                CopyMoveOperation::Move => "Moved",
            },
            input,
            destination.display()
        ));
        context.report_progress(StepProgress {
            percent: Some(if total_bytes == 0 {
                100.0
            } else {
                ((bytes_before as f64 / total_bytes as f64) * 100.0).min(100.0) as f32
            }),
            bytes_done: Some(bytes_before),
            bytes_total: Some(total_bytes),
            files_done: Some((index + 1) as u64),
            files_total: Some(files_total),
            message: None,
        });
    }

    let transferred = produced.len();
    Ok(ProcessOutcome {
        outputs,
        produced,
        removed,
        skipped,
        input_size_bytes: Some(total_bytes),
        output_size_bytes: Some(bytes_before),
        metadata: Some(serde_json::json!({
            "operation": match config.operation {
                CopyMoveOperation::Copy => "copy",
                CopyMoveOperation::Move => "move",
            },
            "destination": destination_dir.to_string_lossy(),
            "transferred": transferred,
        })),
    })
}

/// Expand and build the `.strm` link content for one media file.
pub(crate) fn build_strm_link(
    content_template: &str,
    metadata: &TaskMetadata,
    reference: DateTime<Utc>,
    input: &str,
) -> String {
    let expanded_time = expand_time_tokens(content_template, reference);
    let url_encode = is_http_link(content_template);
    let streamer_id = metadata.streamer_id.as_deref().unwrap_or("");
    let streamer_fallback = if streamer_id.is_empty() {
        "_"
    } else {
        streamer_id
    };
    let streamer = sanitize_filename_component(
        metadata
            .streamer_name
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(streamer_fallback),
    );
    let title = metadata
        .session_title
        .as_deref()
        .map(sanitize_filename_component)
        .unwrap_or_default();
    let platform = metadata.platform.as_deref().unwrap_or("").to_owned();
    let session_id = metadata.session_id.as_deref().unwrap_or("").to_owned();
    let (filename, stem, extension) = super::paths::path_parts(Path::new(input));
    fill_tokens(&expanded_time, |name| {
        let value: &str = match name {
            "streamer" => streamer.as_str(),
            "title" => title.as_str(),
            "platform" => platform.as_str(),
            "streamer_id" => streamer_id,
            "session_id" => session_id.as_str(),
            "filename" => filename.as_str(),
            "stem" => stem.as_str(),
            "ext" => extension.as_str(),
            _ => return None,
        };
        if url_encode {
            Some(Cow::Owned(percent_encode_value(value)))
        } else {
            Some(Cow::Borrowed(value))
        }
    })
}

fn stem_key(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .map(|value| value.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn strm_output_path(destination_dir: &Path, path: &str, linked_same_stem: usize) -> PathBuf {
    let source = Path::new(path);
    let file_name = source
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_default();
    if linked_same_stem > 1 {
        destination_dir.join(format!("{file_name}.strm"))
    } else {
        let stem = source
            .file_stem()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "link".to_owned());
        destination_dir.join(format!("{stem}.strm"))
    }
}

const COMPANION_KINDS: &[FileKind] = &[FileKind::Image, FileKind::Chat, FileKind::Subtitle];

/// Execute a `.strm` generation step.
pub(crate) async fn process_strm(
    config: &StrmConfig,
    inputs: Vec<String>,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
    context: &ProcessContext,
) -> Result<ProcessOutcome, ProcessError> {
    let destination_template = non_empty_trimmed(config.destination.as_deref())
        .ok_or_else(|| ProcessError::InvalidConfig("strm destination is required".into()))?;
    let content_template = non_empty_trimmed(config.content.as_deref())
        .ok_or_else(|| ProcessError::InvalidConfig("strm content is required".into()))?;
    let reference = metadata.reference_time(config.time_anchor, job_created);
    let destination_dir = PathBuf::from(expand_path_placeholders(
        destination_template,
        metadata,
        reference,
    ));

    let mut video_counts: HashMap<String, usize> = HashMap::new();
    let mut audio_counts: HashMap<String, usize> = HashMap::new();
    for path in &inputs {
        match FileKind::of_path(path) {
            FileKind::Video => *video_counts.entry(stem_key(path)).or_default() += 1,
            FileKind::Audio => *audio_counts.entry(stem_key(path)).or_default() += 1,
            _ => {}
        }
    }

    let mut skipped: Vec<SkippedFile> = Vec::new();
    let mut links: Vec<(&String, PathBuf, String)> = Vec::new();
    let mut companions: Vec<(&String, PathBuf)> = Vec::new();
    for path in &inputs {
        let kind = FileKind::of_path(path);
        let is_companion = config.copy_companions && COMPANION_KINDS.contains(&kind);
        if !matches!(kind, FileKind::Video | FileKind::Audio) && !is_companion {
            skipped.push(SkippedFile::new(path.clone(), "wrong_kind", true));
            continue;
        }
        if is_companion && !matches!(kind, FileKind::Video | FileKind::Audio) {
            let file_name = Path::new(path)
                .file_name()
                .map(|value| value.to_string_lossy().into_owned())
                .unwrap_or_default();
            if file_name.is_empty() {
                return Err(ProcessError::InvalidConfig(format!(
                    "input has no file name: {path}"
                )));
            }
            companions.push((path, destination_dir.join(file_name)));
            continue;
        }
        let key = stem_key(path);
        let videos = video_counts.get(&key).copied().unwrap_or(0);
        let audios = audio_counts.get(&key).copied().unwrap_or(0);
        if kind == FileKind::Audio && videos > 0 {
            skipped.push(SkippedFile::new(path.clone(), "same_name_video", true));
            continue;
        }
        let linked = if videos > 0 { videos } else { audios };
        let strm_path = strm_output_path(&destination_dir, path, linked);
        let link = build_strm_link(content_template, metadata, reference, path);
        if link.trim().is_empty() {
            return Err(ProcessError::Failed(format!(
                "strm link content expanded to nothing for {path}"
            )));
        }
        links.push((path, strm_path, link));
    }

    let mut planned_paths: HashSet<String> = HashSet::new();
    for (_, path, _) in &links {
        let text = path.to_string_lossy().into_owned();
        if !planned_paths.insert(text.clone()) {
            return Err(ProcessError::NonRetryable(format!(
                "multiple inputs would write the same strm file: {text}"
            )));
        }
    }
    for (_, path) in &companions {
        let text = path.to_string_lossy().into_owned();
        if !planned_paths.insert(text.clone()) {
            return Err(ProcessError::NonRetryable(format!(
                "multiple inputs would write the same companion file: {text}"
            )));
        }
    }

    if !links.is_empty() || !companions.is_empty() {
        tokio::fs::create_dir_all(&destination_dir)
            .await
            .map_err(|error| {
                ProcessError::Failed(format!(
                    "creating strm destination {}: {error}",
                    destination_dir.display()
                ))
            })?;
    }

    let mut produced = Vec::new();
    for (_, strm_path, link) in &links {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let file_name = strm_path
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "link.strm".to_owned());
        let temp = strm_path.with_file_name(format!(".{file_name}.tmp-{}", Uuid::now_v7()));
        if let Err(error) = tokio::fs::write(&temp, link.as_bytes()).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(ProcessError::Failed(format!(
                "writing strm file {}: {error}",
                strm_path.display()
            )));
        }
        if let Err(error) = publish_file(&temp, strm_path, true).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(error);
        }
        context.info(format!("Wrote strm link {}", strm_path.display()));
        produced.push(strm_path.to_string_lossy().into_owned());
    }

    for (source_path, destination) in &companions {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let source = Path::new(source_path);
        if source == destination.as_path() {
            continue;
        }
        let metadata = tokio::fs::metadata(source).await.map_err(|error| {
            ProcessError::Failed(format!("reading companion {source_path}: {error}"))
        })?;
        if metadata.len() == 0 {
            context.warn(format!("Not copying empty companion file {source_path}"));
            continue;
        }
        let file_name = destination
            .file_name()
            .map(|value| value.to_string_lossy().into_owned())
            .unwrap_or_else(|| "companion".to_owned());
        let temp = destination.with_file_name(format!(".{file_name}.tmp-{}", Uuid::now_v7()));
        if let Err(error) = tokio::fs::copy(source, &temp).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(ProcessError::Failed(format!(
                "copying companion {source_path}: {error}"
            )));
        }
        if let Err(error) = publish_file(&temp, destination, true).await {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err(error);
        }
        context.info(format!(
            "Copied companion {} -> {}",
            source_path,
            destination.display()
        ));
        produced.push(destination.to_string_lossy().into_owned());
    }

    let outputs = deduplicate_paths(inputs);
    let written = produced.len();
    Ok(ProcessOutcome {
        outputs,
        produced,
        removed: Vec::new(),
        skipped,
        input_size_bytes: None,
        output_size_bytes: None,
        metadata: Some(serde_json::json!({
            "destination": destination_dir.to_string_lossy(),
            "written": written,
        })),
    })
}

fn is_locked_error(error: &std::io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(32) | Some(33) | Some(16) | Some(26)
    ) || {
        let message = error.to_string().to_lowercase();
        message.contains("being used") || message.contains("locked") || message.contains("busy")
    }
}

fn retry_delay_ms(base_ms: u64, attempt: u32) -> u64 {
    let shift = attempt.min(20);
    base_ms.saturating_mul(1_u64 << shift)
}

/// Execute a delete step.
pub(crate) async fn process_delete(
    config: &DeleteConfig,
    inputs: Vec<String>,
    metadata: &TaskMetadata,
    context: &ProcessContext,
) -> Result<ProcessOutcome, ProcessError> {
    if inputs.is_empty() {
        return Err(ProcessError::MissingInput(
            "delete requires at least one input".into(),
        ));
    }
    let kept: HashSet<&str> = if config.include_paired_outputs {
        HashSet::new()
    } else {
        metadata.paired_outputs.iter().map(String::as_str).collect()
    };
    let mut skipped = Vec::new();
    let mut removed = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    let mut deleted_bytes = 0_u64;

    for input in &inputs {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        if kept.contains(input.as_str()) {
            skipped.push(SkippedFile::new(input.clone(), "kept_paired_output", false));
            continue;
        }
        let path = Path::new(input);
        let exists = match tokio::fs::try_exists(path).await {
            Ok(exists) => exists,
            Err(error) => {
                failures.push(format!("{input}: {error}"));
                continue;
            }
        };
        if !exists {
            skipped.push(SkippedFile::new(input.clone(), "file_not_found", false));
            continue;
        }
        if let Ok(metadata) = tokio::fs::metadata(path).await {
            deleted_bytes = deleted_bytes.saturating_add(metadata.len());
        }
        let mut last_error = None;
        for attempt in 0..=config.max_retries {
            match tokio::fs::remove_file(path).await {
                Ok(()) => {
                    last_error = None;
                    removed.push(input.clone());
                    context.info(format!("Deleted {input}"));
                    break;
                }
                Err(error) if is_locked_error(&error) && attempt < config.max_retries => {
                    let delay = retry_delay_ms(config.retry_delay_ms, attempt);
                    context.warn(format!(
                        "File is locked, retrying in {delay}ms (attempt {}/{}): {input}",
                        attempt + 1,
                        config.max_retries
                    ));
                    let sleep = tokio::time::sleep(Duration::from_millis(delay));
                    tokio::pin!(sleep);
                    tokio::select! {
                        _ = context.cancellation().cancelled() => {
                            return Err(ProcessError::Cancelled);
                        }
                        _ = &mut sleep => {}
                    }
                    last_error = Some(error);
                }
                Err(error) => {
                    last_error = Some(error);
                    break;
                }
            }
        }
        if let Some(error) = last_error {
            failures.push(format!("{input}: {error}"));
        }
    }

    if !failures.is_empty() {
        let examples: Vec<&str> = failures.iter().take(5).map(String::as_str).collect();
        return Err(ProcessError::Failed(format!(
            "failed to delete {} of {} files: {}",
            failures.len(),
            inputs.len(),
            examples.join("; ")
        )));
    }
    Ok(ProcessOutcome {
        outputs: Vec::new(),
        produced: Vec::new(),
        removed,
        skipped,
        input_size_bytes: Some(deleted_bytes),
        output_size_bytes: Some(0),
        metadata: Some(serde_json::json!({
            "deleted": inputs.len(),
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> TaskMetadata {
        TaskMetadata {
            streamer_id: Some("room-1".into()),
            streamer_name: Some("主播 A".into()),
            session_id: Some("session-1".into()),
            session_title: Some("标题 #1".into()),
            platform: Some("douyin".into()),
            ..TaskMetadata::default()
        }
    }

    fn fixed_time() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-02-03T04:05:06Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn strm_link_encodes_values_only_for_http_links() {
        let content = "https://media.example.com/{streamer}/%Y-%m-%d/{filename}";
        let link = build_strm_link(content, &metadata(), fixed_time(), "/rec/part 1.mp4");
        assert_eq!(
            link,
            "https://media.example.com/%E4%B8%BB%E6%92%AD%20A/2026-02-03/part%201.mp4"
        );
        let path_content = "/mnt/media/{streamer}/{stem}.{ext}";
        let link = build_strm_link(path_content, &metadata(), fixed_time(), "/rec/part 1.mp4");
        assert_eq!(link, "/mnt/media/主播 A/part 1.mp4");
    }

    #[test]
    fn strm_output_uses_extension_when_names_collide() {
        let dir = Path::new("/media");
        assert_eq!(
            strm_output_path(dir, "/rec/part.flv", 1),
            PathBuf::from("/media/part.strm")
        );
        assert_eq!(
            strm_output_path(dir, "/rec/part.flv", 2),
            PathBuf::from("/media/part.flv.strm")
        );
    }

    #[test]
    fn locked_errors_are_classified_and_backoff_grows() {
        assert!(is_locked_error(&std::io::Error::from_raw_os_error(16)));
        assert!(is_locked_error(&std::io::Error::other("file is busy")));
        assert!(!is_locked_error(&std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "missing"
        )));
        assert_eq!(retry_delay_ms(100, 0), 100);
        assert_eq!(retry_delay_ms(100, 2), 400);
        assert_eq!(retry_delay_ms(u64::MAX, 10), u64::MAX);
    }

    #[test]
    fn same_path_compares_exact_strings() {
        assert!(same_path("/a/b", "/a/b"));
        assert!(!same_path("/a/b", "/a/c"));
    }
}
