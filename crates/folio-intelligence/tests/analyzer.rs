//! Integration tests for `folio-analyzer` pipeline, cache, and built-in rules.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use folio_intelligence::analyzer::{
    CODE_BROKEN_LINK, CODE_MISSING_ASSET, DiagnosticStore, default_analyzer,
};
use folio_kernel::{
    Analyzer, CoreError, Diagnostic, DiagnosticCode, DiagnosticSource, DocumentFormat, DocumentId,
    DocumentSnapshot, Severity, SourceSpan, WorkspaceFileResolver,
};
use folio_settings::i18n::{LocalizedMessage, Translator, locales};

struct MemoryResolver {
    files: BTreeSet<PathBuf>,
}

impl MemoryResolver {
    fn new(paths: &[&str]) -> Self {
        Self {
            files: paths.iter().map(PathBuf::from).collect(),
        }
    }
}

impl WorkspaceFileResolver for MemoryResolver {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::DocumentNotFound(DocumentId::from_path(path)))
    }

    fn exists(&self, path: &Path) -> bool {
        self.files.contains(path)
    }
}

#[test]
fn analyzer_should_detect_broken_typst_includes_and_missing_images() {
    let resolver = MemoryResolver::new(&["docs/existing.typ", "assets/logo.png"]);
    let source = r#"
#import "@preview/cetz:0.3.2": canvas
#include "existing.typ"
#include "missing.typ"
#image("../assets/logo.png")
#image("../assets/absent.png")
"#;
    let doc = DocumentSnapshot::new(
        DocumentId::new("docs/guide.typ"),
        PathBuf::from("docs/guide.typ"),
        DocumentFormat::TYPST,
        1,
        source,
    );

    let analyzer = default_analyzer();
    let diagnostics = analyzer.analyze(&doc, &resolver, &[]);

    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0].code(), &CODE_BROKEN_LINK);
    assert_eq!(diagnostics[0].severity(), Severity::Error);
    assert_eq!(diagnostics[1].code(), &CODE_MISSING_ASSET);
    assert_eq!(diagnostics[1].severity(), Severity::Warning);

    let es = locales::spanish();
    let en = locales::english();
    assert_eq!(
        Translator::new(&es, Some(&en)).format(diagnostics[0].message()),
        "Enlace interno roto hacia 'missing.typ'"
    );
}

#[test]
fn analyzer_should_detect_broken_markdown_links_and_ignore_external_urls() {
    let resolver = MemoryResolver::new(&["docs/ok.md"]);
    let source = r"
See [ok](ok.md), [web](https://example.com), [sec](#intro), and [gone](missing.md).
![missing diagram](diagram.svg)
";
    let doc = DocumentSnapshot::new(
        DocumentId::new("docs/index.md"),
        PathBuf::from("docs/index.md"),
        DocumentFormat::MARKDOWN,
        1,
        source,
    );

    let diagnostics = default_analyzer().analyze(&doc, &resolver, &[]);

    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0].code(), &CODE_BROKEN_LINK);
    assert_eq!(diagnostics[1].code(), &CODE_MISSING_ASSET);
}

#[test]
fn analyzer_should_merge_and_sort_engine_and_rule_diagnostics() {
    let resolver = MemoryResolver::new(&[]);
    let doc = DocumentSnapshot::new(
        DocumentId::new("main.typ"),
        PathBuf::from("main.typ"),
        DocumentFormat::TYPST,
        1,
        "#include \"missing.typ\"",
    );
    let engine_warning = Diagnostic::new(
        doc.id().clone(),
        SourceSpan::new(0, 5),
        Severity::Warning,
        DiagnosticSource::Engine,
        DiagnosticCode::from_static("typst.warning"),
        LocalizedMessage::new("engine.compile_failed.message"),
    );

    let diagnostics = default_analyzer().analyze(&doc, &resolver, &[engine_warning]);

    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0].severity(), Severity::Error);
    assert_eq!(diagnostics[1].severity(), Severity::Warning);
}

#[test]
fn diagnostic_store_should_reject_stale_revisions_and_count_by_severity() {
    let mut store = DiagnosticStore::new();
    let doc_id = DocumentId::new("main.typ");
    let error = Diagnostic::new(
        doc_id.clone(),
        SourceSpan::new(0, 1),
        Severity::Error,
        DiagnosticSource::Analyzer,
        CODE_BROKEN_LINK,
        LocalizedMessage::new("validator.broken_link.message"),
    );

    assert!(store.update(doc_id.clone(), 2, vec![error]));
    assert!(!store.update(doc_id.clone(), 1, vec![]));
    assert_eq!(store.revision(&doc_id), Some(2));
    assert_eq!(store.count_at_least(Severity::Error), 1);
    assert_eq!(store.count_at_least(Severity::Warning), 1);
}
