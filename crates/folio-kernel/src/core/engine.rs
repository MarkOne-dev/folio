use std::borrow::Cow;
use std::fmt;
use std::path::Path;

use crate::{CoreError, Diagnostic, DocumentFormat, DocumentId, DocumentSnapshot, OutlineItem};

/// Unique identifier for a document engine (for example `typst` or `markdown`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EngineId(Cow<'static, str>);

impl EngineId {
    /// Creates an engine identifier from a static string slice.
    #[must_use]
    pub const fn from_static(id: &'static str) -> Self {
        Self(Cow::Borrowed(id))
    }

    /// Creates an engine identifier from an owned or static string.
    #[must_use]
    pub fn new(id: impl Into<Cow<'static, str>>) -> Self {
        Self(id.into())
    }

    /// Returns the identifier as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EngineId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Output formats supported by document exporters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportFormat {
    /// Portable Document Format (`.pdf`).
    Pdf,
    /// Scalable Vector Graphics (`.svg`).
    Svg,
    /// HTML document (`.html`).
    Html,
}

/// Capabilities advertised by a [`DocumentEngine`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools)]
pub struct EngineCapabilities {
    /// Supports rendering preview pages for display in the IDE.
    pub live_preview: bool,
    /// Supports exporting to PDF.
    pub export_pdf: bool,
    /// Supports exporting to SVG.
    pub export_svg: bool,
    /// Supports exporting to HTML.
    pub export_html: bool,
}

/// Rendered representation of a single preview page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderedContent {
    /// Vector SVG markup.
    Svg(String),
    /// Encoded PNG image bytes.
    Png(Vec<u8>),
    /// Raster RGBA8 pixel buffer.
    Rgba {
        /// Image width in pixels.
        width: u32,
        /// Image height in pixels.
        height: u32,
        /// Packed RGBA8 pixel bytes.
        pixels: Vec<u8>,
    },
}

/// A compiled preview page emitted by a [`DocumentEngine`].
#[derive(Debug, Clone, PartialEq)]
pub struct PreviewPage {
    page_number: usize,
    width_pt: f64,
    height_pt: f64,
    content: RenderedContent,
}

impl PreviewPage {
    /// Creates a new preview page (1-based `page_number`).
    #[must_use]
    pub const fn new(
        page_number: usize,
        width_pt: f64,
        height_pt: f64,
        content: RenderedContent,
    ) -> Self {
        Self {
            page_number,
            width_pt,
            height_pt,
            content,
        }
    }

    /// Returns the 1-based page number.
    #[must_use]
    pub const fn page_number(&self) -> usize {
        self.page_number
    }

    /// Returns the page width in typographic points.
    #[must_use]
    pub const fn width_pt(&self) -> f64 {
        self.width_pt
    }

    /// Returns the page height in typographic points.
    #[must_use]
    pub const fn height_pt(&self) -> f64 {
        self.height_pt
    }

    /// Returns the rendered content payload.
    #[must_use]
    pub const fn content(&self) -> &RenderedContent {
        &self.content
    }
}

/// Engine-agnostic compilation result for a single document revision.
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledDocument {
    document_id: DocumentId,
    revision: u64,
    outline: Vec<OutlineItem>,
    diagnostics: Vec<Diagnostic>,
    pages: Vec<PreviewPage>,
}

impl CompiledDocument {
    /// Creates a compiled document output.
    #[must_use]
    pub const fn new(
        document_id: DocumentId,
        revision: u64,
        outline: Vec<OutlineItem>,
        diagnostics: Vec<Diagnostic>,
        pages: Vec<PreviewPage>,
    ) -> Self {
        Self {
            document_id,
            revision,
            outline,
            diagnostics,
            pages,
        }
    }

    /// Returns the compiled document identifier.
    #[must_use]
    pub const fn document_id(&self) -> &DocumentId {
        &self.document_id
    }

    /// Returns the revision number this output corresponds to.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns the extracted outline tree.
    #[must_use]
    pub fn outline(&self) -> &[OutlineItem] {
        &self.outline
    }

    /// Returns diagnostics produced directly by the engine.
    #[must_use]
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Returns rendered preview pages.
    #[must_use]
    pub fn pages(&self) -> &[PreviewPage] {
        &self.pages
    }
}

/// Abstraction for resolving workspace files (including unsaved in-memory buffers).
pub trait WorkspaceFileResolver: Send + Sync {
    /// Reads the raw bytes of a workspace-relative or absolute path.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] when the file does not exist or cannot be read.
    fn read_bytes(&self, path: &Path) -> Result<Vec<u8>, CoreError>;

    /// Returns `true` if a file exists in the workspace or open buffers.
    fn exists(&self, path: &Path) -> bool;
}

/// Contract implemented by every document engine (Typst, Markdown, `AsciiDoc`, etc.).
pub trait DocumentEngine: Send + Sync {
    /// Returns the unique engine identifier.
    fn id(&self) -> &EngineId;

    /// Returns the document formats handled by this engine.
    fn supported_formats(&self) -> &[DocumentFormat];

    /// Returns the lowercase file extensions (without leading dot) handled by this engine.
    fn supported_extensions(&self) -> &[&str] {
        &[]
    }

    /// Returns the capabilities advertised by this engine.
    fn capabilities(&self) -> EngineCapabilities;

    /// Returns `true` if this engine can handle the given format.
    fn supports(&self, format: &DocumentFormat) -> bool {
        self.supported_formats().contains(format)
    }

    /// Returns `true` if this engine recognizes the extension of `path`.
    fn supports_path(&self, path: &Path) -> bool {
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            return false;
        };
        self.supported_extensions()
            .iter()
            .any(|candidate| ext.eq_ignore_ascii_case(candidate))
    }

    /// Compiles a document snapshot into outline entries, diagnostics, and preview pages.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if compilation cannot proceed due to an unsupported format,
    /// missing workspace resource, or fatal engine error.
    fn compile(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
    ) -> Result<CompiledDocument, CoreError>;

    /// Exports a document snapshot into the requested output format.
    ///
    /// # Errors
    ///
    /// Returns [`CoreError`] if the export format is unsupported or compilation fails.
    fn export(
        &self,
        document: &DocumentSnapshot,
        resolver: &dyn WorkspaceFileResolver,
        format: ExportFormat,
    ) -> Result<Vec<u8>, CoreError>;
}
