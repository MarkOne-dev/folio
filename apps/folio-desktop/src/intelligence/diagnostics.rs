//! Unified diagnostics pipeline merging `Engine`, `Analyzer`, and `ExternalLsp` sources.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use folio_intelligence::infrastructure::lsp::LspDiagnosticItem;
use folio_kernel::{Diagnostic, DiagnosticSource, Severity, SourcePosition, SourceSpan};
use folio_settings::i18n::LocalizedMessage;
use gpui_kit::SharedString;

/// Normalized diagnostic entry produced by the unified pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedDiagnostic {
    pub id: String,
    pub doc_id: String,
    pub start_line: u32,
    pub start_col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub severity: Severity,
    pub source: DiagnosticSource,
    pub code: String,
    pub message: String,
}

/// Returns `true` for Folio-specific cross-document/portability rules that external
/// generic LSPs do not check and should therefore not suppress.
#[must_use]
fn is_folio_unique_rule(code: &str) -> bool {
    matches!(
        code,
        "folio.broken_link"
            | "folio.missing_asset"
            | "folio.format_mismatch"
            | "folio.non_portable_path"
    )
}

#[must_use]
const fn source_priority(source: DiagnosticSource) -> u8 {
    match source {
        DiagnosticSource::ExternalLsp => 3,
        DiagnosticSource::Engine => 2,
        DiagnosticSource::Analyzer => 1,
    }
}

#[must_use]
const fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 0,
        Severity::Warning => 1,
        Severity::Info => 2,
        Severity::Hint => 3,
    }
}

fn normalize_message(msg: &str) -> String {
    msg.trim()
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn messages_equivalent(a: &str, b: &str) -> bool {
    let na = normalize_message(a);
    let nb = normalize_message(b);
    !na.is_empty() && !nb.is_empty() && (na == nb || na.contains(&nb) || nb.contains(&na))
}

fn cols_overlap(a_start: u32, a_end: u32, b_start: u32, b_end: u32) -> bool {
    let a_hi = a_end.max(a_start);
    let b_hi = b_end.max(b_start);
    a_start <= b_hi && b_start <= a_hi
}

fn should_deduplicate(a: &UnifiedDiagnostic, b: &UnifiedDiagnostic) -> bool {
    if a.doc_id != b.doc_id || a.start_line != b.start_line {
        return false;
    }
    if a.code == b.code && a.start_col == b.start_col && messages_equivalent(&a.message, &b.message)
    {
        return true;
    }
    if a.severity == b.severity && messages_equivalent(&a.message, &b.message) {
        return true;
    }
    // If an external LSP and Engine/non-unique Analyzer rule report the same severity on
    // overlapping columns of the same line, prefer ExternalLsp without losing unique rules.
    if a.source != b.source
        && a.severity == b.severity
        && !is_folio_unique_rule(&a.code)
        && !is_folio_unique_rule(&b.code)
        && cols_overlap(a.start_col, a.end_col, b.start_col, b.end_col)
    {
        return true;
    }
    false
}

/// Normalizes, deduplicates, and sorts diagnostics from Folio's Engine/Analyzer and external LSPs.
#[must_use]
pub fn unify_diagnostics<'a, F, T>(
    folio_diags: &[Diagnostic],
    lsp_diags: &HashMap<PathBuf, Vec<(String, LspDiagnosticItem)>>,
    ws_root: Option<&Path>,
    mut source_for_doc: F,
    mut translate: T,
) -> Vec<UnifiedDiagnostic>
where
    F: FnMut(&str) -> &'a str,
    T: FnMut(&LocalizedMessage) -> SharedString,
{
    let mut all = Vec::with_capacity(folio_diags.len() + lsp_diags.len() * 2);

    for diag in folio_diags {
        let doc_id = diag.document_id().as_str().to_owned();
        let text = source_for_doc(&doc_id);
        let start: SourcePosition = diag.span().start_position(text);
        let end: SourcePosition =
            SourceSpan::new(diag.span().end(), diag.span().end()).start_position(text);
        let start_line = u32::try_from(start.line()).unwrap_or(u32::MAX);
        let start_col = u32::try_from(start.column()).unwrap_or(u32::MAX);
        let end_line = u32::try_from(end.line())
            .unwrap_or(u32::MAX)
            .max(start_line);
        let end_col = u32::try_from(end.column()).unwrap_or(u32::MAX);
        let end_col = if end_line == start_line {
            end_col.max(start_col)
        } else {
            end_col
        };
        let code = diag.code().as_str().to_owned();
        let message = translate(diag.message()).to_string();
        all.push(UnifiedDiagnostic {
            id: format!(
                "diag:{}:{}:{}:{}",
                doc_id,
                diag.span().start(),
                diag.span().end(),
                code
            ),
            doc_id,
            start_line,
            start_col,
            end_line,
            end_col,
            severity: diag.severity(),
            source: diag.source(),
            code,
            message,
        });
    }

    for (path, items) in lsp_diags {
        let rel = ws_root
            .and_then(|r| path.strip_prefix(r).ok())
            .unwrap_or(path.as_path())
            .to_string_lossy()
            .replace('\\', "/");
        for (idx, (server, item)) in items.iter().enumerate() {
            let severity = match item.severity {
                1 => Severity::Error,
                2 => Severity::Warning,
                3 => Severity::Info,
                _ => Severity::Hint,
            };
            let start_line = item.line.max(1);
            let start_col = item.col.max(1);
            let end_line = item.end_line.max(start_line);
            let end_col = if end_line == start_line {
                item.end_col.max(start_col)
            } else {
                item.end_col.max(1)
            };
            all.push(UnifiedDiagnostic {
                id: format!("lsp-diag:{rel}:{idx}:{server}"),
                doc_id: rel.clone(),
                start_line,
                start_col,
                end_line,
                end_col,
                severity,
                source: DiagnosticSource::ExternalLsp,
                code: server.clone(),
                message: item.message.clone(),
            });
        }
    }

    let mut deduped: Vec<UnifiedDiagnostic> = Vec::with_capacity(all.len());
    for candidate in all {
        if let Some(existing) = deduped
            .iter_mut()
            .find(|e| should_deduplicate(e, &candidate))
        {
            if source_priority(candidate.source) > source_priority(existing.source) {
                *existing = candidate;
            }
        } else {
            deduped.push(candidate);
        }
    }

    deduped.sort_by(|a, b| {
        severity_rank(a.severity)
            .cmp(&severity_rank(b.severity))
            .then_with(|| a.doc_id.cmp(&b.doc_id))
            .then_with(|| a.start_line.cmp(&b.start_line))
            .then_with(|| a.start_col.cmp(&b.start_col))
            .then_with(|| a.code.cmp(&b.code))
    });

    deduped
}

#[cfg(test)]
mod tests {
    use super::*;
    use folio_kernel::{DiagnosticCode, DocumentId, SourceSpan};

    fn make_folio_diag(
        doc: &str,
        span: SourceSpan,
        severity: Severity,
        source: DiagnosticSource,
        code: &'static str,
        msg: &'static str,
    ) -> Diagnostic {
        Diagnostic::new(
            DocumentId::new(doc),
            span,
            severity,
            source,
            DiagnosticCode::new(code),
            LocalizedMessage::new(msg),
        )
    }

    fn make_lsp_item(line: u32, col: u32, severity: u8, message: &str) -> LspDiagnosticItem {
        LspDiagnosticItem {
            line,
            col,
            end_line: line,
            end_col: col + 4,
            severity,
            message: message.to_owned(),
        }
    }

    #[test]
    fn unify_deduplicates_equivalent_lsp_and_engine_diagnostics() {
        let doc_text = "hello\nworld error here\n";
        let engine_diag = make_folio_diag(
            "main.typ",
            SourceSpan::new(6, 11),
            Severity::Error,
            DiagnosticSource::Engine,
            "typst.syntax",
            "unclosed delimiter",
        );
        let mut lsp = HashMap::new();
        lsp.insert(
            PathBuf::from("/ws/main.typ"),
            vec![(
                "tinymist".to_owned(),
                make_lsp_item(2, 1, 1, "unclosed delimiter"),
            )],
        );

        let unified = unify_diagnostics(
            &[engine_diag],
            &lsp,
            Some(Path::new("/ws")),
            |_| doc_text,
            |m| m.key().as_str().to_owned().into(),
        );

        assert_eq!(unified.len(), 1);
        assert_eq!(unified[0].source, DiagnosticSource::ExternalLsp);
        assert_eq!(unified[0].code, "tinymist");
        assert_eq!(unified[0].start_line, 2);
    }

    #[test]
    fn unify_preserves_unique_folio_analyzer_rules_alongside_lsp() {
        let doc_text = "# Heading\n![missing](img.png)\n";
        let analyzer_diag = make_folio_diag(
            "notes.md",
            SourceSpan::new(10, 29),
            Severity::Warning,
            DiagnosticSource::Analyzer,
            "folio.missing_asset",
            "missing asset img.png",
        );
        let mut lsp = HashMap::new();
        lsp.insert(
            PathBuf::from("/ws/notes.md"),
            vec![(
                "marksman".to_owned(),
                make_lsp_item(2, 1, 2, "broken reference"),
            )],
        );

        let unified = unify_diagnostics(
            &[analyzer_diag],
            &lsp,
            Some(Path::new("/ws")),
            |_| doc_text,
            |m| m.key().as_str().to_owned().into(),
        );

        assert_eq!(unified.len(), 2);
        assert!(unified.iter().any(|d| d.code == "folio.missing_asset"));
        assert!(unified.iter().any(|d| d.code == "marksman"));
    }
}
