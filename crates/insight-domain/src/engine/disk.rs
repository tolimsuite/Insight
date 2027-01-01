//! Pure classification of disk/output-root I/O failures.

use std::io::ErrorKind;

/// Classification of an operating-system I/O error for write protection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IoFailureClass {
    /// No space left on device / quota exceeded (`ENOSPC`).
    DiskFull,
    /// Permission denied (`EACCES`/`EPERM`).
    PermissionDenied,
    /// Read-only filesystem (`EROFS`).
    ReadOnlyFilesystem,
    /// Missing file, directory or parent (`ENOENT`).
    NotFound,
    /// Any other I/O failure.
    Other,
}

impl IoFailureClass {
    /// Stable machine-readable error code.
    pub const fn code(self) -> &'static str {
        match self {
            Self::DiskFull => "DISK_FULL",
            Self::PermissionDenied => "OUTPUT_PERMISSION_DENIED",
            Self::ReadOnlyFilesystem => "OUTPUT_READ_ONLY",
            Self::NotFound => "OUTPUT_NOT_FOUND",
            Self::Other => "OUTPUT_IO_ERROR",
        }
    }

    /// Short human-readable description without sensitive path details.
    pub const fn description(self) -> &'static str {
        match self {
            Self::DiskFull => "disk is full",
            Self::PermissionDenied => "output root is not writable",
            Self::ReadOnlyFilesystem => "output root is on a read-only filesystem",
            Self::NotFound => "output path or parent directory was not found",
            Self::Other => "output I/O failed",
        }
    }

    /// Whether this error prevents new writes from being protected.
    pub const fn blocks_writes(self) -> bool {
        matches!(
            self,
            Self::DiskFull | Self::PermissionDenied | Self::ReadOnlyFilesystem | Self::NotFound
        )
    }
}

// POSIX errno values are stable across Linux and macOS for these cases.
#[cfg(unix)]
const EACCES: i32 = 13;
#[cfg(unix)]
const EROFS: i32 = 30;
#[cfg(unix)]
const ENOENT: i32 = 2;
#[cfg(unix)]
const ENOSPC: i32 = 28;
#[cfg(unix)]
const EPERM: i32 = 1;

#[cfg(windows)]
const ERROR_ACCESS_DENIED: i32 = 5;
#[cfg(windows)]
const ERROR_WRITE_PROTECT: i32 = 19;
#[cfg(windows)]
const ERROR_FILE_NOT_FOUND: i32 = 2;
#[cfg(windows)]
const ERROR_PATH_NOT_FOUND: i32 = 3;
#[cfg(windows)]
const ERROR_HANDLE_DISK_FULL: i32 = 39;
#[cfg(windows)]
const ERROR_DISK_FULL: i32 = 112;

/// Classify an `std::io::Error` as a write-protection failure category.
pub fn classify_io_error(error: &std::io::Error) -> IoFailureClass {
    if let Some(code) = error.raw_os_error()
        && let Some(class) = classify_raw_os_error(code)
    {
        return class;
    }
    match error.kind() {
        ErrorKind::StorageFull => IoFailureClass::DiskFull,
        ErrorKind::PermissionDenied => IoFailureClass::PermissionDenied,
        ErrorKind::ReadOnlyFilesystem => IoFailureClass::ReadOnlyFilesystem,
        ErrorKind::NotFound => IoFailureClass::NotFound,
        _ => IoFailureClass::Other,
    }
}

fn classify_raw_os_error(code: i32) -> Option<IoFailureClass> {
    #[cfg(unix)]
    {
        match code {
            ENOSPC => return Some(IoFailureClass::DiskFull),
            EACCES | EPERM => return Some(IoFailureClass::PermissionDenied),
            EROFS => return Some(IoFailureClass::ReadOnlyFilesystem),
            ENOENT => return Some(IoFailureClass::NotFound),
            _ => {}
        }
    }
    #[cfg(windows)]
    {
        match code {
            ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL => {
                return Some(IoFailureClass::DiskFull);
            }
            ERROR_ACCESS_DENIED => return Some(IoFailureClass::PermissionDenied),
            ERROR_WRITE_PROTECT => return Some(IoFailureClass::ReadOnlyFilesystem),
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => {
                return Some(IoFailureClass::NotFound);
            }
            _ => {}
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = code;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_posix_write_errors() {
        #[cfg(unix)]
        {
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(ENOSPC)),
                IoFailureClass::DiskFull
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(EACCES)),
                IoFailureClass::PermissionDenied
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(EPERM)),
                IoFailureClass::PermissionDenied
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(EROFS)),
                IoFailureClass::ReadOnlyFilesystem
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(ENOENT)),
                IoFailureClass::NotFound
            );
        }
        #[cfg(windows)]
        {
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(ERROR_DISK_FULL)),
                IoFailureClass::DiskFull
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(ERROR_ACCESS_DENIED)),
                IoFailureClass::PermissionDenied
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(ERROR_WRITE_PROTECT)),
                IoFailureClass::ReadOnlyFilesystem
            );
            assert_eq!(
                classify_io_error(&std::io::Error::from_raw_os_error(ERROR_PATH_NOT_FOUND)),
                IoFailureClass::NotFound
            );
        }
    }

    #[test]
    fn falls_back_to_error_kind_and_other() {
        let permission = std::io::Error::new(ErrorKind::PermissionDenied, "denied");
        assert_eq!(
            classify_io_error(&permission),
            IoFailureClass::PermissionDenied
        );
        let missing = std::io::Error::new(ErrorKind::NotFound, "missing");
        assert_eq!(classify_io_error(&missing), IoFailureClass::NotFound);
        let full = std::io::Error::new(ErrorKind::StorageFull, "full");
        assert_eq!(classify_io_error(&full), IoFailureClass::DiskFull);
        let read_only = std::io::Error::new(ErrorKind::ReadOnlyFilesystem, "read only");
        assert_eq!(
            classify_io_error(&read_only),
            IoFailureClass::ReadOnlyFilesystem
        );
        let broken = std::io::Error::new(ErrorKind::BrokenPipe, "broken");
        assert_eq!(classify_io_error(&broken), IoFailureClass::Other);
        assert!(!IoFailureClass::Other.blocks_writes());
        assert!(IoFailureClass::DiskFull.blocks_writes());
        assert_eq!(IoFailureClass::DiskFull.code(), "DISK_FULL");
    }
}
