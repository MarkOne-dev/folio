//! Multi-file Typst & Markdown bundle composition for paginated PDF preview and export.

mod markdown;
mod paths;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use super::super::pdf_rasterizer::{
    PdfOutlineItem, PdfPageTextLayer, TempPdfFile, extract_pdf_outline,
    extract_pdf_page_text_layer, inspect_pdf_page_count, rasterize_pdf_page_png,
};
use folio_kernel::{
    CompiledDocument, CoreError, Diagnostic, DiagnosticCode, DiagnosticSource, DocumentEngine,
    DocumentFormat, DocumentId, DocumentSnapshot, ExportFormat, Severity, SourceSpan,
    WorkspaceFileResolver,
};
use folio_settings::i18n::LocalizedMessage;

pub use self::markdown::markdown_to_typst;
use self::markdown::markdown_to_typst_with_resolver;
use self::paths::rebase_typst_paths;

/// Standard paper dimensions supported by Folio PDF Studio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PaperSize {
    /// ISO A4 (`210mm × 297mm`).
    #[default]
    A4,
    /// US Letter (`8.5in × 11in`).
    Letter,
    /// US Legal (`8.5in × 14in`).
    Legal,
}

impl PaperSize {
    /// Typst `paper` identifier.
    #[must_use]
    pub const fn typst_name(self) -> &'static str {
        match self {
            Self::A4 => "a4",
            Self::Letter => "us-letter",
            Self::Legal => "us-legal",
        }
    }

    /// Aspect ratio (`width / height`) in portrait orientation.
    #[must_use]
    pub const fn portrait_aspect(self) -> f32 {
        match self {
            Self::A4 => 210.0 / 297.0,
            Self::Letter => 8.5 / 11.0,
            Self::Legal => 8.5 / 14.0,
        }
    }
}

/// Page orientation for PDF layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PageOrientation {
    /// Taller than wide.
    #[default]
    Portrait,
    /// Wider than tall.
    Landscape,
}

/// Page margin preset for PDF layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MarginPreset {
    /// Balanced margins (`2.2cm`).
    #[default]
    Normal,
    /// Compact margins (`1.4cm`).
    Narrow,
    /// Generous margins (`3.0cm`).
    Wide,
}

impl MarginPreset {
    /// Typst margin value.
    #[must_use]
    pub const fn typst_margin(self) -> &'static str {
        match self {
            Self::Normal => "2.2cm",
            Self::Narrow => "1.4cm",
            Self::Wide => "3.0cm",
        }
    }
}

/// Visual heading preset for Typst PDF builds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HeadingStyle {
    /// Unnumbered clean headings.
    Clean,
    /// Hierarchical numbering (`1.1 Title`).
    #[default]
    Numbered,
    /// Accent underline rule beneath headings.
    Underlined,
    /// Editorial uppercase/accent tracking style.
    Editorial,
}

impl HeadingStyle {
    /// Stable serialized key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clean => "clean",
            Self::Numbered => "numbered",
            Self::Underlined => "underlined",
            Self::Editorial => "editorial",
        }
    }

    /// Parses a heading style key, defaulting to [`HeadingStyle::Numbered`].
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "clean" => Self::Clean,
            "underlined" => Self::Underlined,
            "editorial" => Self::Editorial,
            _ => Self::Numbered,
        }
    }
}

/// Visual box/callout preset for Typst PDF builds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CalloutStyle {
    /// Thick accent bar on the left side.
    #[default]
    LeftBar,
    /// Soft tinted fill using the accent color.
    SoftTint,
    /// Clean 1pt border box.
    Bordered,
    /// Classic academic top and bottom horizontal rules.
    ClassicRule,
}

impl CalloutStyle {
    /// Stable serialized key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LeftBar => "left_bar",
            Self::SoftTint => "soft_tint",
            Self::Bordered => "bordered",
            Self::ClassicRule => "classic_rule",
        }
    }

    /// Parses a callout style key, defaulting to [`CalloutStyle::LeftBar`].
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "soft_tint" => Self::SoftTint,
            "bordered" => Self::Bordered,
            "classic_rule" => Self::ClassicRule,
            _ => Self::LeftBar,
        }
    }
}

/// Layout and assembly configuration for a multi-file PDF build.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfBundleConfig {
    /// Target paper size.
    pub paper: PaperSize,
    /// Page orientation.
    pub orientation: PageOrientation,
    /// Page margin preset.
    pub margin: MarginPreset,
    /// Insert a page break between consecutive input files.
    pub page_break_between_files: bool,
    /// Render page numbers in the footer (`1 / N`).
    pub show_page_numbers: bool,
    /// Insert an automatic table of contents (`#outline()`) at the beginning.
    pub include_toc: bool,
    /// Optional Typst font family override (uses Typst default when `None`).
    pub font_family: Option<String>,
    /// Base text size in tenths of a point (e.g., `105` = `10.5pt`).
    pub font_size_tenths: u16,
    /// Paragraph line leading in hundredths of `em` (e.g., `65` = `0.65em`).
    pub leading_hundredths: u16,
    /// Justify paragraph text.
    pub justify: bool,
    /// Hex accent color (e.g., `#2563EB`).
    pub accent_color: String,
    /// Hex body text color (e.g., `#18181B`).
    pub text_color: String,
    /// Heading visual preset.
    pub heading_style: HeadingStyle,
    /// Callout/box visual preset.
    pub callout_style: CalloutStyle,
    /// Render a subtle running header on content pages.
    pub show_header: bool,
}

impl Default for PdfBundleConfig {
    fn default() -> Self {
        Self {
            paper: PaperSize::A4,
            orientation: PageOrientation::Portrait,
            margin: MarginPreset::Normal,
            page_break_between_files: true,
            show_page_numbers: true,
            include_toc: false,
            font_family: None,
            font_size_tenths: 105,
            leading_hundredths: 65,
            justify: false,
            accent_color: "#2563EB".to_owned(),
            text_color: "#18181B".to_owned(),
            heading_style: HeadingStyle::Numbered,
            callout_style: CalloutStyle::LeftBar,
            show_header: false,
        }
    }
}

/// A single ordered source file included in a PDF bundle build.
#[derive(Debug, Clone)]
pub struct BundleInputFile {
    /// Workspace-relative file path.
    pub relative_path: PathBuf,
    /// Current document text (including unsaved editor edits).
    pub content: String,
    /// `true` for Markdown/hybrid files, `false` for native Typst files.
    pub is_markdown: bool,
}

/// Output of a PDF bundle compilation (paginated SVG preview + diagnostics).
#[derive(Debug)]
pub struct CompiledPdfBundle {
    /// Compiled pages ready for paginated SVG display.
    pub compiled: CompiledDocument,
    /// Diagnostics emitted during Typst compilation.
    pub diagnostics: Vec<Diagnostic>,
    /// Combined Typst source used to build the bundle.
    pub typst_source: String,
}

/// Ordered item inside a multi-file PDF bundle.
#[derive(Debug, Clone)]
pub enum BundleItem {
    /// Source Markdown or Typst file.
    File(BundleInputFile),
    /// Auto-generated table of contents (`#outline(indent: auto)`).
    TableOfContents,
}

/// Composes an ordered list of Markdown and Typst files into a single Typst document.
#[must_use]
pub fn compose_bundle_typst(files: &[BundleInputFile], config: &PdfBundleConfig) -> String {
    let items: Vec<BundleItem> = files.iter().cloned().map(BundleItem::File).collect();
    compose_bundle_items_with_resolver(&items, config, None)
}

fn compose_bundle_items_with_resolver(
    items: &[BundleItem],
    config: &PdfBundleConfig,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let mut out = String::new();
    emit_bundle_preamble(&mut out, config);

    let has_explicit_toc = items.iter().any(|item| match item {
        BundleItem::TableOfContents => true,
        BundleItem::File(file) if !file.is_markdown => file.content.lines().any(|line| {
            let trimmed = line.trim();
            trimmed.starts_with("#outline") || trimmed.starts_with("outline(")
        }),
        BundleItem::File(_) => false,
    });
    if config.include_toc && !has_explicit_toc {
        out.push_str("#outline(indent: auto)\n#pagebreak(weak: true)\n\n");
    }

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 && config.page_break_between_files {
            out.push_str("\n#pagebreak(weak: true)\n\n");
        }
        match item {
            BundleItem::TableOfContents => {
                out.push_str("#outline(indent: auto)\n");
            }
            BundleItem::File(file) => {
                let doc_dir = file.relative_path.parent();
                if file.is_markdown {
                    out.push_str(&markdown_to_typst_with_resolver(
                        &file.content,
                        doc_dir,
                        resolver,
                    ));
                } else {
                    out.push_str(&rebase_typst_paths(&file.content, doc_dir, resolver));
                }
            }
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }

    out
}

fn emit_bundle_preamble(out: &mut String, config: &PdfBundleConfig) {
    let flipped = config.orientation == PageOrientation::Landscape;
    let numbering = if config.show_page_numbers {
        "\"1 / 1\""
    } else {
        "none"
    };

    let size_pt = f32::from(config.font_size_tenths.clamp(70, 200)) / 10.0;
    let leading_em = f32::from(config.leading_hundredths.clamp(40, 150)) / 100.0;
    let header_arg = if config.show_header {
        ", header: align(right)[#text(size: 8.5pt, fill: luma(130))[Folio Document]]"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "#set page(paper: \"{}\", flipped: {flipped}, margin: {}, numbering: {numbering}{header_arg})",
        config.paper.typst_name(),
        config.margin.typst_margin(),
    );
    let text_fill = sanitize_hex_color(&config.text_color, "#18181B");
    let accent_fill = sanitize_hex_color(&config.accent_color, "#2563EB");
    if let Some(family) = config.font_family.as_deref().filter(|s| !s.is_empty()) {
        let escaped = family.replace('\\', "\\\\").replace('"', "\\\"");
        let _ = writeln!(
            out,
            "#set text(font: \"{escaped}\", size: {size_pt}pt, fill: rgb(\"{text_fill}\"))"
        );
    } else {
        let _ = writeln!(
            out,
            "#set text(size: {size_pt}pt, fill: rgb(\"{text_fill}\"))"
        );
    }
    let _ = writeln!(
        out,
        "#set par(leading: {leading_em:.2}em, justify: {})",
        config.justify
    );
    match config.heading_style {
        HeadingStyle::Clean => {
            out.push_str("#set heading(numbering: none)\n");
        }
        HeadingStyle::Numbered => {
            out.push_str("#set heading(numbering: \"1.1\")\n");
            let _ = writeln!(
                out,
                "#show heading: it => block(below: 0.7em)[#text(fill: rgb(\"{accent_fill}\"))[#it]]"
            );
        }
        HeadingStyle::Underlined => {
            out.push_str("#set heading(numbering: \"1.1\")\n");
            let _ = writeln!(
                out,
                "#show heading.where(level: 1): it => block(below: 0.8em)[#text(fill: rgb(\"{accent_fill}\"))[#it]#v(-0.4em)#line(length: 100%, stroke: 0.75pt + rgb(\"{accent_fill}\"))]"
            );
        }
        HeadingStyle::Editorial => {
            out.push_str("#set heading(numbering: none)\n");
            let _ = writeln!(
                out,
                "#show heading.where(level: 1): it => block(below: 0.9em)[#text(tracking: 0.06em, fill: rgb(\"{accent_fill}\"))[#upper(it.body)]]"
            );
        }
    }
    out.push('\n');
}

fn sanitize_hex_color<'a>(raw: &'a str, fallback: &'static str) -> &'a str {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or("");
    if (hex.len() == 6 || hex.len() == 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        trimmed
    } else {
        fallback
    }
}

/// Compiled Typst PDF retained on disk for lazy on-demand single-page rasterization.
#[derive(Debug)]
pub struct CompiledPdfDocument {
    pdf_file: Option<Arc<TempPdfFile>>,
    page_count: usize,
    /// Diagnostics emitted during compilation.
    pub diagnostics: Vec<Diagnostic>,
    /// Combined Typst source used for line-level error reporting.
    pub typst_source: String,
}

impl CompiledPdfDocument {
    /// Returns the total number of compiled pages.
    #[must_use]
    pub const fn page_count(&self) -> usize {
        self.page_count
    }

    /// Rasterizes a single page (`0`-indexed) at `dpi` as PNG bytes on demand.
    #[must_use]
    pub fn render_page_png(&self, page_index: usize, dpi: u16) -> Option<Vec<u8>> {
        let pdf = self.pdf_file.as_ref()?;
        rasterize_pdf_page_png(pdf.path(), page_index, dpi).ok()
    }

    /// Extracts selectable word bounding boxes for a single page (`0`-indexed).
    #[must_use]
    pub fn extract_page_text_layer(&self, page_index: usize) -> Option<PdfPageTextLayer> {
        let pdf = self.pdf_file.as_ref()?;
        extract_pdf_page_text_layer(pdf.path(), page_index).ok()
    }

    /// Extracts the PDF's hierarchical bookmark/outline tree, if present.
    #[must_use]
    pub fn extract_outline(&self) -> Vec<PdfOutlineItem> {
        let Some(pdf) = self.pdf_file.as_ref() else {
            return Vec::new();
        };
        extract_pdf_outline(pdf.path())
    }
}

/// Compiles a multi-file PDF bundle into a lazy [`CompiledPdfDocument`] for virtualized previews.
///
/// # Errors
///
/// Returns [`CoreError`] if Typst compilation fails.
pub fn compile_bundle_document(
    engine: &dyn DocumentEngine,
    files: &[BundleInputFile],
    config: &PdfBundleConfig,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<CompiledPdfDocument, CoreError> {
    let items: Vec<BundleItem> = files.iter().cloned().map(BundleItem::File).collect();
    compile_bundle_items(engine, &items, config, resolver)
}

/// Compiles any [`DocumentSnapshot`] with any [`DocumentEngine`] into a lazy [`CompiledPdfDocument`].
///
/// # Errors
///
/// Returns [`CoreError`] if temporary PDF staging or page inspection fails.
pub fn compile_snapshot_to_pdf_document(
    engine: &dyn DocumentEngine,
    snapshot: &DocumentSnapshot,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<CompiledPdfDocument, CoreError> {
    let source = snapshot.text().to_owned();
    match engine.export(snapshot, resolver, ExportFormat::Pdf) {
        Ok(pdf_bytes) => {
            let pdf_file = Arc::new(TempPdfFile::from_bytes(&pdf_bytes)?);
            let page_count = inspect_pdf_page_count(pdf_file.path())?;
            Ok(CompiledPdfDocument {
                pdf_file: Some(pdf_file),
                page_count,
                diagnostics: Vec::new(),
                typst_source: source,
            })
        }
        Err(export_err) => {
            let diagnostics = vec![Diagnostic::new(
                snapshot.id().clone(),
                SourceSpan::new(0, 0),
                Severity::Error,
                DiagnosticSource::Engine,
                DiagnosticCode::from_static("engine.export_error"),
                LocalizedMessage::new(export_err.to_string()),
            )];
            Ok(CompiledPdfDocument {
                pdf_file: None,
                page_count: 0,
                diagnostics,
                typst_source: source,
            })
        }
    }
}

/// Compiles an ordered list of [`BundleItem`]s (files and optional TOC) into a lazy [`CompiledPdfDocument`].
///
/// # Errors
///
/// Returns [`CoreError`] if Typst compilation fails.
pub fn compile_bundle_items(
    engine: &dyn DocumentEngine,
    items: &[BundleItem],
    config: &PdfBundleConfig,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<CompiledPdfDocument, CoreError> {
    let typst_source = compose_bundle_items_with_resolver(items, config, Some(resolver));
    let snapshot = DocumentSnapshot::new(
        DocumentId::new("__folio_pdf_bundle__"),
        PathBuf::from("__folio_pdf_bundle__.typ"),
        DocumentFormat::TYPST,
        0,
        typst_source,
    );
    compile_snapshot_to_pdf_document(engine, &snapshot, resolver)
}

/// Compiles a multi-file PDF bundle into paginated SVG preview pages.
///
/// # Errors
///
/// Returns [`CoreError`] if Typst fails to compile the composed bundle.
pub fn compile_bundle_preview(
    engine: &dyn DocumentEngine,
    files: &[BundleInputFile],
    config: &PdfBundleConfig,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<CompiledPdfBundle, CoreError> {
    let items: Vec<BundleItem> = files.iter().cloned().map(BundleItem::File).collect();
    let typst_source = compose_bundle_items_with_resolver(&items, config, Some(resolver));
    let snapshot = DocumentSnapshot::new(
        DocumentId::new("__folio_pdf_bundle__"),
        PathBuf::from("__folio_pdf_bundle__.typ"),
        DocumentFormat::TYPST,
        0,
        typst_source.clone(),
    );
    let compiled = engine.compile(&snapshot, resolver)?;
    let diagnostics = compiled.diagnostics().to_vec();
    Ok(CompiledPdfBundle {
        compiled,
        diagnostics,
        typst_source,
    })
}

/// Exports a multi-file PDF bundle directly to PDF bytes.
///
/// # Errors
///
/// Returns [`CoreError`] if Typst compilation or PDF generation fails.
pub fn export_bundle_pdf(
    engine: &dyn DocumentEngine,
    files: &[BundleInputFile],
    config: &PdfBundleConfig,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<Vec<u8>, CoreError> {
    let items: Vec<BundleItem> = files.iter().cloned().map(BundleItem::File).collect();
    export_bundle_items_pdf(engine, &items, config, resolver)
}

/// Exports an ordered list of [`BundleItem`]s directly to PDF bytes.
///
/// # Errors
///
/// Returns [`CoreError`] if Typst compilation or PDF generation fails.
pub fn export_bundle_items_pdf(
    engine: &dyn DocumentEngine,
    items: &[BundleItem],
    config: &PdfBundleConfig,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<Vec<u8>, CoreError> {
    let typst_source = compose_bundle_items_with_resolver(items, config, Some(resolver));
    let snapshot = DocumentSnapshot::new(
        DocumentId::new("__folio_pdf_bundle__"),
        PathBuf::from("__folio_pdf_bundle__.typ"),
        DocumentFormat::TYPST,
        0,
        typst_source,
    );
    engine.export(&snapshot, resolver, ExportFormat::Pdf)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn converts_markdown_headings_tables_and_typst_blocks() {
        let md = "\
<div align=\"center\">
<img src=\"../assets/logo.png\" width=\"150px\">

# Title
</div>

**Bold** and *italic* with `code` and $100.

| Col A | Col B |
| :--- | :--- |
| 1 | 2 |

```{=typst}
#v(0.5em)
```
";
        let typst = markdown_to_typst(md, Some(Path::new("chapters")));
        assert!(typst.contains("#align(center)["));
        assert!(typst.contains("#image(\"assets/logo.png\", width: 150pt)"));
        assert!(typst.contains("= Title"));
        assert!(typst.contains("#strong[Bold] and #emph[italic] with `code` and \\$100."));
        assert!(typst.contains("#table(columns: 2"));
        let md_img = markdown_to_typst(
            "![Alt](assets/diagram.png \"Diagram Title\"){width=60%}",
            None,
        );
        assert!(md_img.contains("#image(\"assets/diagram.png\", width: 60%)"));
    }

    #[test]
    fn composes_ordered_bundle_with_page_breaks() {
        let files = vec![
            BundleInputFile {
                relative_path: PathBuf::from("01.md"),
                content: "# First".to_owned(),
                is_markdown: true,
            },
            BundleInputFile {
                relative_path: PathBuf::from("02.typ"),
                content: "= Second".to_owned(),
                is_markdown: false,
            },
        ];
        let typst = compose_bundle_typst(&files, &PdfBundleConfig::default());
        assert!(typst.contains("paper: \"a4\""));
        assert!(typst.contains("= First"));
        assert!(typst.contains("#pagebreak(weak: true)"));
        assert!(typst.contains("= Second"));
    }

    #[test]
    fn handles_empty_table_headers_without_star_error() {
        struct EmptyResolver;
        impl WorkspaceFileResolver for EmptyResolver {
            fn exists(&self, _path: &Path) -> bool {
                false
            }
            fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, CoreError> {
                Err(CoreError::Io(std::io::Error::from(
                    std::io::ErrorKind::NotFound,
                )))
            }
        }

        let items = [BundleItem::File(BundleInputFile {
            relative_path: PathBuf::from("cover.md"),
            content: "| Datos del Proyecto | |\n| :--- | :--- |\n| A | B |\n".to_owned(),
            is_markdown: true,
        })];
        let composed = compose_bundle_items_with_resolver(
            &items,
            &PdfBundleConfig::default(),
            Some(&EmptyResolver),
        );
        assert!(composed.contains("Datos del Proyecto"));
        assert!(!composed.contains("#table(") || composed.contains("columns:"));
    }

    #[test]
    fn resolves_workspace_root_assets_and_handles_missing_or_remote_images() {
        struct MockAssets;
        impl WorkspaceFileResolver for MockAssets {
            fn exists(&self, path: &Path) -> bool {
                path == Path::new("assets/Chapter-2/persona.png")
            }
            fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, CoreError> {
                Err(CoreError::Io(std::io::Error::from(
                    std::io::ErrorKind::NotFound,
                )))
            }
        }

        let files = [BundleInputFile {
            relative_path: PathBuf::from("typst/9-target-segments.md"),
            content: "\
---
title: Target Segments
---

![Persona](assets/Chapter-2/persona.png){width=65%}
![Badge](https://img.shields.io/badge/test-ok-green)
![Missing](assets/nope.png)
"
            .to_owned(),
            is_markdown: true,
        }];
        let typst = compose_bundle_items_with_resolver(
            &[BundleItem::File(files[0].clone())],
            &PdfBundleConfig::default(),
            Some(&MockAssets),
        );
        assert!(!typst.contains("title: Target Segments"));
        assert!(typst.contains("#image(\"assets/Chapter-2/persona.png\", width: 65%)"));
        assert!(!typst.contains("#image(\"typst/assets/"));
        assert!(!typst.contains("#image(\"https://"));
        assert!(typst.contains("Missing image:"));
    }

    #[test]
    fn converts_inline_html_br_div_and_img_inside_tables_and_lines() {
        struct MockAssets;
        impl WorkspaceFileResolver for MockAssets {
            fn exists(&self, path: &Path) -> bool {
                path == Path::new("assets/Chapter-2/Entrevista_Abigail.png")
            }
            fn read_bytes(&self, _path: &Path) -> Result<Vec<u8>, CoreError> {
                Err(CoreError::Io(std::io::Error::from(
                    std::io::ErrorKind::NotFound,
                )))
            }
        }

        let md = "\
| Segmento | Detalles |
| :--- | :--- |
| Abigail | **Perfil:**<br>Asesora comercial.<br><br>**Necesidades:**<br>Captar clientes. |

<div align=\"center\"><img src=\"../assets/Chapter-2/Entrevista_Abigail.png\" alt=\"Entrevista\" width=\"250\"></div>
";
        let typst =
            markdown_to_typst_with_resolver(md, Some(Path::new("chapters")), Some(&MockAssets));
        assert!(!typst.contains("<br>"));
        assert!(!typst.contains("<div"));
        assert!(typst.contains("#linebreak()"));
        assert!(typst.contains(
            "#align(center)[#image(\"assets/Chapter-2/Entrevista_Abigail.png\", width: 250pt)"
        ));
    }

    #[test]
    fn places_toc_at_explicit_bundle_position_and_handles_toc_marker() {
        let items = vec![
            BundleItem::File(BundleInputFile {
                relative_path: PathBuf::from("01-cover.md"),
                content: "# Cover".to_owned(),
                is_markdown: true,
            }),
            BundleItem::TableOfContents,
            BundleItem::File(BundleInputFile {
                relative_path: PathBuf::from("02-intro.md"),
                content: "[[TOC]]\n\n# Intro".to_owned(),
                is_markdown: true,
            }),
        ];
        let cfg = PdfBundleConfig {
            include_toc: true,
            ..PdfBundleConfig::default()
        };
        let typst = compose_bundle_items_with_resolver(&items, &cfg, None);
        let cover_pos = typst.find("= Cover").unwrap_or(usize::MAX);
        let outline_pos = typst.find("#outline(indent: auto)").unwrap_or(0);
        let intro_pos = typst.find("= Intro").unwrap_or(0);
        assert!(cover_pos < outline_pos);
        assert!(outline_pos < intro_pos);
    }

    #[test]
    fn rebases_relative_typst_imports_includes_and_images_for_subdirectories() {
        let items = vec![BundleItem::File(BundleInputFile {
            relative_path: PathBuf::from("typst/main.typ"),
            content: concat!(
                "#import \"templates/style.typ\": project\n",
                "#import \"@preview/cetz:0.2.0\": canvas\n",
                "#include \"chapters/01-intro.typ\"\n",
                "#image(\"../assets/logo.png\", width: 50%)\n",
            )
            .to_owned(),
            is_markdown: false,
        })];
        let typst = compose_bundle_items_with_resolver(&items, &PdfBundleConfig::default(), None);
        assert!(typst.contains("#import \"typst/templates/style.typ\": project"));
        assert!(typst.contains("#import \"@preview/cetz:0.2.0\": canvas"));
        assert!(typst.contains("#include \"typst/chapters/01-intro.typ\""));
        assert!(typst.contains("#image(\"assets/logo.png\", width: 50%)"));
    }

    #[test]
    fn avoids_duplicating_outline_when_entry_typ_already_contains_it() {
        let items = vec![BundleItem::File(BundleInputFile {
            relative_path: PathBuf::from("typst/main.typ"),
            content: concat!(
                "#import \"templates/style.typ\": project\n",
                "#outline(indent: auto)\n",
                "#include \"chapters/01-intro.typ\"\n",
            )
            .to_owned(),
            is_markdown: false,
        })];
        let cfg = PdfBundleConfig {
            include_toc: true,
            ..PdfBundleConfig::default()
        };
        let typst = compose_bundle_items_with_resolver(&items, &cfg, None);
        assert_eq!(typst.matches("#outline(indent: auto)").count(), 1);
    }
}
