//! Output-root write protection: startup probe and runtime I/O classification.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use insight_domain::engine::{IoFailureClass, classify_io_error};
use thiserror::Error;
use uuid::Uuid;

const DEFAULT_PROBE_BYTES: usize = 64;

/// Failure of the output-root write gate.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DiskGateError {
    /// Creating or probing the configured output directory failed.
    #[error("output root `{path}` is not writable: {message}")]
    OutputRoot {
        /// Output root path.
        path: String,
        /// Classified I/O failure.
        class: IoFailureClass,
        /// Stable error code.
        code: &'static str,
        /// Short OS error description.
        message: String,
    },
    /// A runtime write failed with a write-protection classification.
    #[error("output write at `{path}` failed: {message}")]
    RuntimeIo {
        /// Path involved, when known.
        path: String,
        /// Classified I/O failure.
        class: IoFailureClass,
        /// Stable error code.
        code: &'static str,
        /// Short OS error description.
        message: String,
    },
    /// A requested relative output path escapes the output root.
    #[error("output path escapes the configured output root")]
    OutsideRoot,
    /// A relative output path is structurally invalid.
    #[error("invalid output path: {reason}")]
    InvalidOutputPath {
        /// Reason the path was rejected.
        reason: String,
    },
}

impl DiskGateError {
    /// Classified I/O class when this came from an OS error.
    pub fn class(&self) -> Option<IoFailureClass> {
        match self {
            Self::OutputRoot { class, .. } | Self::RuntimeIo { class, .. } => Some(*class),
            Self::OutsideRoot | Self::InvalidOutputPath { .. } => None,
        }
    }

    /// Stable error code for API/error reporting.
    pub fn code(&self) -> &'static str {
        match self {
            Self::OutputRoot { code, .. } | Self::RuntimeIo { code, .. } => code,
            Self::OutsideRoot => "OUTPUT_PATH_OUTSIDE_ROOT",
            Self::InvalidOutputPath { .. } => "OUTPUT_PATH_INVALID",
        }
    }

    fn output_root(path: &Path, error: &std::io::Error) -> Self {
        let class = classify_io_error(error);
        Self::OutputRoot {
            path: path.display().to_string(),
            class,
            code: class.code(),
            message: error.to_string(),
        }
    }

    fn runtime(path: Option<&Path>, error: &std::io::Error) -> Self {
        let class = classify_io_error(error);
        Self::RuntimeIo {
            path: path
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| "<output>".to_string()),
            class,
            code: class.code(),
            message: error.to_string(),
        }
    }
}

/// Write gate bound to one output root.
#[derive(Debug, Clone)]
pub struct DiskWriteGate {
    root: PathBuf,
    probe_bytes: usize,
}

impl DiskWriteGate {
    /// Create a gate for `root`; creation is deferred to `probe_writable`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            probe_bytes: DEFAULT_PROBE_BYTES,
        }
    }

    /// Configure how many bytes to write in the write probe.
    pub fn with_probe_bytes(mut self, bytes: usize) -> Self {
        self.probe_bytes = bytes.clamp(1, 1024 * 1024);
        self
    }

    /// Configured output root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Startup/probe check: create the output root when needed and verify that
    /// a temporary file can be created, written, synced and removed.
    pub fn probe_writable(&self) -> Result<(), DiskGateError> {
        self.probe_directory(&self.root, self.probe_bytes)
    }

    /// Alias for [`Self::probe_writable`] used by startup wiring.
    pub fn startup_check(&self) -> Result<(), DiskGateError> {
        self.probe_writable()
    }

    /// Alias for [`Self::probe_writable`].
    pub fn verify_writable(&self) -> Result<(), DiskGateError> {
        self.probe_writable()
    }

    /// Validate and resolve a relative path below the output root.
    pub fn resolve_output_path(&self, relative: &str) -> Result<PathBuf, DiskGateError> {
        let relative = validate_relative_output_path(relative)?;
        let mut path = self.root.clone();
        for component in relative.components() {
            match component {
                Component::Normal(part) => path.push(part),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(DiskGateError::OutsideRoot);
                }
            }
        }
        if !path_lexically_within(&self.root, &path) {
            return Err(DiskGateError::OutsideRoot);
        }
        Ok(path)
    }

    /// Resolve an output path, create its parent directory and verify that the
    /// parent is writable before a download writes into it.
    pub fn prepare_output_path(&self, relative: &str) -> Result<PathBuf, DiskGateError> {
        let path = self.resolve_output_path(relative)?;
        self.ensure_within_root(&path)?;
        let parent = path.parent().unwrap_or(self.root.as_path()).to_path_buf();
        self.probe_directory(&parent, 1)?;
        Ok(path)
    }

    /// Verify that an absolute or relative path stays below the output root.
    pub fn ensure_within_root(&self, path: &Path) -> Result<(), DiskGateError> {
        if path.is_absolute() {
            if path_lexically_within(&self.root, path) {
                Ok(())
            } else {
                Err(DiskGateError::OutsideRoot)
            }
        } else if path_lexically_within(&self.root, &self.root.join(path)) {
            Ok(())
        } else {
            Err(DiskGateError::OutsideRoot)
        }
    }

    /// Classify one runtime I/O failure for the output root.
    pub fn classify_runtime_io(
        &self,
        path: Option<&Path>,
        error: &std::io::Error,
    ) -> DiskGateError {
        DiskGateError::runtime(path, error)
    }

    /// Runtime check: return an error only when the failure is write
    /// protection (disk full, permission, read-only, missing path).
    pub fn check_runtime_io(
        &self,
        path: Option<&Path>,
        error: &std::io::Error,
    ) -> Result<(), DiskGateError> {
        let class = classify_io_error(error);
        if class.blocks_writes() {
            Err(DiskGateError::runtime(path, error))
        } else {
            Ok(())
        }
    }

    fn probe_directory(&self, directory: &Path, bytes: usize) -> Result<(), DiskGateError> {
        if directory.exists() && !directory.is_dir() {
            let error = std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "output path exists and is not a directory",
            );
            return Err(DiskGateError::output_root(directory, &error));
        }
        fs::create_dir_all(directory)
            .map_err(|error| DiskGateError::output_root(directory, &error))?;
        let probe_path = directory.join(format!(
            ".insight-write-probe-{}-{}",
            std::process::id(),
            Uuid::now_v7()
        ));
        let write_result = (|| -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&probe_path)?;
            if bytes > 0 {
                let mut remaining = bytes;
                let chunk = [0u8; 4096];
                while remaining > 0 {
                    let take = remaining.min(chunk.len());
                    file.write_all(&chunk[..take])?;
                    remaining -= take;
                }
            }
            file.sync_all()?;
            Ok(())
        })();
        let cleanup_result = match fs::remove_file(&probe_path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
        if let Err(error) = write_result {
            match cleanup_result {
                Ok(()) => {}
                Err(cleanup_error) => {
                    tracing::warn!(%cleanup_error, path = %probe_path.display(), "failed to remove output write probe");
                }
            }
            return Err(DiskGateError::output_root(directory, &error));
        }
        cleanup_result.map_err(|error| DiskGateError::output_root(directory, &error))?;
        Ok(())
    }
}

/// Validate a relative output path without touching the filesystem.
pub fn validate_relative_output_path(relative: &str) -> Result<PathBuf, DiskGateError> {
    if relative.is_empty() || relative.trim().is_empty() {
        return Err(DiskGateError::InvalidOutputPath {
            reason: "path is empty".to_string(),
        });
    }
    if relative.starts_with('/') || relative.starts_with('\\') || relative.contains('\\') {
        return Err(DiskGateError::InvalidOutputPath {
            reason: "path must be a relative forward-slash path".to_string(),
        });
    }
    if relative.chars().any(|ch| ch == '\0' || ch.is_control()) {
        return Err(DiskGateError::InvalidOutputPath {
            reason: "path contains control characters".to_string(),
        });
    }
    let mut path = PathBuf::new();
    for segment in relative.split('/') {
        if segment.is_empty() {
            return Err(DiskGateError::InvalidOutputPath {
                reason: "path contains an empty segment".to_string(),
            });
        }
        if segment == "." || segment == ".." {
            return Err(DiskGateError::InvalidOutputPath {
                reason: "path must not contain `.` or `..` segments".to_string(),
            });
        }
        path.push(segment);
    }
    Ok(path)
}

fn path_lexically_within(root: &Path, candidate: &Path) -> bool {
    // Normalize without touching the filesystem by resolving components.
    let mut normalized_root = PathBuf::new();
    for component in root.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized_root.pop();
            }
            other => normalized_root.push(other.as_os_str()),
        }
    }
    let mut normalized_candidate = PathBuf::new();
    for component in candidate.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized_candidate.pop() {
                    return false;
                }
            }
            other => normalized_candidate.push(other.as_os_str()),
        }
    }
    normalized_candidate.starts_with(&normalized_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("insight-disk-gate-{label}-{}", Uuid::now_v7()))
    }

    #[test]
    fn probe_creates_root_writes_then_cleans_up() {
        let root = temp_root("probe");
        let gate = DiskWriteGate::new(&root);
        gate.probe_writable().unwrap();
        assert!(root.is_dir());
        let entries: Vec<_> = fs::read_dir(&root).unwrap().collect();
        assert!(entries.is_empty(), "probe must remove its temporary file");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn probe_fails_when_root_is_an_existing_file() {
        let path = temp_root("file-root");
        fs::write(&path, b"not a directory").unwrap();
        let gate = DiskWriteGate::new(&path);
        let error = gate.probe_writable().unwrap_err();
        assert_eq!(error.code(), IoFailureClass::Other.code());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn resolve_and_prepare_relative_paths_are_confined_to_root() {
        let root = temp_root("paths");
        let gate = DiskWriteGate::new(&root);
        let path = gate
            .prepare_output_path("douyin/alice/stream_20261231.ts")
            .unwrap();
        assert_eq!(path, root.join("douyin/alice/stream_20261231.ts"));
        assert!(path.parent().unwrap().is_dir());

        for invalid in [
            "../escape.ts",
            "a/../../b.ts",
            "/etc/passwd",
            "a//b.ts",
            "a\\b.ts",
            "",
            ".",
        ] {
            assert!(
                gate.resolve_output_path(invalid).is_err(),
                "{invalid} must be rejected"
            );
        }
        assert_eq!(
            gate.ensure_within_root(Path::new("/tmp/outside.ts")),
            Err(DiskGateError::OutsideRoot)
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn runtime_io_classification_and_write_protection() {
        let root = temp_root("runtime");
        let gate = DiskWriteGate::new(&root);
        let path = Path::new("root/file.ts");

        let full = std::io::Error::from_raw_os_error(if cfg!(windows) { 112 } else { 28 });
        let error = gate.classify_runtime_io(Some(path), &full);
        assert_eq!(error.class(), Some(IoFailureClass::DiskFull));
        assert_eq!(error.code(), "DISK_FULL");
        assert!(error.to_string().contains("root/file.ts"));
        assert!(gate.check_runtime_io(Some(path), &full).is_err());

        let denied = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "denied");
        assert_eq!(classify_io_error(&denied), IoFailureClass::PermissionDenied);
        assert!(gate.check_runtime_io(None, &denied).is_err());

        let other = std::io::Error::new(std::io::ErrorKind::BrokenPipe, "pipe");
        assert!(gate.check_runtime_io(None, &other).is_ok());
        assert_eq!(
            gate.classify_runtime_io(None, &other).class(),
            Some(IoFailureClass::Other)
        );
    }
}
