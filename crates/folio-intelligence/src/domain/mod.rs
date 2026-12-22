//! Domain layer for Code Intelligence & Diagnostics (zero I/O).

use std::path::{Path, PathBuf};

use folio_kernel::DomainResult;
use folio_kernel::Severity;

/// Origin of a diagnostic item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiagnosticOrigin {
    /// Emitted by an external Language Server (e.g. `tinymist`, `rust-analyzer`).
    Lsp(String),
    /// Emitted by `folio-analyzer` cross-document rules.
    Analyzer,
    /// Emitted by the native document engine (`Typst`, `Markdown`).
    Engine,
}

/// Pure domain value object representing a single code/document diagnostic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeDiagnostic {
    /// Document path.
    pub path: PathBuf,
    /// 1-based start line.
    pub line: u32,
    /// 1-based start column.
    pub col: u32,
    /// 1-based end line.
    pub end_line: u32,
    /// 1-based end column.
    pub end_col: u32,
    /// Normalized severity.
    pub severity: Severity,
    /// Human-readable diagnostic message.
    pub message: String,
    /// Diagnostic origin.
    pub origin: DiagnosticOrigin,
    /// Optional rule/error code.
    pub code: Option<String>,
}

/// Domain port for syncing open documents with a language server.
pub trait LanguageServerPort {
    /// Notifies the language server that a document was opened.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] on transport failure.
    fn did_open(&self, path: &Path, language_id: &str, text: &str) -> DomainResult<()>;

    /// Notifies the language server that a document's text changed.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] on transport failure.
    fn did_change(&self, path: &Path, version: i32, text: &str) -> DomainResult<()>;

    /// Notifies the language server that a document was saved.
    ///
    /// # Errors
    /// Returns [`folio_kernel::DomainError`] on transport failure.
    fn did_save(&self, path: &Path, text: &str) -> DomainResult<()>;
}
