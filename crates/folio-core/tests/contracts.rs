//! Integration tests for `folio-core` domain models and trait contracts.

use std::path::{Path, PathBuf};

use folio_core::folio_i18n::locales::{self, keys};
use folio_core::folio_i18n::{LocalizedMessage, Translator};
use folio_core::{
    CompiledDocument, CoreError, Diagnostic, DiagnosticCode, DiagnosticSource, DocumentEngine,
    DocumentFormat, DocumentId, DocumentSnapshot, EngineCapabilities, EngineId, ExportFormat,
    PreviewPage, RenderedContent, Severity, SourcePosition, SourceSpan, WorkspaceFileResolver,
};

struct EmptyResolver;

impl WorkspaceFileResolver for EmptyResolver {
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::DocumentNotFound(DocumentId::from_path(path)))
    }

    fn exists(&self, _path: &Path) -> bool {
        false
    }
}

struct StubEngine;

impl DocumentEngine for StubEngine {
    fn id(&self) -> &EngineId {
        static ID: EngineId = EngineId::from_static("stub");
        &ID
    }

    fn supported_formats(&self) -> &[DocumentFormat] {
        static FORMATS: [DocumentFormat; 1] = [DocumentFormat::TYPST];
        &FORMATS
    }

    fn supported_extensions(&self) -> &[&str] {
        &["typ"]
    }

    fn capabilities(&self) -> EngineCapabilities {
        EngineCapabilities {
            live_preview: true,
            export_pdf: false,
            export_svg: true,
            export_html: false,
        }
    }

    fn compile(
        &self,
        document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
    ) -> Result<CompiledDocument, CoreError> {
        if !self.supports(document.format()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }

        let page = PreviewPage::new(1, 595.0, 842.0, RenderedContent::Svg("<svg/>".to_owned()));
        Ok(CompiledDocument::new(
            document.id().clone(),
            document.revision(),
            Vec::new(),
            Vec::new(),
            vec![page],
        ))
    }

    fn export(
        &self,
        _document: &DocumentSnapshot,
        _resolver: &dyn WorkspaceFileResolver,
        _format: ExportFormat,
    ) -> Result<Vec<u8>, CoreError> {
        Err(CoreError::EngineFailure {
            engine: self.id().to_string(),
            reason: "export not implemented".to_owned(),
        })
    }
}

#[test]
fn document_format_should_detect_supported_extensions() {
    assert_eq!(
        DocumentFormat::from_path(Path::new("docs/intro.typ")),
        DocumentFormat::TYPST
    );
    assert_eq!(
        DocumentFormat::from_path(Path::new("docs/guide.mdx")),
        DocumentFormat::MARKDOWN
    );
    assert_eq!(
        DocumentFormat::from_path(Path::new("docs/spec.adoc")),
        DocumentFormat::ASCIIDOC
    );
    assert_eq!(
        DocumentFormat::from_path(Path::new("docs/data.csv")),
        DocumentFormat::UNKNOWN
    );
}

#[test]
fn document_format_should_support_custom_external_formats() {
    let custom = DocumentFormat::from_static("latex");
    assert!(!custom.is_unknown());
    assert_eq!(custom.as_str(), "latex");
}

#[test]
fn source_position_should_handle_multiline_utf8_offsets() {
    let source = "hola\náéíóú\nfin";
    let offset = source.find("fin").unwrap_or(0);

    let position = SourcePosition::from_byte_offset(source, offset);

    assert_eq!(position, SourcePosition::new(3, 1));
}

#[test]
fn source_span_should_clamp_inverted_end_offset() {
    let span = SourceSpan::new(10, 4);

    assert!(span.is_empty());
    assert_eq!(span.end(), 10);
}

#[test]
fn diagnostic_should_keep_localized_message_deferred_for_ui() {
    let diagnostic = Diagnostic::new(
        DocumentId::new("docs/guide.typ"),
        SourceSpan::new(0, 12),
        Severity::Error,
        DiagnosticSource::Analyzer,
        DiagnosticCode::from_static("folio.broken_link"),
        LocalizedMessage::new(keys::VALIDATOR_BROKEN_LINK).with_arg("target", "missing.typ"),
    );

    let en = locales::english();
    let es = locales::spanish();

    assert_eq!(
        Translator::new(&en, None).format(diagnostic.message()),
        "Broken internal link to 'missing.typ'"
    );
    assert_eq!(
        Translator::new(&es, Some(&en)).format(diagnostic.message()),
        "Enlace interno roto hacia 'missing.typ'"
    );
}

#[test]
fn stub_engine_should_compile_typst_and_reject_unsupported_format() {
    let engine = StubEngine;
    let resolver = EmptyResolver;

    let typst_doc = DocumentSnapshot::new(
        DocumentId::new("main.typ"),
        PathBuf::from("main.typ"),
        DocumentFormat::TYPST,
        1,
        "= Hello",
    );
    let compiled = engine.compile(&typst_doc, &resolver);
    assert!(compiled.is_ok());

    let unknown_doc = DocumentSnapshot::new(
        DocumentId::new("notes.txt"),
        PathBuf::from("notes.txt"),
        DocumentFormat::UNKNOWN,
        1,
        "plain",
    );
    let err = engine.compile(&unknown_doc, &resolver);
    assert!(matches!(
        err,
        Err(CoreError::UnsupportedFormat(ref format)) if format == &DocumentFormat::UNKNOWN
    ));
}

#[test]
fn severity_should_order_from_hint_to_error() {
    assert!(Severity::Hint < Severity::Info);
    assert!(Severity::Info < Severity::Warning);
    assert!(Severity::Warning < Severity::Error);
}
