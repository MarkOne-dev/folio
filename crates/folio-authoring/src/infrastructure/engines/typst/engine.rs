use folio_kernel::{
    CompiledDocument, CoreError, Diagnostic, DiagnosticCode, DiagnosticSource, DocumentEngine,
    DocumentFormat, DocumentId, DocumentSnapshot, EngineCapabilities, EngineId, ExportFormat,
    PreviewPage, RenderedContent, Severity, SourceSpan, WorkspaceFileResolver,
};
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use typst::WorldExt;
use typst::diag::{Severity as TypstSeverity, SourceDiagnostic};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;
use typst_svg::SvgOptions;

use super::FolioTypstWorld;

/// Static engine identifier for Typst.
pub const TYPST_ENGINE_ID: EngineId = EngineId::from_static("typst");

const CODE_TYPST_ERROR: DiagnosticCode = DiagnosticCode::from_static("typst.error");
const CODE_TYPST_WARNING: DiagnosticCode = DiagnosticCode::from_static("typst.warning");

/// Embedded Typst engine implementing [`DocumentEngine`].
#[derive(Debug, Default)]
pub struct TypstEngine;

impl TypstEngine {
    /// Creates a new embedded Typst engine instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl DocumentEngine for TypstEngine {
    fn id(&self) -> &EngineId {
        static ID: EngineId = EngineId::from_static("typst");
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
            export_pdf: true,
            export_svg: true,
            export_html: false,
        }
    }

    fn compile(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
    ) -> Result<CompiledDocument, CoreError> {
        if !self.supports(document.format()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }

        let world = FolioTypstWorld::new(document, resolver)?;
        let warned = typst::compile::<PagedDocument>(&world);

        let mut diagnostics: Vec<Diagnostic> = warned
            .warnings
            .iter()
            .map(|diag| map_diagnostic(&world, document.id(), diag))
            .collect();

        let pages = match warned.output {
            Ok(paged) => paged
                .pages()
                .iter()
                .enumerate()
                .map(|(idx, page)| {
                    let frame = &page.frame;
                    PreviewPage::new(
                        idx + 1,
                        frame.width().to_pt(),
                        frame.height().to_pt(),
                        RenderedContent::Svg(typst_svg::svg(page, &SvgOptions::default())),
                    )
                })
                .collect(),
            Err(errors) => {
                diagnostics.extend(
                    errors
                        .iter()
                        .map(|diag| map_diagnostic(&world, document.id(), diag)),
                );
                Vec::new()
            }
        };

        Ok(CompiledDocument::new(
            document.id().clone(),
            document.revision(),
            Vec::new(),
            diagnostics,
            pages,
        ))
    }

    fn export(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
        format: ExportFormat,
    ) -> Result<Vec<u8>, CoreError> {
        if !self.supports(document.format()) {
            return Err(CoreError::UnsupportedFormat(document.format().clone()));
        }

        let world = FolioTypstWorld::new(document, resolver)?;
        let warned = typst::compile::<PagedDocument>(&world);
        let paged = warned.output.map_err(|errors| CoreError::EngineFailure {
            engine: "typst".to_owned(),
            reason: errors
                .iter()
                .map(|e| e.message.as_str())
                .collect::<Vec<_>>()
                .join("; "),
        })?;

        match format {
            ExportFormat::Pdf => typst_pdf::pdf(&paged, &PdfOptions::default()).map_err(|errors| {
                CoreError::EngineFailure {
                    engine: "typst".to_owned(),
                    reason: errors
                        .iter()
                        .map(|e| e.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; "),
                }
            }),
            ExportFormat::Svg => {
                let Some(first) = paged.pages().first() else {
                    return Err(CoreError::EngineFailure {
                        engine: "typst".to_owned(),
                        reason: "document produced no pages".to_owned(),
                    });
                };
                Ok(typst_svg::svg(first, &SvgOptions::default()).into_bytes())
            }
            ExportFormat::Html => Err(CoreError::EngineFailure {
                engine: "typst".to_owned(),
                reason: "HTML export is not yet enabled".to_owned(),
            }),
        }
    }
}

pub(crate) fn map_diagnostic(
    world: &FolioTypstWorld<'_>,
    fallback_doc_id: &DocumentId,
    diag: &SourceDiagnostic,
) -> Diagnostic {
    let (doc_id, span) = diag.span.id().map_or_else(
        || (fallback_doc_id.clone(), SourceSpan::new(0, 0)),
        |file_id| {
            let range = world.range(diag.span).map_or_else(
                || SourceSpan::new(0, 0),
                |r| SourceSpan::new(r.start, r.end),
            );
            let rel = file_id.vpath().get_with_slash().trim_start_matches('/');
            (DocumentId::new(rel), range)
        },
    );

    let (severity, code) = match diag.severity {
        TypstSeverity::Error => (Severity::Error, CODE_TYPST_ERROR),
        TypstSeverity::Warning => (Severity::Warning, CODE_TYPST_WARNING),
    };

    let message = LocalizedMessage::new(keys::ENGINE_COMPILE_FAILED)
        .with_arg("engine", "Typst")
        .with_arg("reason", diag.message.to_string());

    Diagnostic::new(
        doc_id,
        span,
        severity,
        DiagnosticSource::Engine,
        code,
        message,
    )
}
