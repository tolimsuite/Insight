//! HTTP direct-download probing and Mesio/FFmpeg direct download executors.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use ffmpeg_next as ffmpeg;
use ffmpeg_next::codec::Parameters;
use ffmpeg_next::media::Type;
use insight_application::engine::download::{
    DirectDownloadExecutionError, DirectDownloadExecutor, DirectDownloadFailureKind,
    DirectDownloadProbe, DirectDownloadProbeError, DirectDownloadProbeRequest,
    DirectDownloadProbeResult, DirectDownloadProgressSink, DirectDownloadResult,
    DirectDownloadTask,
};
use insight_domain::engine::{
    DirectDownloadProgress, EngineKind, ProtocolProbeInput, detect_protocol,
};
use mesio_engine::hls::SourceRefresher;
use reqwest::header::{ACCEPT, CONTENT_TYPE, COOKIE, RANGE, USER_AGENT};
use reqwest::redirect::Policy;

use crate::media::{error_text, init_ffmpeg};

/// HTTP probe adapter using a bounded range request and magic/header sniffing.
#[derive(Debug, Clone)]
pub struct HttpDirectDownloadProbe {
    max_probe_bytes: usize,
}

impl Default for HttpDirectDownloadProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpDirectDownloadProbe {
    /// Create a probe that reads at most 8 KiB of response content.
    pub fn new() -> Self {
        Self {
            max_probe_bytes: 8 * 1024,
        }
    }

    /// Configure the maximum response prefix sampled for protocol sniffing.
    pub fn with_max_probe_bytes(mut self, bytes: usize) -> Self {
        self.max_probe_bytes = bytes.clamp(16, 256 * 1024);
        self
    }
}

#[async_trait]
impl DirectDownloadProbe for HttpDirectDownloadProbe {
    async fn probe(
        &self,
        request: &DirectDownloadProbeRequest,
    ) -> Result<DirectDownloadProbeResult, DirectDownloadProbeError> {
        let mut builder = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(request.connect_timeout_secs.max(1)))
            .timeout(Duration::from_secs(request.timeout_secs.max(1)));
        builder = if request.follow_redirects {
            builder.redirect(Policy::limited(10))
        } else {
            builder.redirect(Policy::none())
        };
        if let Some(proxy) = request
            .proxy
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            let proxy = reqwest::Proxy::all(proxy).map_err(|_| {
                DirectDownloadProbeError::Configuration("proxy URL is not supported".to_string())
            })?;
            builder = builder.proxy(proxy);
        } else if !request.use_system_proxy {
            builder = builder.no_proxy();
        }
        let client = builder.build().map_err(|_| {
            DirectDownloadProbeError::Configuration("failed to build HTTP probe client".to_string())
        })?;

        let mut probe = client
            .get(&request.url)
            .header(
                RANGE,
                format!("bytes=0-{}", self.max_probe_bytes.saturating_sub(1)),
            )
            .header(ACCEPT, "*/*");
        for (name, value) in &request.headers {
            probe = probe.header(name.as_str(), value.as_str());
        }
        if let Some(cookies) = request.cookies.as_deref().filter(|value| !value.is_empty()) {
            probe = probe.header(COOKIE, cookies);
        }
        if let Some(user_agent) = request
            .user_agent
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            probe = probe.header(USER_AGENT, user_agent);
        }

        let mut response = probe.send().await.map_err(|error| {
            if error.is_timeout() {
                DirectDownloadProbeError::Network("probe request timed out".to_string())
            } else if error.is_connect() {
                DirectDownloadProbeError::Network("probe could not connect".to_string())
            } else if error.is_redirect() {
                DirectDownloadProbeError::Network("probe redirect failed".to_string())
            } else {
                DirectDownloadProbeError::Network("probe request failed".to_string())
            }
        })?;
        let status = response.status();
        if !status.is_success() {
            let code = status.as_u16();
            return Err(match code {
                401 | 403 => DirectDownloadProbeError::UrlRefused(code),
                410 => DirectDownloadProbeError::UrlExpired(code),
                _ => DirectDownloadProbeError::HttpStatus(code),
            });
        }
        let content_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let content_length = response.content_length();
        let final_url = response.url().to_string();
        let mut prefix = Vec::with_capacity(self.max_probe_bytes.min(8192));
        while prefix.len() < self.max_probe_bytes {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    let remaining = self.max_probe_bytes - prefix.len();
                    let take = chunk.len().min(remaining);
                    prefix.extend_from_slice(&chunk[..take]);
                    if take < chunk.len() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(_) => {
                    return Err(DirectDownloadProbeError::Network(
                        "probe response stream failed".to_string(),
                    ));
                }
            }
        }
        let input = ProtocolProbeInput {
            explicit: request.protocol,
            url: &request.url,
            final_url: Some(&final_url),
            content_type: content_type.as_deref(),
            content_prefix: &prefix,
        };
        let protocol =
            detect_protocol(&input).map_err(|_| DirectDownloadProbeError::UnknownProtocol)?;
        Ok(DirectDownloadProbeResult {
            protocol,
            final_url,
            content_type,
            content_length,
            title: None,
        })
    }
}

/// Mesio-backed direct download executor.
#[derive(Clone, Default)]
pub struct MesioDirectDownloadExecutor {
    refresher: Option<Arc<dyn SourceRefresher>>,
}

impl MesioDirectDownloadExecutor {
    /// Create an executor without a URL refresher.
    pub fn new() -> Self {
        Self { refresher: None }
    }

    /// Attach an HLS source URL refresher.
    pub fn with_source_refresher(mut self, refresher: Arc<dyn SourceRefresher>) -> Self {
        self.refresher = Some(refresher);
        self
    }
}

#[async_trait]
impl DirectDownloadExecutor for MesioDirectDownloadExecutor {
    fn supports(&self, engine: EngineKind) -> bool {
        engine == EngineKind::Mesio
    }

    async fn execute(
        &self,
        task: DirectDownloadTask,
        progress: DirectDownloadProgressSink,
    ) -> Result<DirectDownloadResult, DirectDownloadExecutionError> {
        super::mesio::execute_mesio_download(task, progress, self.refresher.clone()).await
    }
}

/// FFmpeg/libavformat stream-copy direct download executor.
#[derive(Debug, Clone, Copy, Default)]
pub struct FfmpegDirectDownloadExecutor;

#[async_trait]
impl DirectDownloadExecutor for FfmpegDirectDownloadExecutor {
    fn supports(&self, engine: EngineKind) -> bool {
        engine == EngineKind::Ffmpeg
    }

    async fn execute(
        &self,
        task: DirectDownloadTask,
        progress: DirectDownloadProgressSink,
    ) -> Result<DirectDownloadResult, DirectDownloadExecutionError> {
        tokio::task::spawn_blocking(move || blocking_ffmpeg_download(task, progress))
            .await
            .map_err(|error| {
                DirectDownloadExecutionError::new(
                    DirectDownloadFailureKind::Io,
                    format!("FFmpeg download task failed: {error}"),
                )
            })?
    }
}

/// Selects the first registered executor supporting the requested engine.
pub struct DirectDownloadExecutorRouter {
    executors: Vec<Arc<dyn DirectDownloadExecutor>>,
}

impl DirectDownloadExecutorRouter {
    /// Build a router from a list of executors.
    pub fn new(executors: Vec<Arc<dyn DirectDownloadExecutor>>) -> Self {
        Self { executors }
    }

    /// Build the default router with Mesio and FFmpeg executors.
    pub fn default_engines() -> Self {
        Self::new(vec![
            Arc::new(MesioDirectDownloadExecutor::new()),
            Arc::new(FfmpegDirectDownloadExecutor),
        ])
    }
}

#[async_trait]
impl DirectDownloadExecutor for DirectDownloadExecutorRouter {
    fn supports(&self, engine: EngineKind) -> bool {
        self.executors
            .iter()
            .any(|executor| executor.supports(engine))
    }

    async fn execute(
        &self,
        task: DirectDownloadTask,
        progress: DirectDownloadProgressSink,
    ) -> Result<DirectDownloadResult, DirectDownloadExecutionError> {
        let Some(executor) = self
            .executors
            .iter()
            .find(|executor| executor.supports(task.engine))
        else {
            return Err(DirectDownloadExecutionError::new(
                DirectDownloadFailureKind::EngineUnavailable,
                format!("no executor supports engine `{}`", task.engine),
            ));
        };
        executor.execute(task, progress).await
    }
}

/// Convenience constructor for the default direct download executor.
pub fn default_direct_download_executor() -> Arc<dyn DirectDownloadExecutor> {
    Arc::new(DirectDownloadExecutorRouter::default_engines())
}

fn blocking_ffmpeg_download(
    task: DirectDownloadTask,
    progress: DirectDownloadProgressSink,
) -> Result<DirectDownloadResult, DirectDownloadExecutionError> {
    init_ffmpeg().map_err(|message| {
        DirectDownloadExecutionError::new(DirectDownloadFailureKind::Configuration, message)
    })?;
    let relative = std::path::Path::new(&task.relative_stem);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Configuration,
            "output path is invalid",
        ));
    }
    let output_dir = match relative.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => task.output_root.join(parent),
        _ => task.output_root.clone(),
    };
    std::fs::create_dir_all(&output_dir)
        .map_err(|error| DirectDownloadExecutionError::from_io(&error))?;
    let base_name = relative
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("download")
        .to_string();
    let extension = task.extension.trim_start_matches('.').to_ascii_lowercase();
    let extension = if extension.is_empty() {
        "ts".to_string()
    } else {
        extension
    };
    let output_path = output_dir.join(format!("{base_name}.{extension}"));

    let input_options = build_ffmpeg_input_options(&task.config);
    let cancel = task.cancel.clone();
    let interrupt_cancel = cancel.clone();
    let mut input = match ffmpeg::format::input_with_interrupt_and_dictionary(
        &task.url,
        move || interrupt_cancel.is_cancelled(),
        input_options,
    ) {
        Ok(input) => input,
        Err(_error) if cancel.is_cancelled() => {
            return Err(DirectDownloadExecutionError::new(
                DirectDownloadFailureKind::Cancelled,
                "download was cancelled",
            ));
        }
        Err(error) => return Err(map_ffmpeg_error(error, "opening input")),
    };

    let mut stream_map: Vec<Option<usize>> = vec![None; input.nb_streams() as usize];
    let mut specs = Vec::<FfmpegStreamSpec>::new();
    for (index, stream) in input.streams().enumerate() {
        let parameters = stream.parameters();
        let medium = parameters.medium();
        if medium != Type::Audio && medium != Type::Video {
            continue;
        }
        let output_index = specs.len();
        stream_map[index] = Some(output_index);
        specs.push(FfmpegStreamSpec {
            time_base: stream.time_base(),
            parameters,
        });
    }
    if specs.is_empty() {
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Protocol,
            "stream has no audio or video streams",
        ));
    }
    let (format_name, output_options) = ffmpeg_output_options(&extension);
    let mut output = match ffmpeg::format::output_as_with(&output_path, format_name, output_options)
    {
        Ok(output) => output,
        Err(error) => return Err(map_ffmpeg_error(error, "opening output")),
    };
    for spec in &specs {
        let mut stream = match output.add_stream(ffmpeg::encoder::find(ffmpeg::codec::Id::None)) {
            Ok(stream) => stream,
            Err(error) => {
                let _ = std::fs::remove_file(&output_path);
                return Err(map_ffmpeg_error(error, "adding output stream"));
            }
        };
        stream.set_parameters(spec.parameters.clone());
    }
    if let Err(error) = output.write_header() {
        let _ = std::fs::remove_file(&output_path);
        return Err(map_ffmpeg_error(error, "writing output header"));
    }
    let output_time_bases: Vec<ffmpeg::Rational> = (0..specs.len())
        .map(|index| {
            output
                .stream(index)
                .map(|stream| stream.time_base())
                .unwrap_or(ffmpeg::Rational(0, 1))
        })
        .collect();

    let mut packet = ffmpeg::Packet::empty();
    let mut bytes_written = 0u64;
    let mut packets_written = 0u64;
    let mut last_progress = Instant::now();
    let mut last_bytes = 0u64;
    let mut terminal_error: Option<DirectDownloadExecutionError> = None;
    loop {
        if cancel.is_cancelled() {
            terminal_error = Some(DirectDownloadExecutionError::new(
                DirectDownloadFailureKind::Cancelled,
                "download was cancelled",
            ));
            break;
        }
        match packet.read(&mut input) {
            Ok(()) => {}
            Err(ffmpeg::Error::Eof) => break,
            Err(ffmpeg::Error::Exit) => {
                if !cancel.is_cancelled() {
                    terminal_error = Some(DirectDownloadExecutionError::new(
                        DirectDownloadFailureKind::Network,
                        "FFmpeg input was interrupted",
                    ));
                } else {
                    terminal_error = Some(DirectDownloadExecutionError::new(
                        DirectDownloadFailureKind::Cancelled,
                        "download was cancelled",
                    ));
                }
                break;
            }
            Err(error) => {
                if cancel.is_cancelled() {
                    terminal_error = Some(DirectDownloadExecutionError::new(
                        DirectDownloadFailureKind::Cancelled,
                        "download was cancelled",
                    ));
                } else {
                    terminal_error = Some(map_ffmpeg_error(error, "reading input"));
                }
                break;
            }
        }
        let input_index = packet.stream();
        let Some(spec_index) = stream_map.get(input_index).copied().flatten() else {
            continue;
        };
        let output_time_base = output_time_bases
            .get(spec_index)
            .copied()
            .unwrap_or(ffmpeg::Rational(0, 1));
        packet.rescale_ts(specs[spec_index].time_base, output_time_base);
        packet.set_position(-1);
        packet.set_stream(spec_index);
        if let Err(error) = packet.write_interleaved(&mut output) {
            terminal_error = Some(map_ffmpeg_error(error, "writing output packet"));
            break;
        }
        packets_written = packets_written.saturating_add(1);
        bytes_written = bytes_written.saturating_add(packet.size() as u64);
        if last_progress.elapsed() >= Duration::from_millis(500)
            || bytes_written.saturating_sub(last_bytes) >= 1024 * 1024
        {
            last_progress = Instant::now();
            last_bytes = bytes_written;
            progress(DirectDownloadProgress {
                bytes_downloaded: bytes_written,
                total_bytes: None,
                segments_completed: 0,
                segments_total: None,
                bytes_per_second: None,
            });
        }
    }

    if let Some(error) = terminal_error {
        drop(output);
        drop(input);
        let _ = std::fs::remove_file(&output_path);
        return Err(error);
    }
    if packets_written == 0 {
        drop(output);
        drop(input);
        let _ = std::fs::remove_file(&output_path);
        return Err(DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Protocol,
            "stream produced no media packets",
        ));
    }
    if let Err(error) = output.write_trailer() {
        drop(output);
        drop(input);
        let _ = std::fs::remove_file(&output_path);
        return Err(map_ffmpeg_error(error, "finalizing output"));
    }
    drop(output);
    drop(input);
    progress(DirectDownloadProgress {
        bytes_downloaded: bytes_written,
        total_bytes: Some(bytes_written),
        segments_completed: 1,
        segments_total: Some(1),
        bytes_per_second: None,
    });
    Ok(DirectDownloadResult {
        output_paths: vec![output_path],
        bytes_written,
        segments: 1,
    })
}

struct FfmpegStreamSpec {
    time_base: ffmpeg::Rational,
    parameters: Parameters,
}

fn build_ffmpeg_input_options(
    config: &insight_domain::engine::EngineConfig,
) -> ffmpeg::Dictionary<'_> {
    let mut options = ffmpeg::Dictionary::new();
    let mut headers: BTreeMap<String, String> = config.http.headers.clone();
    if let Some(cookies) = config
        .http
        .cookies
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        headers.insert("Cookie".to_string(), cookies.to_string());
    }
    if !headers.is_empty() {
        let joined = headers
            .iter()
            .map(|(name, value)| format!("{name}: {value}\r\n"))
            .collect::<String>();
        options.set("headers", &joined);
    }
    if let Some(user_agent) = config
        .http
        .user_agent
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        options.set("user_agent", user_agent);
    }
    if let Some(proxy) = config
        .http
        .proxy
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        options.set("http_proxy", proxy);
    }
    if config.ffmpeg.reconnect {
        options.set("reconnect", "1");
        options.set("reconnect_streamed", "1");
        options.set(
            "reconnect_delay_max",
            &config.ffmpeg.reconnect_delay_secs.to_string(),
        );
    }
    if config.ffmpeg.rw_timeout_secs > 0 {
        options.set(
            "rw_timeout",
            &(config.ffmpeg.rw_timeout_secs.saturating_mul(1_000_000)).to_string(),
        );
    }
    options
}

fn ffmpeg_output_options(extension: &str) -> (&'static str, ffmpeg::Dictionary<'_>) {
    let mut options = ffmpeg::Dictionary::new();
    match extension {
        "flv" => ("flv", options),
        "ts" => ("mpegts", options),
        "mp4" | "m4s" => {
            options.set("movflags", "+frag_keyframe+empty_moov+default_base_moof");
            ("mp4", options)
        }
        _ => ("matroska", options),
    }
}

fn map_ffmpeg_error(error: ffmpeg::Error, operation: &str) -> DirectDownloadExecutionError {
    match error {
        ffmpeg::Error::HttpUnauthorized | ffmpeg::Error::HttpForbidden => {
            DirectDownloadExecutionError::new(
                DirectDownloadFailureKind::UrlRefused,
                "download URL was refused",
            )
        }
        ffmpeg::Error::HttpNotFound => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Network,
            "download URL returned HTTP 404",
        )
        .with_retryable(false),
        ffmpeg::Error::HttpOther4xx => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::UrlRefused,
            "download URL returned an HTTP client error",
        )
        .with_retryable(false),
        ffmpeg::Error::HttpBadRequest => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Network,
            "download URL returned HTTP 400",
        )
        .with_retryable(false),
        ffmpeg::Error::HttpServerError => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Network,
            "download URL returned an HTTP server error",
        ),
        ffmpeg::Error::Exit => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Cancelled,
            "FFmpeg input was interrupted",
        ),
        ffmpeg::Error::Other { errno } => {
            let errno = if errno < 0 { -errno } else { errno };
            let io_error = std::io::Error::from_raw_os_error(errno);
            let mut mapped = DirectDownloadExecutionError::from_io(&io_error);
            mapped.message = format!("FFmpeg {operation} failed: {io_error}");
            mapped
        }
        other => DirectDownloadExecutionError::new(
            DirectDownloadFailureKind::Other,
            error_text(&format!("FFmpeg {operation}"), other),
        ),
    }
}
