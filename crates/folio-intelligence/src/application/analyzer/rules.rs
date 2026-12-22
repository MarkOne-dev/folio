//! Built-in cross-document Docs-as-Code validation rules.

use std::path::{Component, Path, PathBuf};

use folio_kernel::{
    Diagnostic, DiagnosticCode, DiagnosticRule, DiagnosticSource, DocumentFormat, DocumentSnapshot,
    Severity, SourceSpan, WorkspaceFileResolver,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;

const BROKEN_LINK_ID: &str = "folio.broken_link";
const MISSING_ASSET_ID: &str = "folio.missing_asset";
const FORMAT_MISMATCH_ID: &str = "folio.format_mismatch";
const UNCLOSED_BLOCK_ID: &str = "folio.unclosed_block";
const NON_PORTABLE_PATH_ID: &str = "folio.non_portable_path";

/// Diagnostic code emitted for broken internal file links or imports.
pub const CODE_BROKEN_LINK: DiagnosticCode = DiagnosticCode::from_static(BROKEN_LINK_ID);
/// Diagnostic code emitted for missing referenced images or assets.
pub const CODE_MISSING_ASSET: DiagnosticCode = DiagnosticCode::from_static(MISSING_ASSET_ID);
/// Diagnostic code emitted when Markdown/Typst syntax does not match the file extension.
pub const CODE_FORMAT_MISMATCH: DiagnosticCode = DiagnosticCode::from_static(FORMAT_MISMATCH_ID);
/// Diagnostic code emitted when a raw fence or centered HTML block is left unclosed.
pub const CODE_UNCLOSED_BLOCK: DiagnosticCode = DiagnosticCode::from_static(UNCLOSED_BLOCK_ID);
/// Diagnostic code emitted when a file/asset path contains Windows backslashes.
pub const CODE_NON_PORTABLE_PATH: DiagnosticCode =
    DiagnosticCode::from_static(NON_PORTABLE_PATH_ID);

/// Detects broken local file links in Markdown and `#include`/`#import` targets in Typst.
#[derive(Debug, Default)]
pub struct BrokenLinkRule;

impl DiagnosticRule for BrokenLinkRule {
    fn id(&self) -> &'static str {
        BROKEN_LINK_ID
    }

    fn applies_to(&self, format: &DocumentFormat) -> bool {
        format == &DocumentFormat::TYPST || format == &DocumentFormat::MARKDOWN
    }

    fn check(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
    ) -> Vec<Diagnostic> {
        let refs = if document.format() == &DocumentFormat::TYPST {
            let mut found = scan_quoted_calls(document.text(), "#include");
            found.extend(scan_quoted_calls(document.text(), "#import"));
            found
        } else if document.format() == &DocumentFormat::MARKDOWN {
            scan_markdown_links(document.text(), false)
        } else {
            Vec::new()
        };

        refs.into_iter()
            .filter(|item| !is_external_or_anchor(&item.target))
            .filter_map(|item| {
                let clean = strip_anchor(&item.target);
                if clean.is_empty() {
                    return None;
                }
                let target_path = resolve_relative(document.path(), clean);
                if resolver.exists(&target_path) {
                    return None;
                }
                Some(Diagnostic::new(
                    document.id().clone(),
                    item.span,
                    Severity::Error,
                    DiagnosticSource::Analyzer,
                    CODE_BROKEN_LINK,
                    LocalizedMessage::new(keys::VALIDATOR_BROKEN_LINK)
                        .with_arg("target", item.target),
                ))
            })
            .collect()
    }
}

/// Detects missing local image/asset references in Markdown and Typst documents.
#[derive(Debug, Default)]
pub struct MissingAssetRule;

impl DiagnosticRule for MissingAssetRule {
    fn id(&self) -> &'static str {
        MISSING_ASSET_ID
    }

    fn applies_to(&self, format: &DocumentFormat) -> bool {
        format == &DocumentFormat::TYPST || format == &DocumentFormat::MARKDOWN
    }

    fn check(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
    ) -> Vec<Diagnostic> {
        let refs = if document.format() == &DocumentFormat::TYPST {
            scan_quoted_calls(document.text(), "#image")
        } else if document.format() == &DocumentFormat::MARKDOWN {
            scan_markdown_links(document.text(), true)
        } else {
            Vec::new()
        };

        refs.into_iter()
            .filter(|item| !is_external_or_anchor(&item.target))
            .filter_map(|item| {
                let clean = strip_anchor(&item.target);
                if clean.is_empty() {
                    return None;
                }
                let target_path = resolve_relative(document.path(), clean);
                if resolver.exists(&target_path) {
                    return None;
                }
                Some(Diagnostic::new(
                    document.id().clone(),
                    item.span,
                    Severity::Warning,
                    DiagnosticSource::Analyzer,
                    CODE_MISSING_ASSET,
                    LocalizedMessage::new(keys::VALIDATOR_MISSING_ASSET)
                        .with_arg("path", item.target),
                ))
            })
            .collect()
    }
}

#[derive(Debug)]
struct ReferenceHit {
    target: String,
    span: SourceSpan,
}

fn is_external_or_anchor(target: &str) -> bool {
    target.starts_with("http://")
        || target.starts_with("https://")
        || target.starts_with("mailto:")
        || target.starts_with('#')
        || target.starts_with('@')
}

fn strip_anchor(target: &str) -> &str {
    target.split('#').next().unwrap_or(target).trim()
}

fn resolve_relative(doc_path: &Path, target: &str) -> PathBuf {
    let base = doc_path.parent().unwrap_or_else(|| Path::new(""));
    normalize_path(&base.join(target))
}

fn normalize_path(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

/// Scans Typst-style calls such as `#include "path.typ"` or `#image("logo.png")`.
fn scan_quoted_calls(source: &str, keyword: &str) -> Vec<ReferenceHit> {
    let mut hits = Vec::new();
    let mut cursor = 0_usize;

    while let Some(rel) = source[cursor..].find(keyword) {
        let start = cursor + rel;
        let after_kw = start + keyword.len();
        cursor = after_kw;

        let tail = source[after_kw..].trim_start_matches([' ', '\t']);
        let skipped = source[after_kw..].len() - tail.len();
        let after_ws = after_kw + skipped;

        let (inner, inner_offset) = if let Some(stripped) = tail.strip_prefix('(') {
            let trimmed = stripped.trim_start_matches([' ', '\t']);
            let pad = stripped.len() - trimmed.len();
            (trimmed, after_ws + 1 + pad)
        } else {
            (tail, after_ws)
        };

        let Some(after_quote) = inner.strip_prefix('"') else {
            continue;
        };
        let Some(end_quote) = after_quote.find('"') else {
            continue;
        };
        let target = &after_quote[..end_quote];
        let target_start = inner_offset + 1;
        let target_end = target_start + end_quote;

        hits.push(ReferenceHit {
            target: target.to_owned(),
            span: SourceSpan::new(target_start, target_end),
        });
        cursor = target_end + 1;
    }

    hits
}

/// Scans Markdown links `[text](target)` or images `![alt](target)`.
fn scan_markdown_links(source: &str, images_only: bool) -> Vec<ReferenceHit> {
    let mut hits = Vec::new();
    let mut cursor = 0_usize;

    while let Some(rel) = source[cursor..].find("](") {
        let marker = cursor + rel;
        let before = &source[..marker];
        let is_image = before
            .rfind('[')
            .is_some_and(|open| open > 0 && before.as_bytes()[open - 1] == b'!');

        let target_start = marker + 2;
        cursor = target_start;

        if is_image != images_only {
            continue;
        }

        let Some(close_rel) = source[target_start..].find(')') else {
            break;
        };
        let raw_target = source[target_start..target_start + close_rel].trim();
        let target = raw_target.split_whitespace().next().unwrap_or(raw_target);

        if !target.is_empty() {
            hits.push(ReferenceHit {
                target: target.to_owned(),
                span: SourceSpan::new(target_start, target_start + target.len()),
            });
        }
        cursor = target_start + close_rel + 1;
    }

    hits
}

/// Detects raw Typst directives inside `.md` files and Markdown syntax inside `.typ` files.
#[derive(Debug, Default)]
pub struct FormatMismatchRule;

impl DiagnosticRule for FormatMismatchRule {
    fn id(&self) -> &'static str {
        FORMAT_MISMATCH_ID
    }

    fn applies_to(&self, format: &DocumentFormat) -> bool {
        format == &DocumentFormat::MARKDOWN || format == &DocumentFormat::TYPST
    }

    fn check(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
    ) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        let text = document.text();
        let mut offset = 0;
        let mut in_fence = false;

        for line in text.split_inclusive('\n') {
            let trimmed = line.trim();
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                in_fence = !in_fence;
                offset += line.len();
                continue;
            }
            if in_fence {
                offset += line.len();
                continue;
            }

            if document.format() == &DocumentFormat::MARKDOWN {
                let looks_like_typst = trimmed.starts_with("#set page(")
                    || trimmed.starts_with("#set text(")
                    || trimmed.starts_with("#show ")
                    || trimmed.starts_with("#align(")
                    || trimmed.starts_with("#grid(")
                    || trimmed.starts_with("#import \"")
                    || trimmed.starts_with("#include \"");
                if looks_like_typst {
                    diagnostics.push(Diagnostic::new(
                        document.id().clone(),
                        SourceSpan::new(offset, offset + line.trim_end().len()),
                        Severity::Warning,
                        DiagnosticSource::Analyzer,
                        CODE_FORMAT_MISMATCH,
                        LocalizedMessage::new(keys::VALIDATOR_TYPST_IN_MARKDOWN),
                    ));
                }
            } else if document.format() == &DocumentFormat::TYPST
                && !trimmed.starts_with("//")
                && (trimmed.contains("![")
                    || trimmed.contains("**")
                    || trimmed
                        .to_ascii_lowercase()
                        .contains("<div align=\"center\">"))
            {
                diagnostics.push(Diagnostic::new(
                    document.id().clone(),
                    SourceSpan::new(offset, offset + line.trim_end().len()),
                    Severity::Warning,
                    DiagnosticSource::Analyzer,
                    CODE_FORMAT_MISMATCH,
                    LocalizedMessage::new(keys::VALIDATOR_MARKDOWN_IN_TYPST),
                ));
            }

            offset += line.len();
        }
        diagnostics
    }
}

/// Detects unclosed raw `{=typst}` / `{=html}` fences and centered HTML containers in Markdown.
#[derive(Debug, Default)]
pub struct UnclosedBlockRule;

impl DiagnosticRule for UnclosedBlockRule {
    fn id(&self) -> &'static str {
        UNCLOSED_BLOCK_ID
    }

    fn applies_to(&self, format: &DocumentFormat) -> bool {
        format == &DocumentFormat::MARKDOWN
    }

    fn check(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
    ) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        let mut offset = 0;
        let mut open_fence: Option<(char, &'static str, usize, usize)> = None;
        let mut open_center: Option<(&'static str, usize, usize)> = None;

        for line in document.text().split_inclusive('\n') {
            let trimmed = line.trim();
            let line_end = offset + line.trim_end().len();

            if let Some((fence_char, _, _, _)) = open_fence {
                if trimmed.len() >= 3 && trimmed.chars().all(|c| c == fence_char) {
                    open_fence = None;
                }
                offset += line.len();
                continue;
            }

            match trimmed {
                "```{=typst}" => open_fence = Some(('`', "```{=typst}", offset, line_end)),
                "~~~{=typst}" => open_fence = Some(('~', "~~~{=typst}", offset, line_end)),
                "```{=html}" => open_fence = Some(('`', "```{=html}", offset, line_end)),
                "~~~{=html}" => open_fence = Some(('~', "~~~{=html}", offset, line_end)),
                _ => {
                    let lower = trimmed.to_ascii_lowercase();
                    if lower.starts_with("<div") && lower.contains("align=\"center\"") {
                        open_center = Some(("<div align=\"center\">", offset, line_end));
                    } else if lower == "<center>" {
                        open_center = Some(("<center>", offset, line_end));
                    } else if lower == "</div>" || lower == "</center>" {
                        open_center = None;
                    }
                }
            }
            offset += line.len();
        }

        if let Some((_, label, start, end)) = open_fence {
            diagnostics.push(Diagnostic::new(
                document.id().clone(),
                SourceSpan::new(start, end),
                Severity::Warning,
                DiagnosticSource::Analyzer,
                CODE_UNCLOSED_BLOCK,
                LocalizedMessage::new(keys::VALIDATOR_UNCLOSED_BLOCK).with_arg("block", label),
            ));
        }
        if let Some((label, start, end)) = open_center {
            diagnostics.push(Diagnostic::new(
                document.id().clone(),
                SourceSpan::new(start, end),
                Severity::Warning,
                DiagnosticSource::Analyzer,
                CODE_UNCLOSED_BLOCK,
                LocalizedMessage::new(keys::VALIDATOR_UNCLOSED_BLOCK).with_arg("block", label),
            ));
        }
        diagnostics
    }
}

/// Detects non-portable Windows backslashes (`\`) inside local asset/link paths.
#[derive(Debug, Default)]
pub struct PortablePathRule;

impl DiagnosticRule for PortablePathRule {
    fn id(&self) -> &'static str {
        NON_PORTABLE_PATH_ID
    }

    fn applies_to(&self, format: &DocumentFormat) -> bool {
        format == &DocumentFormat::MARKDOWN || format == &DocumentFormat::TYPST
    }

    fn check(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
    ) -> Vec<Diagnostic> {
        let refs = if document.format() == &DocumentFormat::TYPST {
            let mut found = scan_quoted_calls(document.text(), "#image");
            found.extend(scan_quoted_calls(document.text(), "#include"));
            found.extend(scan_quoted_calls(document.text(), "#import"));
            found
        } else {
            let mut found = scan_markdown_links(document.text(), true);
            found.extend(scan_markdown_links(document.text(), false));
            found
        };

        refs.into_iter()
            .filter(|item| !is_external_or_anchor(&item.target) && item.target.contains('\\'))
            .map(|item| {
                Diagnostic::new(
                    document.id().clone(),
                    item.span,
                    Severity::Warning,
                    DiagnosticSource::Analyzer,
                    CODE_NON_PORTABLE_PATH,
                    LocalizedMessage::new(keys::VALIDATOR_NON_PORTABLE_PATH)
                        .with_arg("path", item.target),
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folio_kernel::{CoreError, DocumentId};

    struct EmptyResolver;
    impl WorkspaceFileResolver for EmptyResolver {
        fn exists(&self, _path: &Path) -> bool {
            true
        }
        fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, CoreError> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn format_mismatch_should_flag_raw_typst_in_markdown_and_markdown_in_typst() {
        let md = DocumentSnapshot::new(
            DocumentId::new("a"),
            PathBuf::from("a.md"),
            DocumentFormat::MARKDOWN,
            0,
            "# Title\n#set page(width: auto)\n```{=typst}\n#grid(columns: 2)\n```\n",
        );
        let diags = FormatMismatchRule.check(&md, &EmptyResolver);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code(), &CODE_FORMAT_MISMATCH);

        let typ = DocumentSnapshot::new(
            DocumentId::new("b"),
            PathBuf::from("b.typ"),
            DocumentFormat::TYPST,
            0,
            "= Heading\n**bold** text\n// **ignored comment**\n",
        );
        let diags = FormatMismatchRule.check(&typ, &EmptyResolver);
        assert_eq!(diags.len(), 1);
    }

    #[test]
    fn unclosed_block_should_flag_missing_closing_fence_or_div() {
        let md = DocumentSnapshot::new(
            DocumentId::new("a"),
            PathBuf::from("a.md"),
            DocumentFormat::MARKDOWN,
            0,
            "<div align=\"center\">\n# Title\n",
        );
        let diags = UnclosedBlockRule.check(&md, &EmptyResolver);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code(), &CODE_UNCLOSED_BLOCK);
    }

    #[test]
    fn portable_path_should_flag_windows_backslashes() {
        let md = DocumentSnapshot::new(
            DocumentId::new("a"),
            PathBuf::from("a.md"),
            DocumentFormat::MARKDOWN,
            0,
            "![logo](assets\\logo.png)\n",
        );
        let diags = PortablePathRule.check(&md, &EmptyResolver);
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code(), &CODE_NON_PORTABLE_PATH);
    }
}
