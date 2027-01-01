//! Recording and direct-download engine configuration, templates, probing and
//! direct download job models.

pub mod config;
pub mod disk;
pub mod download;
pub mod probe;
pub mod template;

pub use config::{
    CdnSettings, DrmKeyProviderConfig, EngineConfig, EngineConfigError, EngineConfigRecord,
    EngineConfigRepository, EngineKind, EngineQuery, EngineScope, EngineSelectionConfig,
    FfmpegSettings, FixSettings, FlvContinuityMode, FlvFixSettings, FlvRepairStrategy,
    FlvSequenceHeaderChangeMode, HlsFixSettings, HttpRequestSettings, HttpVersionPreference,
    MesioSettings, Mp4FixSettings, Protocol, SplitSettings, StreamProtocol, UrlRefreshSettings,
};
pub use disk::{IoFailureClass, classify_io_error};
pub use download::{
    DirectDownloadJob, DirectDownloadProgress, DirectDownloadRepository, DirectDownloadRequest,
    DirectDownloadStatus,
};
pub use probe::{
    ProtocolDetectionError, ProtocolProbeInput, detect_protocol, detect_protocol_from_content_type,
    detect_protocol_from_magic, detect_protocol_from_url,
};
pub use template::{
    DEFAULT_OUTPUT_TEMPLATE, OutputTemplateContext, OutputTemplateSettings, TemplateError,
    render_output_path, render_output_template, render_output_template_with_options,
    sanitize_path_segment, url_filename_stem, validate_output_template,
};
