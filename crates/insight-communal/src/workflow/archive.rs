//! ZIP and tar.gz archive creation in Rust.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use chrono::{DateTime, Utc};
use flate2::Compression;
use flate2::write::GzEncoder;
use tar::Builder as TarBuilder;
use uuid::Uuid;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use insight_application::workflow::{ProcessContext, ProcessError, ProcessOutcome};
use insight_domain::workflow::{
    ArchiveConfig, ArchiveFormat, SkippedFile, StepProgress, TaskMetadata, TimeAnchor,
};

use super::paths::{expand_path_placeholders_for_file, sibling_output, sibling_with_file_stem};

const CHUNK_SIZE: usize = 64 * 1024;
const REPORT_BYTE_STEP: u64 = 1024 * 1024;

/// Entry name stored in the archive for `input_path`.
pub(crate) fn archive_entry_name(
    input_path: &str,
    preserve_paths: bool,
) -> Result<String, ProcessError> {
    let path = Path::new(input_path);
    if !preserve_paths {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                ProcessError::InvalidConfig(format!(
                    "invalid input filename for archive: {input_path}"
                ))
            })?;
        return Ok(name.to_owned());
    }
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::Prefix(_)
            | std::path::Component::RootDir
            | std::path::Component::CurDir
            | std::path::Component::ParentDir => {}
            std::path::Component::Normal(part) => {
                parts.push(part.to_string_lossy().into_owned());
            }
        }
    }
    if parts.is_empty() {
        return Err(ProcessError::InvalidConfig(format!(
            "invalid input path for archive entry: {input_path}"
        )));
    }
    Ok(parts.join("/"))
}

/// Determine the archive output path.
pub(crate) fn archive_output_path(
    config: &ArchiveConfig,
    inputs: &[String],
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
) -> Result<String, ProcessError> {
    let extension = config.format.extension();
    let first = inputs
        .first()
        .ok_or_else(|| ProcessError::MissingInput("archive requires at least one input".into()))?;
    if let Some(template) = config
        .output_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let reference = metadata.reference_time(TimeAnchor::SessionStart, job_created);
        let expanded = expand_path_placeholders_for_file(template, metadata, reference, first);
        if inputs.iter().any(|input| input == &expanded) {
            return Err(ProcessError::InvalidConfig(
                "archive output_path must differ from every input".into(),
            ));
        }
        return Ok(expanded);
    }
    let candidate = if inputs.len() == 1 {
        if insight_domain::workflow::FileKind::of_path(first)
            == insight_domain::workflow::FileKind::Video
        {
            sibling_output(first, "", extension)
        } else {
            sibling_with_file_stem(first, "", extension)
        }
    } else {
        sibling_output(first, "_archive", extension)
    };
    if inputs.iter().any(|input| input == &candidate) {
        return Err(ProcessError::InvalidConfig(
            "derived archive path collides with an input path".into(),
        ));
    }
    Ok(candidate)
}

fn validate_unique_entries(entries: &[(String, String)]) -> Result<(), ProcessError> {
    let mut seen = std::collections::HashSet::new();
    for (name, path) in entries {
        if !seen.insert(name.as_str()) {
            return Err(ProcessError::NonRetryable(format!(
                "multiple inputs map to archive entry `{name}` (for example {path}); \
                 enable preserve_paths or rename one of them"
            )));
        }
    }
    Ok(())
}

struct CancelReader<R> {
    inner: R,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl<R: Read> Read for CancelReader<R> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.cancelled.load(std::sync::atomic::Ordering::Acquire) {
            return Err(std::io::Error::other("archive cancelled"));
        }
        self.inner.read(buffer)
    }
}

fn report_archive_progress(
    context: &ProcessContext,
    started: Instant,
    bytes_done: u64,
    bytes_total: u64,
    files_done: u64,
    files_total: u64,
) {
    let _ = started.elapsed();
    let percent = if bytes_total == 0 {
        Some(100.0)
    } else {
        Some(((bytes_done as f64 / bytes_total as f64) * 100.0).min(100.0) as f32)
    };
    context.report_progress(StepProgress {
        percent,
        bytes_done: Some(bytes_done),
        bytes_total: Some(bytes_total),
        files_done: Some(files_done),
        files_total: Some(files_total),
        message: None,
    });
}

fn create_zip(
    entries: &[(String, String)],
    output: &Path,
    config: &ArchiveConfig,
    context: &ProcessContext,
    bytes_total: u64,
    started: Instant,
) -> Result<(), ProcessError> {
    let file = File::create(output)
        .map_err(|error| ProcessError::Failed(format!("creating ZIP archive: {error}")))?;
    let mut zip = ZipWriter::new(BufWriter::new(file));
    let base = SimpleFileOptions::default().large_file(true);
    let options = if config.compression_level == 0 {
        base.compression_method(zip::CompressionMethod::Stored)
    } else {
        base.compression_method(zip::CompressionMethod::Deflated)
            .compression_level(Some(i64::from(config.compression_level)))
    };
    let mut bytes_done = 0_u64;
    let mut buffer = [0_u8; CHUNK_SIZE];
    let mut last_report = 0_u64;
    for (index, (entry_name, input_path)) in entries.iter().enumerate() {
        if context.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        let mut input = File::open(input_path).map_err(|error| {
            ProcessError::Failed(format!("opening archive input {input_path}: {error}"))
        })?;
        zip.start_file(entry_name.as_str(), options)
            .map_err(|error| ProcessError::Failed(format!("starting ZIP entry: {error}")))?;
        loop {
            if context.is_cancelled() {
                return Err(ProcessError::Cancelled);
            }
            let read = input
                .read(&mut buffer)
                .map_err(|error| ProcessError::Failed(format!("reading {input_path}: {error}")))?;
            if read == 0 {
                break;
            }
            zip.write_all(&buffer[..read]).map_err(|error| {
                ProcessError::Failed(format!("writing ZIP entry {entry_name}: {error}"))
            })?;
            bytes_done = bytes_done.saturating_add(read as u64);
            if bytes_done.saturating_sub(last_report) >= REPORT_BYTE_STEP {
                last_report = bytes_done;
                report_archive_progress(
                    context,
                    started,
                    bytes_done,
                    bytes_total,
                    index as u64,
                    entries.len() as u64,
                );
            }
        }
        report_archive_progress(
            context,
            started,
            bytes_done,
            bytes_total,
            (index + 1) as u64,
            entries.len() as u64,
        );
    }
    let mut writer = zip
        .finish()
        .map_err(|error| ProcessError::Failed(format!("finalizing ZIP archive: {error}")))?;
    writer
        .flush()
        .map_err(|error| ProcessError::Failed(format!("flushing ZIP archive: {error}")))?;
    Ok(())
}

fn create_tar_gz(
    entries: &[(String, String)],
    output: &Path,
    config: &ArchiveConfig,
    context: &ProcessContext,
    bytes_total: u64,
    started: Instant,
) -> Result<(), ProcessError> {
    let file = File::create(output)
        .map_err(|error| ProcessError::Failed(format!("creating tar.gz archive: {error}")))?;
    let compression = match config.compression_level {
        0 => Compression::none(),
        1 => Compression::fast(),
        9 => Compression::best(),
        level => Compression::new(u32::from(level)),
    };
    let encoder = GzEncoder::new(file, compression);
    let mut tar = TarBuilder::new(encoder);
    let cancelled = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut bytes_done = 0_u64;
    let mut last_report = 0_u64;
    for (index, (entry_name, input_path)) in entries.iter().enumerate() {
        if context.is_cancelled() {
            cancelled.store(true, std::sync::atomic::Ordering::Release);
            return Err(ProcessError::Cancelled);
        }
        let file = File::open(input_path).map_err(|error| {
            ProcessError::Failed(format!("opening archive input {input_path}: {error}"))
        })?;
        let metadata = file.metadata().map_err(|error| {
            ProcessError::Failed(format!("reading metadata for {input_path}: {error}"))
        })?;
        let file_size = metadata.len();
        let mut header = tar::Header::new_gnu();
        header.set_size(file_size);
        header.set_mode(0o644);
        if let Ok(modified) = metadata.modified()
            && let Ok(duration) = modified.duration_since(std::time::UNIX_EPOCH)
        {
            header.set_mtime(duration.as_secs());
        }
        header.set_cksum();
        let mut reader = CancelReader {
            inner: BufReader::new(file),
            cancelled: std::sync::Arc::clone(&cancelled),
        };
        tar.append_data(&mut header, Path::new(entry_name), &mut reader)
            .map_err(|error| {
                if context.is_cancelled() {
                    ProcessError::Cancelled
                } else {
                    ProcessError::Failed(format!("adding {input_path} to tar.gz archive: {error}"))
                }
            })?;
        bytes_done = bytes_done.saturating_add(file_size);
        if bytes_done.saturating_sub(last_report) >= REPORT_BYTE_STEP || index + 1 == entries.len()
        {
            last_report = bytes_done;
            report_archive_progress(
                context,
                started,
                bytes_done,
                bytes_total,
                (index + 1) as u64,
                entries.len() as u64,
            );
        }
    }
    let encoder = tar
        .into_inner()
        .map_err(|error| ProcessError::Failed(format!("finalizing tar archive: {error}")))?;
    encoder
        .finish()
        .map_err(|error| ProcessError::Failed(format!("finalizing gzip stream: {error}")))?;
    Ok(())
}

/// Create an archive for `inputs` at the configured output path.
pub(crate) async fn create_archive(
    config: ArchiveConfig,
    inputs: Vec<String>,
    metadata: &TaskMetadata,
    job_created: DateTime<Utc>,
    context: &ProcessContext,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    if inputs.is_empty() {
        return Err(ProcessError::MissingInput(
            "archive requires at least one input".into(),
        ));
    }
    let output = archive_output_path(&config, &inputs, metadata, job_created)?;
    if let Some(parent) = Path::new(&output).parent()
        && !parent.as_os_str().is_empty()
    {
        tokio::fs::create_dir_all(parent).await.map_err(|error| {
            ProcessError::Failed(format!("creating archive directory: {error}"))
        })?;
    }
    if !config.overwrite
        && tokio::fs::try_exists(&output)
            .await
            .map_err(|error| ProcessError::Failed(format!("checking archive output: {error}")))?
    {
        return Err(ProcessError::NonRetryable(format!(
            "archive already exists and overwrite is disabled: {output}"
        )));
    }
    let mut entries = Vec::with_capacity(inputs.len());
    let mut bytes_total = 0_u64;
    for input in &inputs {
        let entry_name = archive_entry_name(input, config.preserve_paths)?;
        let metadata = tokio::fs::metadata(input).await.map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                ProcessError::MissingInput(input.clone())
            } else {
                ProcessError::Failed(format!("reading metadata for {input}: {error}"))
            }
        })?;
        if !metadata.is_file() {
            return Err(ProcessError::InvalidConfig(format!(
                "archive input is not a file: {input}"
            )));
        }
        bytes_total = bytes_total.saturating_add(metadata.len());
        entries.push((entry_name, input.clone()));
    }
    validate_unique_entries(&entries)?;

    let output_path = PathBuf::from(&output);
    let file_name = output_path
        .file_name()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|| "archive".to_owned());
    let temp_path = output_path.with_file_name(format!(".{file_name}.tmp-{}", Uuid::now_v7()));
    let context_for_blocking = context.clone();
    let temp_for_blocking = temp_path.clone();
    let config_for_blocking = config.clone();
    let started = Instant::now();
    let outcome = tokio::task::spawn_blocking(move || {
        if context_for_blocking.is_cancelled() {
            return Err(ProcessError::Cancelled);
        }
        match config_for_blocking.format {
            ArchiveFormat::Zip => create_zip(
                &entries,
                &temp_for_blocking,
                &config_for_blocking,
                &context_for_blocking,
                bytes_total,
                started,
            ),
            ArchiveFormat::TarGz => create_tar_gz(
                &entries,
                &temp_for_blocking,
                &config_for_blocking,
                &context_for_blocking,
                bytes_total,
                started,
            ),
        }
    })
    .await
    .map_err(|error| ProcessError::Failed(format!("archive task failed: {error}")))?;

    if let Err(error) = outcome {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(error);
    }
    if config.overwrite {
        if let Err(error) = tokio::fs::rename(&temp_path, &output).await {
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(ProcessError::Failed(format!(
                "publishing archive {output}: {error}"
            )));
        }
    } else if tokio::fs::try_exists(&output).await.unwrap_or(false) {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(ProcessError::NonRetryable(format!(
            "archive already exists and overwrite is disabled: {output}"
        )));
    } else if let Err(error) = tokio::fs::rename(&temp_path, &output).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(ProcessError::Failed(format!(
            "publishing archive {output}: {error}"
        )));
    }
    let output_size = tokio::fs::metadata(&output)
        .await
        .map(|metadata| metadata.len())
        .ok();
    context.report_progress(StepProgress {
        percent: Some(100.0),
        bytes_done: Some(bytes_total),
        bytes_total: Some(bytes_total),
        files_done: Some(inputs.len() as u64),
        files_total: Some(inputs.len() as u64),
        message: None,
    });
    context.info(format!(
        "Created {:?} archive with {} files -> {output}",
        config.format,
        inputs.len()
    ));
    Ok(ProcessOutcome {
        outputs: vec![output.clone()],
        produced: vec![output],
        removed: Vec::new(),
        skipped: Vec::<SkippedFile>::new(),
        input_size_bytes: Some(bytes_total),
        output_size_bytes: output_size,
        metadata: Some(serde_json::json!({
            "format": config.format,
            "compression_level": config.compression_level,
            "input_count": inputs.len(),
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metadata() -> TaskMetadata {
        TaskMetadata {
            streamer_name: Some("Streamer".into()),
            ..TaskMetadata::default()
        }
    }

    fn created() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-01-16T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn archive_entry_names_are_flat_or_preserve_paths() {
        assert_eq!(
            archive_entry_name("/rec/a/part.mp4", false).unwrap(),
            "part.mp4"
        );
        assert_eq!(
            archive_entry_name("/rec/a/part.mp4", true).unwrap(),
            "rec/a/part.mp4"
        );
        assert!(archive_entry_name("/", false).is_err());
    }

    #[test]
    fn archive_output_path_derives_names() {
        let config = ArchiveConfig::default();
        assert_eq!(
            archive_output_path(&config, &["/rec/part.flv".into()], &metadata(), created())
                .unwrap(),
            "/rec/part.zip"
        );
        assert_eq!(
            archive_output_path(&config, &["/rec/part.xml".into()], &metadata(), created())
                .unwrap(),
            "/rec/part.xml.zip"
        );
        assert_eq!(
            archive_output_path(
                &config,
                &["/rec/a.flv".into(), "/rec/b.flv".into()],
                &metadata(),
                created()
            )
            .unwrap(),
            "/rec/a_archive.zip"
        );
        let tar = ArchiveConfig {
            format: ArchiveFormat::TarGz,
            output_path: Some("/archive/{streamer}/%Y%m%d.tar.gz".into()),
            ..ArchiveConfig::default()
        };
        assert_eq!(
            archive_output_path(&tar, &["/rec/a.flv".into()], &metadata(), created()).unwrap(),
            "/archive/Streamer/20260116.tar.gz"
        );
    }

    #[test]
    fn duplicate_archive_entries_are_rejected() {
        let entries = vec![
            ("part.mp4".to_owned(), "/a/part.mp4".to_owned()),
            ("part.mp4".to_owned(), "/b/part.mp4".to_owned()),
        ];
        assert!(validate_unique_entries(&entries).is_err());
        let entries = vec![
            ("a/part.mp4".to_owned(), "/a/part.mp4".to_owned()),
            ("b/part.mp4".to_owned(), "/b/part.mp4".to_owned()),
        ];
        assert!(validate_unique_entries(&entries).is_ok());
    }
}
