//! Bounded Context: **Code Intelligence & Diagnostics** (`folio-intelligence`).
//!
//! Organized in strict 4-layer DDD:
//! - [`domain`]: Pure diagnostic value objects, severity, origins, and language-server ports (zero I/O).
//! - [`application`]: Diagnostic unification/deduplication and document-sync use cases.
//! - [`infrastructure`]: JSON-RPC 2.0 `stdio` LSP client adapter (`lsp`).
//! - [`presentation`]: Diagnostic DTOs, summary counts, and `DiagnosticsController`.

pub mod application;
pub mod domain;
pub mod infrastructure;
pub mod presentation;

pub use application::analyzer::{self, DiagnosticStore, FolioAnalyzer, default_analyzer};
