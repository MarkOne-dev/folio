//! Application layer: Diagnostic unification, deduplication & analyzer pipeline.

pub mod analyzer;

use std::collections::HashSet;

use crate::domain::{CodeDiagnostic, DiagnosticOrigin};

/// Unifies diagnostics from external LSP servers and internal `folio-analyzer`/engine sources,
/// deduplicating equivalent `(path, line, normalized_message)` entries while preserving unique
/// cross-document analyzer rules, sorted by severity (errors first) then path and line.
#[must_use]
pub fn unify_diagnostics(
    lsp_items: Vec<CodeDiagnostic>,
    internal_items: Vec<CodeDiagnostic>,
) -> Vec<CodeDiagnostic> {
    let mut seen: HashSet<(String, u32, String)> = HashSet::new();
    let mut out = Vec::with_capacity(lsp_items.len() + internal_items.len());

    for item in lsp_items {
        let key = (
            item.path.to_string_lossy().into_owned(),
            item.line,
            item.message.trim().to_ascii_lowercase(),
        );
        if seen.insert(key) {
            out.push(item);
        }
    }

    for item in internal_items {
        let key = (
            item.path.to_string_lossy().into_owned(),
            item.line,
            item.message.trim().to_ascii_lowercase(),
        );
        let is_analyzer = matches!(item.origin, DiagnosticOrigin::Analyzer);
        if is_analyzer || seen.insert(key) {
            out.push(item);
        }
    }

    out.sort_by(|a, b| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| a.path.cmp(&b.path))
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.col.cmp(&b.col))
    });
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use folio_kernel::Severity;

    use super::*;

    #[test]
    fn unify_deduplicates_lsp_and_engine_but_keeps_analyzer_rules() {
        let path = PathBuf::from("doc.typ");
        let lsp = vec![CodeDiagnostic {
            path: path.clone(),
            line: 3,
            col: 1,
            end_line: 3,
            end_col: 5,
            severity: Severity::Error,
            message: "Unknown variable".to_owned(),
            origin: DiagnosticOrigin::Lsp("tinymist".to_owned()),
            code: None,
        }];
        let internal = vec![
            CodeDiagnostic {
                path: path.clone(),
                line: 3,
                col: 1,
                end_line: 3,
                end_col: 5,
                severity: Severity::Error,
                message: "unknown variable".to_owned(),
                origin: DiagnosticOrigin::Engine,
                code: None,
            },
            CodeDiagnostic {
                path,
                line: 10,
                col: 1,
                end_line: 10,
                end_col: 12,
                severity: Severity::Warning,
                message: "Broken cross-document link".to_owned(),
                origin: DiagnosticOrigin::Analyzer,
                code: Some("broken-link".to_owned()),
            },
        ];

        let unified = unify_diagnostics(lsp, internal);
        assert_eq!(unified.len(), 2);
        assert_eq!(unified[0].severity, Severity::Error);
        assert_eq!(unified[1].origin, DiagnosticOrigin::Analyzer);
    }
}
