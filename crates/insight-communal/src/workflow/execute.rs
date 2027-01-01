//! Shell/program execution step with literal placeholder binding and output scanning.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use insight_application::workflow::{
    ProcessContext, ProcessError, ProcessOutcome, ProcessRequest, StepLogLevel,
};
use insight_domain::workflow::{
    ExecuteConfig, FileKind, SkippedFile, TaskMetadata, TimeAnchor, decode_step_config,
    deduplicate_paths,
};

use super::paths::{
    expand_path_placeholders, expand_time_tokens, fill_tokens, sanitize_filename_component,
};
use super::process::{RunOptions, StreamLogging, run_command};
use super::redact::Redactor;

/// Decode execute configuration from an object or raw command string.
pub(crate) fn parse_execute_config(value: &Value) -> Result<ExecuteConfig, ProcessError> {
    let config = match value {
        Value::Null => {
            return Err(ProcessError::InvalidConfig(
                "execute config is required".into(),
            ));
        }
        Value::String(command) => ExecuteConfig::shell(command.clone()),
        other => decode_step_config::<ExecuteConfig>(other).map_err(|error| {
            ProcessError::InvalidConfig(format!("invalid execute config: {error}"))
        })?,
    };
    config.validate().map_err(ProcessError::InvalidConfig)?;
    Ok(config)
}

fn placeholder_values(
    inputs: &[String],
    metadata: &TaskMetadata,
    manifest: Option<&Value>,
) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    values.insert(
        "input".to_owned(),
        inputs.first().cloned().unwrap_or_default(),
    );
    for (index, input) in inputs.iter().enumerate() {
        values.insert(format!("input{index}"), input.clone());
    }
    values.insert(
        "inputs_json".to_owned(),
        serde_json::to_string(inputs).unwrap_or_else(|_| "[]".to_owned()),
    );
    values.insert("output".to_owned(), String::new());
    values.insert("outputs_json".to_owned(), "[]".to_owned());
    values.insert(
        "manifest_json".to_owned(),
        manifest
            .and_then(|value| serde_json::to_string(value).ok())
            .unwrap_or_else(|| "null".to_owned()),
    );
    let streamer_id = metadata.streamer_id.as_deref().unwrap_or("");
    let streamer_fallback = if streamer_id.is_empty() {
        "_"
    } else {
        streamer_id
    };
    values.insert(
        "streamer".to_owned(),
        sanitize_filename_component(
            metadata
                .streamer_name
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(streamer_fallback),
        ),
    );
    values.insert(
        "title".to_owned(),
        metadata
            .session_title
            .as_deref()
            .map(sanitize_filename_component)
            .unwrap_or_default(),
    );
    values.insert(
        "platform".to_owned(),
        metadata.platform.clone().unwrap_or_default(),
    );
    values.insert("streamer_id".to_owned(), streamer_id.to_owned());
    values.insert(
        "session_id".to_owned(),
        metadata.session_id.clone().unwrap_or_default(),
    );
    values
}

fn placeholder_env_name(name: &str) -> Option<String> {
    match name {
        "input" => Some("INSIGHT_INPUT".to_owned()),
        "inputs_json" => Some("INSIGHT_INPUTS_JSON".to_owned()),
        "output" => Some("INSIGHT_OUTPUT".to_owned()),
        "outputs_json" => Some("INSIGHT_OUTPUTS_JSON".to_owned()),
        "manifest_json" => Some("INSIGHT_MANIFEST_JSON".to_owned()),
        "streamer" => Some("INSIGHT_STREAMER".to_owned()),
        "title" => Some("INSIGHT_TITLE".to_owned()),
        "platform" => Some("INSIGHT_PLATFORM".to_owned()),
        "streamer_id" => Some("INSIGHT_STREAMER_ID".to_owned()),
        "session_id" => Some("INSIGHT_SESSION_ID".to_owned()),
        other => other
            .strip_prefix("input")
            .filter(|index| !index.is_empty() && index.chars().all(|c| c.is_ascii_digit()))
            .map(|index| format!("INSIGHT_INPUT{index}")),
    }
}

fn substitute_literal(
    template: &str,
    values: &BTreeMap<String, String>,
) -> Result<String, ProcessError> {
    let expanded = fill_tokens(template, |name| {
        values.get(name).map(|value| value.as_str().into())
    });
    if expanded.contains('\0') {
        return Err(ProcessError::InvalidConfig(
            "execute arguments must not contain NUL bytes".into(),
        ));
    }
    Ok(expanded)
}

fn substitute_shell(
    template: &str,
    values: &BTreeMap<String, String>,
) -> Result<(String, Vec<(String, String)>), ProcessError> {
    let mut envs = Vec::new();
    let mut env_names: BTreeMap<String, String> = BTreeMap::new();
    for (name, value) in values {
        if value.contains('\0') {
            return Err(ProcessError::InvalidConfig(
                "execute placeholder values must not contain NUL bytes".into(),
            ));
        }
        if let Some(env_name) = placeholder_env_name(name) {
            env_names.insert(name.clone(), env_name.clone());
            envs.push((env_name, value.clone()));
        }
    }
    let command = fill_tokens(template, |name| {
        let env_name = env_names.get(name)?;
        #[cfg(windows)]
        let reference = format!("\"!{env_name}!\"");
        #[cfg(not(windows))]
        let reference = format!("\"${{{env_name}}}\"");
        Some(reference.into())
    });
    Ok((command, envs))
}

/// Command ready for execution without shell interpolation for program mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PreparedExecute {
    pub program: String,
    pub args: Vec<String>,
    pub envs: Vec<(String, String)>,
    pub accepted_inputs: Vec<String>,
    pub passthrough_inputs: Vec<String>,
    pub skipped: Vec<SkippedFile>,
    pub uses_shell: bool,
}

fn prepare_execute(
    config: &ExecuteConfig,
    request: &ProcessRequest,
    shell_path: Option<&str>,
) -> Result<Option<PreparedExecute>, ProcessError> {
    let accepted_kinds = config.input_kinds.as_deref().unwrap_or_default();
    let mut accepted_inputs = Vec::new();
    let mut passthrough_inputs = Vec::new();
    let mut skipped = Vec::new();
    for input in &request.inputs {
        if accepted_kinds.is_empty() || accepted_kinds.contains(&FileKind::of_path(input)) {
            accepted_inputs.push(input.clone());
        } else {
            passthrough_inputs.push(input.clone());
            skipped.push(SkippedFile::new(input.clone(), "wrong_kind", true));
        }
    }
    if !accepted_kinds.is_empty() && accepted_inputs.is_empty() {
        return Ok(None);
    }

    let reference = request
        .metadata
        .reference_time(TimeAnchor::SessionStart, request.created_at);
    let values = placeholder_values(
        &accepted_inputs,
        &request.metadata,
        request.metadata.manifest.as_ref(),
    );

    if let Some(program) = config.program.as_deref() {
        let args = config.args.clone().unwrap_or_default();
        let mut expanded_args = Vec::with_capacity(args.len());
        for argument in args {
            let with_time = expand_time_tokens(&argument, reference);
            expanded_args.push(substitute_literal(&with_time, &values)?);
        }
        return Ok(Some(PreparedExecute {
            program: program.to_owned(),
            args: expanded_args,
            envs: Vec::new(),
            accepted_inputs,
            passthrough_inputs,
            skipped,
            uses_shell: false,
        }));
    }

    let command_template = config.command.as_deref().ok_or_else(|| {
        ProcessError::InvalidConfig("execute config requires command or program".into())
    })?;
    let with_time = expand_time_tokens(command_template, reference);
    let (command, envs) = substitute_shell(&with_time, &values)?;
    #[cfg(windows)]
    let (program, args) = match shell_path {
        Some(path) => (path.to_owned(), vec!["-c".to_owned(), command]),
        None => (
            "cmd".to_owned(),
            vec![
                "/D".to_owned(),
                "/V:ON".to_owned(),
                "/S".to_owned(),
                "/C".to_owned(),
                command,
            ],
        ),
    };
    #[cfg(not(windows))]
    let (program, args) = {
        let program = shell_path.unwrap_or("sh").to_owned();
        (program, vec!["-c".to_owned(), command])
    };
    Ok(Some(PreparedExecute {
        program,
        args,
        envs,
        accepted_inputs,
        passthrough_inputs,
        skipped,
        uses_shell: true,
    }))
}

async fn scan_directory(
    dir: &Path,
    extension_filter: Option<&str>,
) -> Result<HashSet<String>, ProcessError> {
    let mut files = HashSet::new();
    let mut entries = match tokio::fs::read_dir(dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(files),
        Err(error) => {
            return Err(ProcessError::Failed(format!(
                "reading scan_output_dir {}: {error}",
                dir.display()
            )));
        }
    };
    while let Some(entry) = entries.next_entry().await.map_err(|error| {
        ProcessError::Failed(format!(
            "reading scan_output_dir {}: {error}",
            dir.display()
        ))
    })? {
        let path = entry.path();
        let file_type = entry.file_type().await.map_err(|error| {
            ProcessError::Failed(format!("inspecting scan_output_dir entry: {error}"))
        })?;
        if !file_type.is_file() {
            continue;
        }
        if let Some(filter) = extension_filter {
            let matches = path
                .extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case(filter));
            if !matches {
                continue;
            }
        }
        files.insert(path.to_string_lossy().into_owned());
    }
    Ok(files)
}

fn normalize_extension_filter(raw: Option<&str>) -> Option<String> {
    raw.map(|value| value.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

/// Execute an `execute` step.
pub(crate) async fn process_execute(
    config: &ExecuteConfig,
    request: &ProcessRequest,
    context: &ProcessContext,
    shell_path: Option<&str>,
    default_timeout_secs: u64,
    max_output_bytes: usize,
    redactor: &Redactor,
) -> Result<ProcessOutcome, ProcessError> {
    config.validate().map_err(ProcessError::InvalidConfig)?;
    let Some(prepared) = prepare_execute(config, request, shell_path)? else {
        context.info("No file of the chosen kinds; not running the command");
        return Ok(ProcessOutcome {
            outputs: deduplicate_paths(
                request
                    .inputs
                    .iter()
                    .filter(|input| {
                        !config
                            .input_kinds
                            .as_deref()
                            .unwrap_or_default()
                            .contains(&FileKind::of_path(input))
                    })
                    .cloned(),
            ),
            produced: Vec::new(),
            removed: Vec::new(),
            skipped: request
                .inputs
                .iter()
                .map(|input| SkippedFile::new(input.clone(), "wrong_kind", true))
                .collect(),
            input_size_bytes: None,
            output_size_bytes: None,
            metadata: Some(serde_json::json!({
                "status": "skipped",
                "reason": "no_matching_files",
            })),
        });
    };

    let scan_output_dir = match config
        .scan_output_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(template) => {
            let reference = request
                .metadata
                .reference_time(TimeAnchor::SessionStart, request.created_at);
            Some((
                Path::new(&expand_path_placeholders(
                    template,
                    &request.metadata,
                    reference,
                ))
                .to_path_buf(),
                normalize_extension_filter(config.scan_extension.as_deref()),
            ))
        }
        None => None,
    };
    let before = match &scan_output_dir {
        Some((dir, filter)) => Some(scan_directory(dir, filter.as_deref()).await?),
        None => None,
    };

    if prepared.uses_shell {
        context.info(format!("Executing shell command via {}", prepared.program));
    } else {
        context.info(format!("Executing program: {}", prepared.program));
    }

    let timeout_secs = match config.timeout_secs {
        Some(0) => {
            return Err(ProcessError::InvalidConfig(
                "execute timeout_secs must be greater than zero".into(),
            ));
        }
        Some(seconds) => seconds,
        None => default_timeout_secs,
    };
    let output = run_command(
        &prepared.program,
        &prepared.args,
        &prepared.envs,
        RunOptions {
            context,
            redactor,
            max_output_bytes,
            timeout: Some(Duration::from_secs(timeout_secs)),
            progress: None,
            logging: StreamLogging {
                log_stdout: true,
                stderr_level: StepLogLevel::Warn,
                line_bytes: 2048,
            },
        },
    )
    .await?;
    if !output.success {
        let message = output.failure_message(&prepared.program);
        context.error(message.clone());
        return Err(ProcessError::Failed(message));
    }

    let mut produced = Vec::new();
    let outputs = if let Some((dir, filter)) = &scan_output_dir {
        let after = scan_directory(dir, filter.as_deref()).await?;
        let before = before.unwrap_or_default();
        let mut new_files: Vec<String> = after
            .into_iter()
            .filter(|path| !before.contains(path))
            .collect();
        new_files.sort();
        produced = new_files.clone();
        let mut outputs = prepared.passthrough_inputs.clone();
        outputs.extend(new_files);
        deduplicate_paths(outputs)
    } else {
        let mut outputs = prepared.passthrough_inputs.clone();
        outputs.extend(prepared.accepted_inputs.clone());
        deduplicate_paths(outputs)
    };

    Ok(ProcessOutcome {
        outputs,
        produced,
        removed: Vec::new(),
        skipped: prepared.skipped,
        input_size_bytes: None,
        output_size_bytes: None,
        metadata: Some(serde_json::json!({
            "status": "completed",
            "mode": if prepared.uses_shell { "shell" } else { "program" },
            "exit_code": output.exit_code,
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use insight_domain::workflow::{ProcessorKind, TriggerStage};
    use uuid::Uuid;

    fn request(inputs: Vec<&str>, config: Value) -> ProcessRequest {
        ProcessRequest {
            task_id: Uuid::now_v7(),
            workflow_id: Uuid::now_v7(),
            stage: TriggerStage::Segment,
            step_id: "exec".into(),
            processor: ProcessorKind::Execute,
            config,
            inputs: inputs.into_iter().map(str::to_owned).collect(),
            metadata: TaskMetadata {
                streamer_name: Some("Streamer One".into()),
                session_title: Some("Title; rm -rf /".into()),
                manifest: Some(serde_json::json!({ "parts": 2 })),
                ..TaskMetadata::default()
            },
            created_at: DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
            room_id: None,
            live_session_id: None,
            recording_segment_id: None,
        }
    }

    fn prepare(config: ExecuteConfig, inputs: Vec<&str>) -> PreparedExecute {
        let request = request(inputs, Value::Null);
        prepare_execute(&config, &request, None).unwrap().unwrap()
    }

    #[test]
    fn program_args_insert_placeholders_literally_without_a_shell() {
        let config = ExecuteConfig {
            program: Some("ffmpeg".into()),
            args: Some(vec![
                "-i".into(),
                "{input}".into(),
                "{inputs_json}".into(),
                "{manifest_json}".into(),
                "{title}".into(),
            ]),
            ..ExecuteConfig::default()
        };
        let prepared = prepare(config, vec!["/rec/a; echo pwned.flv"]);
        assert_eq!(prepared.program, "ffmpeg");
        assert!(!prepared.uses_shell);
        assert_eq!(
            prepared.args,
            [
                "-i",
                "/rec/a; echo pwned.flv",
                "[\"/rec/a; echo pwned.flv\"]",
                "{\"parts\":2}",
                "Title; rm -rf _"
            ]
        );
        assert!(prepared.envs.is_empty());
    }

    #[test]
    fn shell_command_binds_values_through_environment_variables() {
        let config = ExecuteConfig::shell("echo {input} {streamer} %Y > {input}.done".into());
        let prepared = prepare(config, vec!["/rec/a b; rm -rf /.flv"]);
        assert!(prepared.uses_shell);
        let command = &prepared.args[1];
        assert!(!command.contains("rm -rf"));
        assert!(command.contains("\"${INSIGHT_INPUT}\""));
        assert!(command.contains("\"${INSIGHT_STREAMER}\""));
        assert!(command.contains("2026"));
        assert!(
            prepared.envs.iter().any(|(name, value)| {
                name == "INSIGHT_INPUT" && value == "/rec/a b; rm -rf /.flv"
            })
        );
        assert!(
            prepared
                .envs
                .iter()
                .any(|(name, value)| { name == "INSIGHT_STREAMER" && value == "Streamer One" })
        );
    }

    #[test]
    fn unknown_and_out_of_range_placeholders_stay_literal() {
        let config = ExecuteConfig {
            program: Some("echo".into()),
            args: Some(vec!["{input5}".into(), "{unknown}".into(), "".into()]),
            ..ExecuteConfig::default()
        };
        let prepared = prepare(config, vec!["/rec/a.flv"]);
        assert_eq!(prepared.args, ["{input5}", "{unknown}", ""]);
    }

    #[test]
    fn input_kinds_partition_inputs_and_skip_when_empty() {
        let request = request(vec!["/rec/a.flv", "/rec/a.xml"], Value::Null);
        let audio_only = ExecuteConfig {
            command: Some("echo {input}".into()),
            input_kinds: Some(vec![FileKind::Audio]),
            ..ExecuteConfig::default()
        };
        assert!(
            prepare_execute(&audio_only, &request, None)
                .unwrap()
                .is_none()
        );
        let video_only = ExecuteConfig {
            command: Some("echo {input}".into()),
            input_kinds: Some(vec![FileKind::Video]),
            ..ExecuteConfig::default()
        };
        let prepared = prepare_execute(&video_only, &request, None)
            .unwrap()
            .unwrap();
        assert_eq!(prepared.accepted_inputs, ["/rec/a.flv"]);
        assert_eq!(prepared.passthrough_inputs, ["/rec/a.xml"]);
        assert_eq!(prepared.skipped.len(), 1);
    }

    #[test]
    fn parse_execute_config_accepts_raw_string_and_rejects_empty() {
        let parsed = parse_execute_config(&Value::String("echo hi".into())).unwrap();
        assert!(parsed.validate().is_ok());
        assert!(parse_execute_config(&Value::Null).is_err());
        let both = parse_execute_config(&serde_json::json!({
            "command": "echo hi",
            "program": "echo"
        }));
        assert!(both.is_err());
    }

    #[test]
    fn extension_filter_normalizes_dots_and_case() {
        assert_eq!(
            normalize_extension_filter(Some(".MP4")),
            Some("mp4".to_owned())
        );
        assert_eq!(normalize_extension_filter(Some("  ")), None);
    }
}
