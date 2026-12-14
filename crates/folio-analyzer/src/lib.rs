//! Unified diagnostics pipeline and cross-document Docs-as-Code rules for Folio.

mod pipeline;
mod store;

pub use folio_core;
pub use pipeline::FolioAnalyzer;
pub use store::DiagnosticStore;
