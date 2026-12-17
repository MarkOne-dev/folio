//! Presentation layer for `folio-intelligence`: DTOs & `DiagnosticsController`.

use folio_kernel::Severity;
use serde::Serialize;

use crate::application::unify_diagnostics;
use crate::domain::{CodeDiagnostic, DiagnosticOrigin};

/// View-ready diagnostic row DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticDto {
    /// Display file name/path.
    pub file: String,
    /// 1-based line number.
    pub line: u32,
    /// 1-based column number.
    pub col: u32,
    /// Severity label (`error`, `warning`, `info`, `hint`).
    pub severity: &'static str,
    /// Source badge (e.g. `tinymist`, `analyzer`, `engine`).
    pub source: String,
    /// Diagnostic message.
    pub message: String,
}

impl From<&CodeDiagnostic> for DiagnosticDto {
    fn from(diag: &CodeDiagnostic) -> Self {
        let severity = match diag.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
            Severity::Hint => "hint",
        };
        let source = match &diag.origin {
            DiagnosticOrigin::Lsp(server) => server.clone(),
            DiagnosticOrigin::Analyzer => "analyzer".to_owned(),
            DiagnosticOrigin::Engine => "engine".to_owned(),
        };
        Self {
            file: diag.path.to_string_lossy().into_owned(),
            line: diag.line,
            col: diag.col,
            severity,
            source,
            message: diag.message.clone(),
        }
    }
}

/// Summary DTO for diagnostics panel & status bar badges.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct DiagnosticsSummaryDto {
    /// Error count.
    pub errors: usize,
    /// Warning count.
    pub warnings: usize,
    /// Info/hint count.
    pub others: usize,
    /// Ordered diagnostic rows.
    pub rows: Vec<DiagnosticDto>,
}

/// Presentation controller for code intelligence & diagnostics.
pub struct DiagnosticsController;

impl DiagnosticsController {
    /// Unifies LSP and internal diagnostics and maps them to [`DiagnosticsSummaryDto`].
    #[must_use]
    pub fn summarize(
        lsp_items: Vec<CodeDiagnostic>,
        internal_items: Vec<CodeDiagnostic>,
    ) -> DiagnosticsSummaryDto {
        let unified = unify_diagnostics(lsp_items, internal_items);
        let mut errors = 0;
        let mut warnings = 0;
        let mut others = 0;
        let rows = unified
            .iter()
            .map(|d| {
                match d.severity {
                    Severity::Error => errors += 1,
                    Severity::Warning => warnings += 1,
                    Severity::Info | Severity::Hint => others += 1,
                }
                DiagnosticDto::from(d)
            })
            .collect();
        DiagnosticsSummaryDto {
            errors,
            warnings,
            others,
            rows,
        }
    }
}
