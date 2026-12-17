use crate::{Diagnostic, DocumentFormat, DocumentSnapshot, WorkspaceFileResolver};

/// A single Docs-as-Code validation rule executed by the analyzer.
///
/// Rules are independent of any specific compiler so they can validate links,
/// assets, metadata, or style conventions across multiple document formats.
pub trait DiagnosticRule: Send + Sync {
    /// Returns the stable identifier for this rule (for example `folio.broken_link`).
    fn id(&self) -> &str;

    /// Returns `true` if this rule applies to the given document format.
    fn applies_to(&self, format: &DocumentFormat) -> bool;

    /// Inspects a document snapshot and returns any discovered diagnostics.
    fn check(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
    ) -> Vec<Diagnostic>;
}

/// Unified analyzer that merges engine diagnostics with cross-document rules.
pub trait Analyzer: Send + Sync {
    /// Analyzes a document snapshot and returns normalized, combined diagnostics.
    fn analyze(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
        engine_diagnostics: &[Diagnostic],
    ) -> Vec<Diagnostic>;
}
