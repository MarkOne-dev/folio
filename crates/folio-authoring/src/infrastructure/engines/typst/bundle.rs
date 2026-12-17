//! Multi-file Typst & Markdown bundle composition for paginated PDF preview and export.

use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use folio_kernel::{
    CompiledDocument, CoreError, Diagnostic, DocumentEngine as _, DocumentFormat, DocumentId,
    DocumentSnapshot, ExportFormat, WorkspaceFileResolver,
};
use typst_layout::PagedDocument;

use super::engine::map_diagnostic;
use super::{FolioTypstWorld, TypstEngine};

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

/// Compiled Typst [`PagedDocument`] retained for lazy on-demand page rasterization.
#[derive(Debug)]
pub struct CompiledPdfDocument {
    paged: Option<PagedDocument>,
    /// Diagnostics emitted during compilation.
    pub diagnostics: Vec<Diagnostic>,
    /// Combined Typst source used for line-level error reporting.
    pub typst_source: String,
}

impl CompiledPdfDocument {
    /// Returns the total number of compiled pages.
    #[must_use]
    pub fn page_count(&self) -> usize {
        self.paged.as_ref().map_or(0, |doc| doc.pages().len())
    }

    /// Rasterizes a single page (`0`-indexed) to PNG bytes via `typst-render`.
    #[must_use]
    pub fn render_page_png(&self, page_index: usize, pixel_per_pt: f32) -> Option<Vec<u8>> {
        let doc = self.paged.as_ref()?;
        let page = doc.pages().get(page_index)?;
        let opts = typst_render::RenderOptions {
            pixel_per_pt: typst::utils::Scalar::new(f64::from(pixel_per_pt.clamp(0.5, 3.0))),
            ..Default::default()
        };
        let pixmap = typst_render::render(page, &opts);
        pixmap.encode_png().ok()
    }
}

/// Compiles a multi-file PDF bundle into a lazy [`CompiledPdfDocument`] for virtualized previews.
///
/// # Errors
///
/// Returns [`CoreError`] if Typst world setup fails.
pub fn compile_bundle_document(
    files: &[BundleInputFile],
    config: &PdfBundleConfig,
    resolver: &dyn WorkspaceFileResolver,
) -> Result<CompiledPdfDocument, CoreError> {
    let items: Vec<BundleItem> = files.iter().cloned().map(BundleItem::File).collect();
    compile_bundle_items(&items, config, resolver)
}

/// Compiles an ordered list of [`BundleItem`]s (files and optional TOC) into a lazy [`CompiledPdfDocument`].
///
/// # Errors
///
/// Returns [`CoreError`] if Typst world setup fails.
pub fn compile_bundle_items(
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
        typst_source.clone(),
    );
    let world = FolioTypstWorld::new(&snapshot, resolver)?;
    let warned = typst::compile::<PagedDocument>(&world);
    let mut diagnostics: Vec<Diagnostic> = warned
        .warnings
        .iter()
        .map(|diag| map_diagnostic(&world, snapshot.id(), diag))
        .collect();
    let paged = match warned.output {
        Ok(doc) => Some(doc),
        Err(errors) => {
            diagnostics.extend(
                errors
                    .iter()
                    .map(|diag| map_diagnostic(&world, snapshot.id(), diag)),
            );
            None
        }
    };
    Ok(CompiledPdfDocument {
        paged,
        diagnostics,
        typst_source,
    })
}

/// Compiles a multi-file PDF bundle into paginated SVG preview pages.
///
/// # Errors
///
/// Returns [`CoreError`] if Typst fails to compile the composed bundle.
pub fn compile_bundle_preview(
    engine: &TypstEngine,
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
    engine: &TypstEngine,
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
    engine: &dyn folio_kernel::DocumentEngine,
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

/// Converts a Markdown (or Markdown + ```` ```{=typst} ```` hybrid) document into Typst markup.
#[must_use]
pub fn markdown_to_typst(markdown: &str, doc_dir: Option<&Path>) -> String {
    markdown_to_typst_with_resolver(markdown, doc_dir, None)
}

#[expect(clippy::too_many_lines)]
fn markdown_to_typst_with_resolver(
    markdown: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::with_capacity(markdown.len() + 128);
    let mut idx = 0;
    let mut center_depth = 0usize;

    // Strip leading YAML frontmatter block if present.
    if lines.first().is_some_and(|l| l.trim() == "---") {
        let mut end = 1;
        while end < lines.len() {
            if matches!(lines[end].trim(), "---" | "...") {
                idx = end + 1;
                break;
            }
            end += 1;
        }
    }

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim();

        // Raw fenced blocks: ```{=typst}, ```{=html}, or regular ```lang code blocks.
        if let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed) {
            let mut body = Vec::new();
            idx += 1;
            while idx < lines.len() {
                let candidate = lines[idx].trim();
                if is_fence_close(candidate, fence_char, fence_len) {
                    idx += 1;
                    break;
                }
                body.push(lines[idx]);
                idx += 1;
            }
            if info == "{=typst}" {
                for b in body {
                    out.push_str(b);
                    out.push('\n');
                }
            } else if info == "{=html}" {
                // Skip raw HTML blocks in PDF output.
            } else {
                let lang = info.split_whitespace().next().unwrap_or("");
                let _ = writeln!(out, "```{lang}");
                for b in body {
                    out.push_str(b);
                    out.push('\n');
                }
                out.push_str("```\n");
            }
            continue;
        }

        // Inline Table of Contents marker ([[TOC]] or <!-- toc -->).
        if trimmed.eq_ignore_ascii_case("[[toc]]") || trimmed.eq_ignore_ascii_case("<!-- toc -->") {
            out.push_str("#outline(indent: auto)\n");
            idx += 1;
            continue;
        }

        // Skip single-line or multi-line HTML comments <!-- ... -->.
        if trimmed.starts_with("<!--") {
            if !trimmed.contains("-->") {
                idx += 1;
                while idx < lines.len() && !lines[idx].contains("-->") {
                    idx += 1;
                }
            }
            idx += 1;
            continue;
        }

        // Center container tags (<div align="center">, <p align="center">, <center>).
        if is_center_open_tag(trimmed) {
            center_depth += 1;
            out.push_str("#align(center)[\n");
            idx += 1;
            continue;
        }
        if is_center_close_tag(trimmed) && center_depth > 0 {
            center_depth -= 1;
            out.push_str("]\n");
            idx += 1;
            continue;
        }

        // Pandoc fenced divs (::: ... or :::).
        if trimmed.starts_with(":::") {
            idx += 1;
            continue;
        }

        // Standalone <br>, <hr>, or <img ...>.
        if trimmed.eq_ignore_ascii_case("<br>") || trimmed.eq_ignore_ascii_case("<br/>") {
            out.push_str("#v(0.6em)\n");
            idx += 1;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("<hr>") || trimmed.eq_ignore_ascii_case("<hr/>") {
            out.push_str("#line(length: 100%, stroke: 0.5pt + luma(180))\n");
            idx += 1;
            continue;
        }
        if let Some((src, width)) = parse_html_img_line(trimmed) {
            emit_typst_image(&mut out, &src, width.as_deref(), doc_dir, resolver);
            idx += 1;
            continue;
        }

        // Horizontal rule.
        if is_horizontal_rule(trimmed) {
            out.push_str("#line(length: 100%, stroke: 0.5pt + luma(180))\n");
            idx += 1;
            continue;
        }

        // Headings (# .. ######).
        if let Some((level, rest)) = parse_heading(trimmed) {
            let eqs = "=".repeat(level);
            let _ = writeln!(
                out,
                "{eqs} {}",
                format_inline_typst_ctx(rest, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        // GFM pipe table.
        if trimmed.starts_with('|')
            && idx + 1 < lines.len()
            && is_table_separator(lines[idx + 1].trim())
        {
            let headers = split_table_row(trimmed);
            let cols = headers.len().max(1);
            idx += 2;
            let mut rows = Vec::new();
            while idx < lines.len() && lines[idx].trim().starts_with('|') {
                rows.push(split_table_row(lines[idx].trim()));
                idx += 1;
            }
            let _ = writeln!(
                out,
                "#table(columns: {cols}, stroke: 0.5pt + luma(200), inset: 6pt,"
            );
            for cell in headers {
                if cell.trim().is_empty() {
                    out.push_str("  [],\n");
                } else {
                    let _ = writeln!(
                        out,
                        "  [#strong[{}]],",
                        format_inline_typst_ctx(&cell, doc_dir, resolver)
                    );
                }
            }
            for row in rows {
                for col_idx in 0..cols {
                    let cell = row.get(col_idx).map_or("", String::as_str);
                    let _ = writeln!(
                        out,
                        "  [{}],",
                        format_inline_typst_ctx(cell, doc_dir, resolver)
                    );
                }
            }
            out.push_str(")\n");
            continue;
        }

        // Blockquote.
        if let Some(quoted) = trimmed.strip_prefix("> ") {
            let _ = writeln!(
                out,
                "#quote[{}]",
                format_inline_typst_ctx(quoted, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        // Bullet list (- item or * item).
        if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let _ = writeln!(
                out,
                "- {}",
                format_inline_typst_ctx(item, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        // Ordered list (1. item).
        if let Some(item) = strip_ordered_list_prefix(trimmed) {
            let _ = writeln!(
                out,
                "+ {}",
                format_inline_typst_ctx(item, doc_dir, resolver)
            );
            idx += 1;
            continue;
        }

        // Standalone Markdown image ![alt](src){width=65%}.
        if let Some((src, width)) = parse_markdown_image_line(trimmed) {
            emit_typst_image(&mut out, &src, width.as_deref(), doc_dir, resolver);
            idx += 1;
            continue;
        }

        if trimmed.is_empty() {
            out.push('\n');
        } else {
            let _ = writeln!(out, "{}", format_inline_typst_ctx(line, doc_dir, resolver));
        }
        idx += 1;
    }

    while center_depth > 0 {
        out.push_str("]\n");
        center_depth -= 1;
    }

    out
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, &str)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|&c| c == first).count();
    if len < 3 {
        return None;
    }
    Some((first, len, trimmed[len..].trim()))
}

fn is_fence_close(trimmed: &str, fence_char: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_char).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

fn is_center_open_tag(trimmed: &str) -> bool {
    if trimmed.find('>') != Some(trimmed.len().saturating_sub(1)) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower == "<center>"
        || (lower.starts_with("<div") && lower.contains("align=\"center\""))
        || (lower.starts_with("<p") && lower.contains("align=\"center\""))
}

fn is_center_close_tag(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower == "</center>" || lower == "</div>" || lower == "</p>"
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '-'))
        || (trimmed.len() >= 3 && trimmed.chars().all(|c| c == '*'))
}

fn parse_heading(trimmed: &str) -> Option<(usize, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = trimmed[hashes..].strip_prefix(' ')?;
    Some((hashes, rest.trim()))
}

fn is_table_separator(trimmed: &str) -> bool {
    trimmed.starts_with('|')
        && trimmed.contains('-')
        && trimmed
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_row(trimmed: &str) -> Vec<String> {
    let inner = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

fn strip_ordered_list_prefix(trimmed: &str) -> Option<&str> {
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    trimmed[digits..].strip_prefix(". ")
}

fn parse_html_img_line(trimmed: &str) -> Option<(String, Option<String>)> {
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("<img ") {
        return None;
    }
    let src = extract_attr(trimmed, "src")?;
    let width = extract_attr(trimmed, "width").map(|w| normalize_typst_length(&w));
    Some((src, width))
}

fn parse_markdown_image_line(trimmed: &str) -> Option<(String, Option<String>)> {
    if !trimmed.starts_with("![") {
        return None;
    }
    let close_alt = trimmed.find("](")?;
    let rest = &trimmed[close_alt + 2..];
    let close_url = rest.find(')')?;
    let raw_target = rest[..close_url].trim();
    let src = strip_markdown_target_title(raw_target).to_owned();
    let after = rest[close_url + 1..].trim();
    if !(after.is_empty() || after.starts_with('{') && after.ends_with('}')) {
        return None;
    }
    let width = after
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .and_then(|attrs| {
            attrs.split_whitespace().find_map(|tok| {
                tok.strip_prefix("width=")
                    .map(|val| normalize_typst_length(val.trim_matches('"')))
            })
        });
    Some((src, width))
}

fn strip_markdown_target_title(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(inner) = trimmed.strip_prefix('<')
        && let Some(end) = inner.find('>')
    {
        return inner[..end].trim();
    }
    // Split off optional Markdown title ("..." or '...') following whitespace.
    if let Some(ws_idx) = trimmed.find(char::is_whitespace) {
        let after = trimmed[ws_idx..].trim_start();
        if after.starts_with('"') || after.starts_with('\'') || after.starts_with('(') {
            return &trimmed[..ws_idx];
        }
    }
    trimmed
}

fn extract_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=\"");
    let start = lower.find(&needle)? + needle.len();
    let end = tag[start..].find('"')?;
    Some(tag[start..start + end].to_owned())
}

fn normalize_typst_length(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(px_val) = trimmed.strip_suffix("px") {
        format!("{px_val}pt")
    } else if trimmed.chars().all(|c| c.is_ascii_digit()) {
        format!("{trimmed}pt")
    } else {
        trimmed.to_owned()
    }
}

fn emit_typst_image(
    out: &mut String,
    src: &str,
    width: Option<&str>,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) {
    if src.starts_with("http://") || src.starts_with("https://") {
        let escaped = format_inline_typst(src);
        let _ = writeln!(out, "#emph[({escaped})]");
        return;
    }

    if let Some(path) = resolve_image_path(src, doc_dir, resolver) {
        let safe = path.replace('\\', "\\\\").replace('"', "\\\"");
        match width {
            Some(w) => {
                let _ = writeln!(out, "#image(\"{safe}\", width: {w})");
            }
            None => {
                let _ = writeln!(out, "#image(\"{safe}\")");
            }
        }
    } else {
        let escaped = format_inline_typst(src);
        let _ = writeln!(out, "#emph[Missing image: {escaped}]");
    }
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

fn rebase_typst_paths(
    src: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let Some(dir) = doc_dir.filter(|d| !d.as_os_str().is_empty()) else {
        return src.to_owned();
    };

    let mut out = String::with_capacity(src.len());
    let mut i = 0;
    let bytes = src.as_bytes();
    while i < bytes.len() {
        if let Some((quote_start, quote_end, path)) = match_typst_path_literal(src, i) {
            out.push_str(&src[i..=quote_start]);
            let rebased = rebase_single_typst_path(path, dir, resolver);
            out.push_str(&rebased);
            out.push('"');
            i = quote_end + 1;
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn match_typst_path_literal(src: &str, pos: usize) -> Option<(usize, usize, &str)> {
    let bytes = src.as_bytes();
    let prev_ok = pos == 0 || !bytes[pos - 1].is_ascii_alphanumeric() && bytes[pos - 1] != b'_';
    if !prev_ok {
        return None;
    }

    let rest = &src[pos..];
    let after_kw = if rest.starts_with("import") {
        pos + "import".len()
    } else if rest.starts_with("include") {
        pos + "include".len()
    } else if rest.starts_with("image") {
        let mut idx = pos + "image".len();
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if bytes.get(idx) != Some(&b'(') {
            return None;
        }
        idx + 1
    } else {
        return None;
    };

    // For `import` / `include`, require whitespace before the opening quote.
    if !rest.starts_with("image")
        && !src[after_kw..]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
    {
        return None;
    }

    let mut quote_start = after_kw;
    while quote_start < bytes.len() && bytes[quote_start].is_ascii_whitespace() {
        quote_start += 1;
    }
    if bytes.get(quote_start) != Some(&b'"') {
        return None;
    }

    let mut cursor = quote_start + 1;
    let mut escaped = false;
    while cursor < bytes.len() {
        let b = bytes[cursor];
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            return Some((quote_start, cursor, &src[quote_start + 1..cursor]));
        } else if b == b'\n' {
            return None;
        }
        cursor += 1;
    }
    None
}

fn rebase_single_typst_path(
    raw: &str,
    dir: &Path,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    if raw.is_empty()
        || raw.starts_with('@')
        || raw.starts_with('/')
        || raw.starts_with("http://")
        || raw.starts_with("https://")
    {
        return raw.to_owned();
    }
    let candidate = normalize_rel_path(&dir.join(raw));
    if let Some(res) = resolver {
        if !candidate.is_empty() && res.exists(Path::new(&candidate)) {
            return candidate;
        }
        let root_norm = normalize_rel_path(Path::new(raw));
        if !root_norm.is_empty() && res.exists(Path::new(&root_norm)) {
            return root_norm;
        }
    }
    if candidate.is_empty() {
        raw.to_owned()
    } else {
        candidate
    }
}

fn resolve_image_path(
    src: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> Option<String> {
    let mut candidates = Vec::new();
    if let Some(dir) = doc_dir {
        candidates.push(normalize_rel_path(&dir.join(src)));
    }
    candidates.push(normalize_rel_path(Path::new(src)));
    let trimmed = src.trim_start_matches("./").trim_start_matches("../");
    if trimmed != src {
        candidates.push(normalize_rel_path(Path::new(trimmed)));
    }

    match resolver {
        Some(res) => candidates
            .into_iter()
            .find(|cand| !cand.is_empty() && res.exists(Path::new(cand))),
        None => candidates.into_iter().next(),
    }
}

fn normalize_rel_path(path: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
            Component::ParentDir => {
                parts.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    parts.join("/")
}

fn format_inline_typst(input: &str) -> String {
    format_inline_typst_ctx(input, None, None)
}

fn format_inline_typst_ctx(
    input: &str,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Inline HTML tags (<br>, <img>, <div align="center">...</div>, <b>...</b>, etc.).
        if bytes[i] == b'<'
            && let Some(consumed) =
                try_consume_inline_html(&input[i..], &mut out, doc_dir, resolver)
        {
            i += consumed;
            continue;
        }

        // Inline code `...`.
        if bytes[i] == b'`'
            && let Some(end) = input[i + 1..].find('`')
        {
            let code = &input[i + 1..i + 1 + end];
            out.push('`');
            out.push_str(code);
            out.push('`');
            i += end + 2;
            continue;
        }

        // Bold **...**.
        if input[i..].starts_with("**")
            && let Some(end) = input[i + 2..].find("**")
        {
            let inner = &input[i + 2..i + 2 + end];
            if !inner.trim().is_empty() {
                let _ = write!(
                    out,
                    "#strong[{}]",
                    format_inline_typst_ctx(inner, doc_dir, resolver)
                );
            }
            i += end + 4;
            continue;
        }

        // Italic *...*.
        if bytes[i] == b'*'
            && let Some(end) = input[i + 1..].find('*')
        {
            let inner = &input[i + 1..i + 1 + end];
            if !inner.trim().is_empty() {
                let _ = write!(
                    out,
                    "#emph[{}]",
                    format_inline_typst_ctx(inner, doc_dir, resolver)
                );
            }
            i += end + 2;
            continue;
        }

        // Inline link [label](url).
        if bytes[i] == b'['
            && let Some(close_bracket) = input[i + 1..].find("](")
            && let Some(close_paren) = input[i + 1 + close_bracket + 2..].find(')')
        {
            let label = &input[i + 1..i + 1 + close_bracket];
            let url_start = i + 1 + close_bracket + 2;
            let url = strip_markdown_target_title(&input[url_start..url_start + close_paren]);
            let safe_url = url.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = write!(
                out,
                "#link(\"{safe_url}\")[{}]",
                format_inline_typst_ctx(label, doc_dir, resolver)
            );
            i = url_start + close_paren + 1;
            continue;
        }

        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        match ch {
            '#' | '$' | '@' | '<' | '>' | '\\' | '*' | '_' | '[' | ']' | '`' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }

    out
}

fn try_consume_inline_html(
    rest: &str,
    out: &mut String,
    doc_dir: Option<&Path>,
    resolver: Option<&dyn WorkspaceFileResolver>,
) -> Option<usize> {
    let close_gt = rest.find('>')?;
    let tag = &rest[..=close_gt];
    let lower = tag.to_ascii_lowercase();

    if lower == "<br>" || lower == "<br/>" || lower == "<br />" {
        out.push_str("#linebreak() ");
        return Some(close_gt + 1);
    }

    if lower.starts_with("<img ")
        && let Some(src) = extract_attr(tag, "src")
    {
        let width = extract_attr(tag, "width").map(|w| normalize_typst_length(&w));
        emit_typst_image(out, &src, width.as_deref(), doc_dir, resolver);
        return Some(close_gt + 1);
    }

    if (lower.starts_with("<div") && lower.contains("align=\"center\""))
        || (lower.starts_with("<p") && lower.contains("align=\"center\""))
        || lower == "<center>"
    {
        let close_tag = if lower.starts_with("<div") {
            "</div>"
        } else if lower.starts_with("<p") {
            "</p>"
        } else {
            "</center>"
        };
        if let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find(close_tag) {
            let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
            let rendered = format_inline_typst_ctx(inner, doc_dir, resolver);
            let _ = write!(out, "#align(center)[{rendered}]");
            return Some(close_gt + 1 + end_idx + close_tag.len());
        }
        return Some(close_gt + 1);
    }

    let paired_tags = [
        ("<b>", "</b>", "#strong["),
        ("<strong>", "</strong>", "#strong["),
        ("<i>", "</i>", "#emph["),
        ("<em>", "</em>", "#emph["),
        ("<u>", "</u>", "#underline["),
        ("<sup>", "</sup>", "#super["),
        ("<sub>", "</sub>", "#sub["),
    ];
    for (open, close, typst_prefix) in paired_tags {
        if lower == open
            && let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find(close)
        {
            let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
            let rendered = format_inline_typst_ctx(inner, doc_dir, resolver);
            let _ = write!(out, "{typst_prefix}{rendered}]");
            return Some(close_gt + 1 + end_idx + close.len());
        }
    }

    if lower == "<code>"
        && let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find("</code>")
    {
        let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
        out.push('`');
        out.push_str(inner);
        out.push('`');
        return Some(close_gt + 1 + end_idx + "</code>".len());
    }

    if lower.starts_with("<a ")
        && let Some(href) = extract_attr(tag, "href")
        && let Some(end_idx) = rest[close_gt + 1..].to_ascii_lowercase().find("</a>")
    {
        let inner = &rest[close_gt + 1..close_gt + 1 + end_idx];
        let safe_url = href.replace('\\', "\\\\").replace('"', "\\\"");
        let rendered = format_inline_typst_ctx(inner, doc_dir, resolver);
        let _ = write!(out, "#link(\"{safe_url}\")[{rendered}]");
        return Some(close_gt + 1 + end_idx + "</a>".len());
    }

    if matches!(
        lower.as_str(),
        "<div>" | "</div>" | "<p>" | "</p>" | "<span>" | "</span>" | "</center>"
    ) {
        return Some(close_gt + 1);
    }

    None
}

#[cfg(test)]
mod tests {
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

        let files = [BundleInputFile {
            relative_path: PathBuf::from("cover.md"),
            content: "| Datos del Proyecto | |\n| :--- | :--- |\n| A | B |\n".to_owned(),
            is_markdown: true,
        }];
        let Ok(bundle) = compile_bundle_preview(
            &TypstEngine::new(),
            &files,
            &PdfBundleConfig::default(),
            &EmptyResolver,
        ) else {
            panic!("empty table header should compile cleanly");
        };
        assert_eq!(bundle.diagnostics, []);
        assert_eq!(bundle.compiled.pages().len(), 1);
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
