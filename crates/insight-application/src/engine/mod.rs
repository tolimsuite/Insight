//! Engine configuration use cases, direct downloads and output-root gating.

pub mod config_service;
pub mod disk;
pub mod download;

pub use config_service::{EngineConfigService, EngineConfigServiceError, resolve_engine_selection};
pub use disk::{DiskGateError, DiskWriteGate, validate_relative_output_path};
pub use download::{
    DirectDownloadError, DirectDownloadExecutionError, DirectDownloadExecutor,
    DirectDownloadFailureKind, DirectDownloadProbe, DirectDownloadProbeError,
    DirectDownloadProbeRequest, DirectDownloadProbeResult, DirectDownloadProgressSink,
    DirectDownloadResult, DirectDownloadService, DirectDownloadServiceConfig, DirectDownloadTask,
    DirectUrlRefresher, RefreshedDownloadUrl, UrlRefreshReason, build_direct_download_request,
    select_engine_kind,
};
