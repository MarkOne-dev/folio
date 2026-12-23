//! Shared Kernel for Folio's Bounded Contexts.
//!
//! Contains pure domain primitives, value objects, and error contracts with
//! zero I/O, zero network, and zero UI dependencies.

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub mod core;
/// Pure internationalization message value objects (`LocaleId`, `MessageKey`, `LocalizedMessage`).
pub mod i18n;

pub use core::{
    Analyzer, CompiledDocument, CoreError, Diagnostic, DiagnosticCode, DiagnosticRule,
    DiagnosticSource, DocumentEngine, DocumentFormat, DocumentId, DocumentSnapshot,
    EngineCapabilities, EngineId, ExportFormat, OutlineItem, PreviewPage, RenderedContent,
    Severity, SourcePosition, SourceSpan, WorkspaceFileResolver,
};

/// Canonical result alias used across Folio's domain and application layers.
pub type DomainResult<T> = Result<T, DomainError>;

/// Pure domain & application error categories independent of concrete adapters.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DomainError {
    /// Requested entity or aggregate was not found.
    #[error("not found: {0}")]
    NotFound(String),
    /// Business invariant or input validation failed.
    #[error("validation error: {0}")]
    Validation(String),
    /// Operation is incompatible with the current host OS or CPU architecture.
    #[error("unsupported platform: {0}")]
    UnsupportedPlatform(String),
    /// State conflict (e.g., already installing or duplicate identifier).
    #[error("conflict: {0}")]
    Conflict(String),
    /// Failure originating from an infrastructure adapter (filesystem, network, process).
    #[error("infrastructure error: {0}")]
    Infrastructure(String),
}

impl From<std::io::Error> for DomainError {
    fn from(err: std::io::Error) -> Self {
        Self::Infrastructure(err.to_string())
    }
}

/// Operating system family value object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OsKind {
    /// Linux.
    Linux,
    /// macOS / Darwin.
    MacOs,
    /// Microsoft Windows.
    Windows,
    /// Other or unknown OS.
    Other,
}

impl OsKind {
    /// Returns the human-readable OS label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Linux => "Linux",
            Self::MacOs => "macOS",
            Self::Windows => "Windows",
            Self::Other => "Other",
        }
    }
}

/// CPU architecture family value object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArchKind {
    /// 64-bit x86 (`x86_64`).
    X64,
    /// 64-bit ARM (`aarch64`).
    Arm64,
    /// Other or unknown architecture.
    Other,
}

impl ArchKind {
    /// Returns the human-readable architecture label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::Arm64 => "arm64",
            Self::Other => "other",
        }
    }
}

/// Host platform value object combining OS and CPU architecture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HostPlatform {
    /// Host operating system.
    pub os: OsKind,
    /// Host CPU architecture.
    pub arch: ArchKind,
}

impl HostPlatform {
    /// Creates an explicit [`HostPlatform`] value object (useful for tests).
    #[must_use]
    pub const fn new(os: OsKind, arch: ArchKind) -> Self {
        Self { os, arch }
    }

    /// Detects the compile-time target [`HostPlatform`].
    #[must_use]
    pub const fn current() -> Self {
        let os = if cfg!(target_os = "linux") {
            OsKind::Linux
        } else if cfg!(target_os = "macos") {
            OsKind::MacOs
        } else if cfg!(target_os = "windows") {
            OsKind::Windows
        } else {
            OsKind::Other
        };
        let arch = if cfg!(target_arch = "x86_64") {
            ArchKind::X64
        } else if cfg!(target_arch = "aarch64") {
            ArchKind::Arm64
        } else {
            ArchKind::Other
        };
        Self { os, arch }
    }
}

/// Marker trait for domain events emitted by aggregates and application services.
pub trait DomainEvent: Send + Sync + 'static {
    /// Stable event name for logging and telemetry.
    fn event_name(&self) -> &'static str;
}

/// Strips the Windows verbatim path prefix (`\\?\` or `\\?\UNC\`) when present.
#[must_use]
pub fn strip_windows_verbatim_prefix(path: std::path::PathBuf) -> std::path::PathBuf {
    #[cfg(windows)]
    if let Some(raw) = path.to_str() {
        if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            return std::path::PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(stripped) = raw.strip_prefix(r"\\?\") {
            return std::path::PathBuf::from(stripped);
        }
    }
    path
}

/// Converts a filesystem path into a `file://` URI suitable for both Unix and Windows.
#[must_use]
pub fn path_to_file_uri(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    let without_verbatim = raw
        .strip_prefix(r"\\?\UNC\")
        .map_or_else(|| raw.strip_prefix(r"\\?\").unwrap_or(&raw), |u| u);
    let normalized = without_verbatim.replace('\\', "/");
    if normalized.starts_with('/') {
        format!("file://{normalized}")
    } else {
        format!("file:///{normalized}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_platform_labels_are_stable() {
        let platform = HostPlatform::new(OsKind::Linux, ArchKind::X64);
        assert_eq!(platform.os.label(), "Linux");
        assert_eq!(platform.arch.label(), "x64");
    }
}
