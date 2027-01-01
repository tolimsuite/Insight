//! Bounded, cancellable subprocess execution with progress parsing and redaction.

use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use insight_application::workflow::{ProcessContext, ProcessError, StepLogLevel};
use insight_domain::workflow::StepProgress;

use super::redact::Redactor;

/// Result of running an external command to completion.
#[derive(Debug, Clone)]
pub(crate) struct CommandOutput {
    pub success: bool,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub stdout_truncated: bool,
    pub stderr_truncated: bool,
}

impl CommandOutput {
    /// Build a concise, redacted error message for a non-zero exit status.
    pub(crate) fn failure_message(&self, program: &str) -> String {
        let code = self
            .exit_code
            .map_or_else(|| "unknown".to_owned(), |code| code.to_string());
        let stderr = truncate_for_error(self.stderr.trim(), 4096);
        if !stderr.is_empty() {
            let suffix = if self.stderr_truncated {
                " [stderr truncated]"
            } else {
                ""
            };
            return format!("{program} exited with code {code}: {stderr}{suffix}");
        }
        let stdout = truncate_for_error(self.stdout.trim(), 2048);
        if !stdout.is_empty() {
            let suffix = if self.stdout_truncated {
                " [stdout truncated]"
            } else {
                ""
            };
            format!("{program} exited with code {code}: {stdout}{suffix}")
        } else {
            format!("{program} exited with code {code}")
        }
    }
}

/// Keep at most `max_bytes` from the tail of `text`, respecting UTF-8 boundaries.
pub(crate) fn truncate_for_error(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    let mut start = text.len() - max_bytes;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    format!("...{}", &text[start..])
}

/// FFmpeg progress context for a single command invocation.
#[derive(Debug, Clone, Default)]
pub(crate) struct FfmpegProgress {
    pub total_duration_secs: Option<f64>,
    pub files_done: u64,
    pub files_total: u64,
}

/// How command output is forwarded to the step log.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StreamLogging {
    pub log_stdout: bool,
    pub stderr_level: StepLogLevel,
    pub line_bytes: usize,
}

impl Default for StreamLogging {
    fn default() -> Self {
        Self {
            log_stdout: false,
            stderr_level: StepLogLevel::Debug,
            line_bytes: 2048,
        }
    }
}

/// Options for [`run_command`].
pub(crate) struct RunOptions<'a> {
    pub context: &'a ProcessContext,
    pub redactor: &'a Redactor,
    pub max_output_bytes: usize,
    pub timeout: Option<Duration>,
    pub progress: Option<FfmpegProgress>,
    pub logging: StreamLogging,
}

struct BoundedText {
    max_bytes: usize,
    text: String,
    truncated: bool,
}

impl BoundedText {
    fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1),
            text: String::new(),
            truncated: false,
        }
    }

    fn push(&mut self, value: &str) {
        if value.len() >= self.max_bytes {
            let mut start = value.len() - self.max_bytes;
            while start < value.len() && !value.is_char_boundary(start) {
                start += 1;
            }
            self.text.clear();
            self.text.push_str(&value[start..]);
            self.truncated = true;
            return;
        }
        self.text.push_str(value);
        if self.text.len() > self.max_bytes {
            let excess = self.text.len() - self.max_bytes;
            let mut cut = excess;
            while cut < self.text.len() && !self.text.is_char_boundary(cut) {
                cut += 1;
            }
            self.text.drain(..cut);
            self.truncated = true;
        }
    }
}

fn truncated_line(line: &str, max_bytes: usize) -> &str {
    if line.len() <= max_bytes {
        return line;
    }
    let mut end = max_bytes;
    while end > 0 && !line.is_char_boundary(end) {
        end -= 1;
    }
    &line[..end]
}

/// Parse an FFmpeg `-progress pipe:1` line into a progress snapshot.
pub(crate) fn parse_progress_line(line: &str, progress: &FfmpegProgress) -> Option<StepProgress> {
    let (key, value) = line.trim().split_once('=')?;
    match key {
        "out_time_us" | "out_time_ms" => {
            let micros = value
                .trim()
                .parse::<i64>()
                .ok()
                .filter(|value| *value >= 0)?;
            let seconds = micros as f64 / 1_000_000.0;
            let percent = progress
                .total_duration_secs
                .filter(|duration| duration.is_finite() && *duration > 0.0)
                .map(|duration| ((seconds / duration) * 100.0).clamp(0.0, 100.0) as f32);
            Some(StepProgress {
                percent,
                bytes_done: None,
                bytes_total: None,
                files_done: Some(progress.files_done),
                files_total: Some(progress.files_total),
                message: Some(format_elapsed(seconds)),
            })
        }
        "progress" if value.trim() == "end" => Some(StepProgress {
            percent: Some(100.0),
            bytes_done: None,
            bytes_total: None,
            files_done: Some(progress.files_done),
            files_total: Some(progress.files_total),
            message: Some("complete".to_owned()),
        }),
        _ => None,
    }
}

fn format_elapsed(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let secs = total % 60;
    format!("{hours:02}:{minutes:02}:{secs:02}")
}

struct ReaderConfig {
    max_output_bytes: usize,
    redactor: Redactor,
    context: ProcessContext,
    logging: StreamLogging,
    progress: Option<FfmpegProgress>,
    is_stdout: bool,
}

async fn read_stream<R: AsyncRead + Unpin>(mut reader: R, config: ReaderConfig) -> (String, bool) {
    let mut output = BoundedText::new(config.max_output_bytes);
    let mut line_bytes = Vec::new();
    let mut chunk = [0_u8; 8192];

    let mut process_line = |raw_line: &[u8]| {
        let line = String::from_utf8_lossy(raw_line);
        let line = line.trim_end_matches(['\r', '\n']);
        if config.is_stdout
            && let Some(progress) = config.progress.as_ref()
            && let Some(update) = parse_progress_line(line, progress)
        {
            config.context.report_progress(update);
        }
        let redacted = config.redactor.scrub(line);
        output.push(&redacted);
        output.push("\n");
        let log_this = if config.is_stdout {
            config.logging.log_stdout
        } else {
            true
        };
        if log_this && !redacted.is_empty() {
            let mut message = truncated_line(&redacted, config.logging.line_bytes).to_owned();
            if redacted.len() > message.len() {
                message.push_str("...");
            }
            let level = if config.is_stdout {
                StepLogLevel::Info
            } else {
                config.logging.stderr_level
            };
            config.context.log(level, message);
        }
    };

    loop {
        match reader.read(&mut chunk).await {
            Ok(0) => break,
            Ok(read) => {
                let data = &chunk[..read];
                let mut start = 0;
                while let Some(offset) = data[start..].iter().position(|byte| *byte == b'\n') {
                    line_bytes.extend_from_slice(&data[start..=start + offset]);
                    process_line(&line_bytes);
                    line_bytes.clear();
                    start += offset + 1;
                }
                if start < data.len() {
                    line_bytes.extend_from_slice(&data[start..]);
                    if line_bytes.len() > 16 * 1024 {
                        process_line(&line_bytes);
                        line_bytes.clear();
                    }
                }
            }
            Err(_) => break,
        }
    }
    if !line_bytes.is_empty() {
        process_line(&line_bytes);
    }
    (output.text, output.truncated)
}

enum WaitOutcome {
    Exited(std::io::Result<std::process::ExitStatus>),
    Cancelled,
    TimedOut,
}

/// Run `program` directly without a shell, capturing bounded redacted output.
pub(crate) async fn run_command(
    program: &str,
    args: &[String],
    envs: &[(String, String)],
    options: RunOptions<'_>,
) -> Result<CommandOutput, ProcessError> {
    if options.context.is_cancelled() {
        return Err(ProcessError::Cancelled);
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .envs(envs.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ProcessError::ToolUnavailable(format!("{program} was not found: {error}"))
        } else {
            ProcessError::Failed(format!("failed to start {program}: {error}"))
        }
    })?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ProcessError::Failed("child stdout pipe was not available".into()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| ProcessError::Failed("child stderr pipe was not available".into()))?;
    let reader_config = |is_stdout: bool| ReaderConfig {
        max_output_bytes: options.max_output_bytes,
        redactor: options.redactor.clone(),
        context: options.context.clone(),
        logging: options.logging,
        progress: options.progress.clone(),
        is_stdout,
    };
    let stdout_task = tokio::spawn(read_stream(stdout, reader_config(true)));
    let stderr_task = tokio::spawn(read_stream(stderr, reader_config(false)));

    let outcome = {
        let wait_future = child.wait();
        tokio::pin!(wait_future);
        let timeout = options.timeout;
        let timeout_future = async {
            match timeout {
                Some(duration) => tokio::time::sleep(duration).await,
                None => std::future::pending::<()>().await,
            }
        };
        tokio::pin!(timeout_future);
        tokio::select! {
            biased;
            _ = options.context.cancellation().cancelled() => WaitOutcome::Cancelled,
            _ = &mut timeout_future => WaitOutcome::TimedOut,
            status = &mut wait_future => WaitOutcome::Exited(status),
        }
    };

    match outcome {
        WaitOutcome::Cancelled => {
            let _ = child.kill().await;
            stdout_task.abort();
            stderr_task.abort();
            Err(ProcessError::Cancelled)
        }
        WaitOutcome::TimedOut => {
            let _ = child.kill().await;
            stdout_task.abort();
            stderr_task.abort();
            Err(ProcessError::TimedOut)
        }
        WaitOutcome::Exited(status) => {
            let status = status
                .map_err(|error| ProcessError::Failed(format!("waiting for {program}: {error}")))?;
            let (stdout_result, stderr_result) = tokio::join!(stdout_task, stderr_task);
            let (stdout, stdout_truncated) = stdout_result
                .map_err(|error| ProcessError::Failed(format!("reading stdout: {error}")))?;
            let (stderr, stderr_truncated) = stderr_result
                .map_err(|error| ProcessError::Failed(format!("reading stderr: {error}")))?;
            Ok(CommandOutput {
                success: status.success(),
                exit_code: status.code(),
                stdout,
                stderr,
                stdout_truncated,
                stderr_truncated,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_lines_map_to_bounded_percent() {
        let progress = FfmpegProgress {
            total_duration_secs: Some(100.0),
            files_done: 1,
            files_total: 3,
        };
        let update = parse_progress_line("out_time_us=25000000", &progress).unwrap();
        assert_eq!(update.percent, Some(25.0));
        assert_eq!(update.files_done, Some(1));
        assert_eq!(update.files_total, Some(3));
        assert_eq!(update.message.as_deref(), Some("00:00:25"));

        let without_total = FfmpegProgress::default();
        let update = parse_progress_line("out_time_ms=5000000", &without_total).unwrap();
        assert_eq!(update.percent, None);

        let end = parse_progress_line("progress=end", &progress).unwrap();
        assert_eq!(end.percent, Some(100.0));
        assert!(parse_progress_line("progress=continue", &progress).is_none());
    }

    #[test]
    fn bounded_text_keeps_tail_and_valid_utf8() {
        let mut text = BoundedText::new(8);
        text.push("abcdef");
        assert!(!text.truncated);
        text.push("ghij");
        assert!(text.truncated);
        assert_eq!(text.text, "cdefghij");

        let mut unicode = BoundedText::new(4);
        unicode.push("你好");
        assert_eq!(unicode.text, "好");
    }

    #[test]
    fn error_text_is_truncated_from_the_front() {
        assert_eq!(truncate_for_error("abcdef", 3), "...def");
        assert_eq!(truncate_for_error("abc", 10), "abc");
    }
}
