use std::path::PathBuf;

use folio_kernel::{CompiledDocument, Diagnostic};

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
    /// Optional path to the `pandoc` executable for converting Markdown chapters to Typst.
    pub pandoc_bin: Option<PathBuf>,
    /// Optional path to the `typst` executable for native Poppler-free PNG page rendering.
    pub typst_bin: Option<PathBuf>,
    /// Optional workspace root passed to `typst compile --root` during native PNG rendering.
    pub workspace_root: Option<PathBuf>,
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
            pandoc_bin: None,
            typst_bin: None,
            workspace_root: None,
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

