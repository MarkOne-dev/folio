//! Live preview state and rendering helpers for Markdown and Typst documents.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use folio_authoring::engines::pdf_rasterizer::TempPdfFile;
use folio_kernel::{DocumentId, PreviewPage, RenderedContent};
use gpui_kit::component::input::InputState;
use gpui_kit::gpui::UniformListScrollHandle;
use gpui_kit::{App, ClickEvent, Entity, Image, ImageFormat, ScrollHandle, Window};

/// A single rendered preview page with its intrinsic typographic dimensions.
#[derive(Clone)]
pub struct PreviewRenderedPage {
    /// Cached SVG image handle for GPUI rendering.
    pub image: Arc<Image>,
    /// Page width in typographic points.
    pub width_pt: f32,
    /// Page height in typographic points.
    pub height_pt: f32,
}

/// Current content displayed inside the preview pane.
#[derive(Clone, Default)]
pub enum PreviewContent {
    /// No document is active or no preview has been generated yet.
    #[default]
    Empty,
    /// A document compilation is currently running in the background.
    Compiling,
    /// Live Markdown source pre-parsed into segments (with Pandoc image attrs stripped).
    Markdown(Arc<[MarkdownSegment]>),
    /// Compiled SVG/PNG pages produced by a document engine.
    Pages(Vec<PreviewRenderedPage>),
    /// Compiled PDF retained on disk for lazy on-demand single-page rasterization.
    LazyPdf {
        /// Owning document identifier.
        doc_id: DocumentId,
        /// Temporary compiled PDF handle cleaned up on drop.
        pdf: Arc<TempPdfFile>,
        /// Total number of pages in the PDF.
        page_count: usize,
        /// Page width in typographic points.
        width_pt: f32,
        /// Page height in typographic points.
        height_pt: f32,
    },
    /// No registered preview engine supports the active format.
    Unsupported,
    /// Required external compiler toolchain is not installed.
    MissingEngine {
        /// Engine identifier (e.g. `"typst"`).
        engine_id: String,
        /// Human-readable engine name (e.g. `"Typst"`).
        engine_name: String,
    },
    /// Preview compilation or loading failed with a specific reason.
    Error {
        /// Short error headline.
        summary: String,
        /// Detailed diagnostic or engine error message.
        detail: String,
    },
}

impl PreviewContent {
    /// Converts engine preview pages into GPU-cacheable SVG [`Image`] handles.
    #[must_use]
    pub fn from_pages(pages: &[PreviewPage]) -> Self {
        let rendered: Vec<PreviewRenderedPage> = pages
            .iter()
            .filter_map(|page| match page.content() {
                RenderedContent::Svg(svg) => {
                    #[expect(clippy::cast_possible_truncation)]
                    let w = page.width_pt() as f32;
                    #[expect(clippy::cast_possible_truncation)]
                    let h = page.height_pt() as f32;
                    Some(PreviewRenderedPage {
                        image: Arc::new(Image::from_bytes(
                            ImageFormat::Svg,
                            svg.as_bytes().to_vec(),
                        )),
                        width_pt: if w > 1.0 { w } else { 595.28 },
                        height_pt: if h > 1.0 { h } else { 841.89 },
                    })
                }
                RenderedContent::Rgba { .. } => None,
            })
            .collect();
        if rendered.is_empty() {
            Self::Error {
                summary: "No pages were rendered".to_owned(),
                detail: "The engine finished without producing any preview pages. Check your document content or Diagnostics.".to_owned(),
            }
        } else {
            Self::Pages(rendered)
        }
    }
}


mod markdown;
mod render;
#[cfg(test)]
mod tests;

pub use markdown::{
    MarkdownSegment, TypstBlockRender, extract_remote_image_urls, is_centered_html,
    parse_markdown_segments, resolve_markdown_image_path,
};
#[cfg(test)]
pub use markdown::strip_pandoc_image_attrs;
pub use render::render_preview_pane;

/// Shared click callback type used by preview header controls.
pub type PreviewClickCb = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// Shared callback type for requesting lazy PDF page rasterizations.
pub type PreviewPdfPageRequestCb = Rc<dyn Fn(DocumentId, std::ops::Range<usize>, &mut App) + 'static>;

/// Shared callback type for sending a preview compiler error to the active AI agent.
pub type PreviewSendErrorCb = Rc<dyn Fn(String, &mut Window, &mut App) + 'static>;

/// Context passed into the Markdown preview pane for resolving local and remote images.
#[derive(Clone, Default)]
pub struct PreviewImageContext {
    /// Directory containing the active Markdown file.
    pub doc_dir: Option<PathBuf>,
    /// Root directory of the open workspace.
    pub workspace_root: Option<PathBuf>,
    /// Pre-fetched remote images keyed by URL.
    pub remote_images: Arc<HashMap<String, Arc<Image>>>,
    /// Cached SVG renders for embedded `{=typst}` blocks keyed by block hash.
    pub typst_blocks: Arc<HashMap<String, TypstBlockRender>>,
    /// Shared scroll handle used for bidirectional scroll sync with the editor.
    pub scroll_handle: ScrollHandle,
    /// Optional font family override for live Markdown preview.
    pub font_family: Option<String>,
    /// Base font size in logical pixels for live Markdown preview.
    pub font_size_px: u16,
    /// Zoom percentage (`25..=250`, `100` by default) for page-based preview.
    pub zoom_pct: u16,
    /// Manual zoom percentage input entity for typing a custom zoom level.
    pub zoom_input: Option<Entity<InputState>>,
    /// Click handler to zoom out (`-25%`).
    pub on_zoom_out: Option<PreviewClickCb>,
    /// Click handler to zoom in (`+25%`).
    pub on_zoom_in: Option<PreviewClickCb>,
    /// Click handler to reset zoom to `100%`.
    pub on_zoom_reset: Option<PreviewClickCb>,
    /// Virtualized scroll handle for lazy PDF previews.
    pub pdf_scroll_handle: UniformListScrollHandle,
    /// Cached rasterized pages for lazy PDF previews keyed by `(DocumentId, page_index)`.
    pub lazy_pdf_pages: Arc<HashMap<(DocumentId, usize), Arc<Image>>>,
    /// Callback to request on-demand rasterization of visible PDF pages.
    pub on_request_pdf_pages: Option<PreviewPdfPageRequestCb>,
    /// Callback to send a preview compiler error to the active AI agent.
    pub on_send_error_to_agent: Option<PreviewSendErrorCb>,
    /// Whether the active document is a Markdown (`.md`) file.
    pub is_markdown_doc: bool,
    /// When `true` on a `.md` file, render via Pandoc + Typst as paginated sheets instead of Markdown scroll.
    pub markdown_engine_preview: bool,
    /// Switch active `.md` preview to fast Markdown mode.
    pub on_select_markdown_mode: Option<PreviewClickCb>,
    /// Switch active `.md` preview to paginated Typst + Pandoc mode.
    pub on_select_engine_mode: Option<PreviewClickCb>,
}

