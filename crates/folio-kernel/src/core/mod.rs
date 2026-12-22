//! Engine-agnostic domain models, diagnostics, and contracts for Folio.
//!
//! Concrete document engines (such as Typst, Markdown, or `AsciiDoc`), the
//! unified analyzer, the desktop UI, and future CLI tools all communicate
//! through the types and traits defined in this crate.

mod analyzer;
mod diagnostic;
mod document;
mod engine;
mod error;

pub use crate::i18n as folio_i18n;
pub use analyzer::{Analyzer, DiagnosticRule};
pub use diagnostic::{Diagnostic, DiagnosticCode, DiagnosticSource, Severity};
pub use document::{
    DocumentFormat, DocumentId, DocumentSnapshot, OutlineItem, SourcePosition, SourceSpan,
};
pub use engine::{
    CompiledDocument, DocumentEngine, EngineCapabilities, EngineId, ExportFormat, PreviewPage,
    RenderedContent, WorkspaceFileResolver,
};
pub use error::CoreError;
