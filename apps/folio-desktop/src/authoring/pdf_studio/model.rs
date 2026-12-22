//! PDF Studio view with virtualized on-demand page rasterization and top-level layout tabs.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use folio_extensions::infrastructure::design_registry::DesignLibraryPackage;

use folio_authoring::typst::{
    CalloutStyle, CompiledPdfDocument, HeadingStyle, PdfBundleConfig, PdfOutlineItem,
    PdfPageTextLayer, StyleCapabilities,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{StyledExt as _};
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::{
    App, Bounds, ClickEvent, Context, Image, IntoElement, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Task, UniformListScrollHandle, Window, div,
};

/// Active sidebar tab inside PDF Studio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PdfStudioTab {
    /// Ordered list of workspace files to include.
    #[default]
    Files,
    /// Paper size, orientation, margins, font family, and font size.
    Layout,
    /// Heading/callout presets and Typst Universe design libraries catalog.
    Design,
}

/// Reserved path sentinel representing the draggable Table of Contents entry.
pub const PDF_TOC_SENTINEL: &str = "__folio_toc__";

/// A single workspace file entry (or virtual Table of Contents) in the PDF Studio build order.
#[derive(Debug, Clone)]
pub struct PdfBundleEntry {
    /// Workspace-relative file path (or [`PDF_TOC_SENTINEL`] when `is_toc` is true).
    pub relative_path: PathBuf,
    /// Whether this item is included in the compiled PDF.
    pub included: bool,
    /// `true` for Markdown/hybrid documents, `false` for native Typst.
    pub is_markdown: bool,
    /// `true` when this row represents the auto-generated Table of Contents (`#outline()`).
    pub is_toc: bool,
}

/// Collapsible section identifier inside the PDF Studio `Layout` tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfLayoutSection {
    /// Paper size, orientation, margins, page breaks, page numbers, TOC, header.
    Page,
    /// Font family, font size, leading, justification.
    Typography,
    /// Accent and body text colors.
    Colors,
    /// Heading and callout box visual presets.
    #[expect(dead_code)]
    Design,
}

/// Which color property is currently open in the floating color picker popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfColorTarget {
    /// Primary accent color (`accent_color`).
    Accent,
    /// Body text color (`text_color`).
    Text,
}

/// Expanded/collapsed state for each section in `Page layout`.
#[expect(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfLayoutSections {
    /// Whether the Page section is expanded.
    pub page: bool,
    /// Whether the Typography section is expanded.
    pub typography: bool,
    /// Whether the Colors section is expanded.
    pub colors: bool,
    /// Whether the Design & Blocks section is expanded.
    pub design: bool,
}

impl Default for PdfLayoutSections {
    fn default() -> Self {
        Self {
            page: true,
            typography: true,
            colors: true,
            design: true,
        }
    }
}

/// Retained state for PDF Studio inside `FolioShell`.
#[derive(Debug, Default)]
#[expect(clippy::struct_excessive_bools)]
pub struct PdfStudioState {
    /// Whether PDF Studio is currently visible.
    pub open: bool,
    /// Active left-sidebar tab (`Files` or `Layout`).
    pub active_tab: PdfStudioTab,
    /// Collapsible section states in `Layout`.
    pub sections: PdfLayoutSections,
    /// Active floating color picker target (`None` when closed).
    pub color_picker_target: Option<PdfColorTarget>,
    /// Ordered workspace documents.
    pub entries: Vec<PdfBundleEntry>,
    /// Layout and paper options.
    pub config: PdfBundleConfig,
    /// Workspace-relative path to the active `style.typ` template, if discovered.
    pub style_template: Option<PathBuf>,
    /// Detected capabilities inside `style_template` (controls which UI sections appear).
    pub style_caps: StyleCapabilities,
    /// Workspace-relative path to the managed `main.typ` entry file, if active.
    pub entry_typ: Option<PathBuf>,
    /// Preview zoom percentage (`50` to `200`).
    pub zoom_pct: u16,
    /// Background compilation in progress.
    pub compiling: bool,
    /// Background PDF export in progress.
    pub exporting: bool,
    /// Current PDF export percentage (`0.0..=100.0`) while exporting.
    pub export_progress_pct: Option<f32>,
    /// Current human-readable PDF export stage while exporting.
    pub export_stage: Option<String>,
    /// Last successfully exported PDF path (used for quick open / reveal actions).
    pub last_exported_path: Option<PathBuf>,
    /// Compiled paged document kept for on-demand page rasterization.
    pub document: Option<Arc<CompiledPdfDocument>>,
    /// Total compiled page count.
    pub page_count: usize,
    /// Bounded LRU cache of rasterized page images keyed by `(0-based page index, zoom_pct)`.
    pub page_cache: HashMap<(usize, u16), Arc<Image>>,
    /// LRU access order for `page_cache` eviction.
    pub page_lru: VecDeque<(usize, u16)>,
    /// `(page index, zoom_pct)` pairs currently being rasterized on background threads.
    pub in_flight_pages: HashSet<(usize, u16)>,
    /// `(page index, zoom_pct)` pairs that failed rasterization (prevents infinite retry loops).
    pub failed_pages: HashSet<(usize, u16)>,
    /// Monotonic generation counter to drop stale compile/raster results.
    pub generation: u64,
    /// Last requested visible page span (used to ensure LRU never evicts visible pages).
    pub last_visible_span: usize,
    /// Debounce task for coalescing rapid option/order changes.
    pub debounce_task: Option<Task<()>>,
    /// Virtualized list scroll handle.
    pub sheet_scroll: UniformListScrollHandle,
    /// Compilation or export error message.
    pub error: Option<String>,
    /// Confirmation message after exporting a PDF.
    pub status_note: Option<String>,
    /// Recent compilation durations in milliseconds (capped at 12 samples).
    pub compile_history_ms: Vec<u64>,
    /// Active Typst Universe `@preview/*` design library IDs in `style.typ`.
    pub active_design_libs: BTreeSet<String>,
    /// Cached Typst Universe design libraries catalog.
    pub design_catalog: Vec<DesignLibraryPackage>,
    /// Whether design catalog refresh is in progress.
    pub design_refreshing: bool,
    /// Search filter query in Design tab.
    pub design_filter: String,
    /// Active document engine in PDF Studio (e.g. `"typst"`, `"latex"`).
    pub active_engine: String,
    /// Category filter in Design tab (`None` = All).
    pub design_category_filter: Option<String>,
    /// Show only active design libraries in Design tab.
    pub design_only_active: bool,
    /// Lazy disk-cached visual previews for Typst Universe packages keyed by package ID.
    pub design_previews: HashMap<String, DesignPreviewEntry>,
    /// Currently hovered Design Library package ID and cursor position in window coordinates.
    pub hovered_design: Option<(String, Point<Pixels>)>,
    /// Whether the Google Docs-style document outline sidebar is visible.
    pub outline_open: bool,
    /// Hierarchical heading/bookmark entries extracted from the compiled PDF.
    pub outline_items: Vec<PdfOutlineItem>,
    /// `0`-based index of the topmost visible page in the preview viewport.
    pub active_page_0: usize,
    /// Cached word bounding boxes per `0`-based page index for text selection.
    pub text_layers: HashMap<usize, Arc<PdfPageTextLayer>>,
    /// `0`-based page indices whose text layer extraction is currently in flight.
    pub text_in_flight: HashSet<usize>,
    /// Active text selection range on a PDF page.
    pub text_selection: Option<PdfTextSelection>,
    /// Whether the user is currently dragging to select text on a PDF page.
    pub dragging_text: bool,
    /// Latest window-space bounds of rendered PDF sheets keyed by `0`-based page index.
    pub page_bounds: Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>,
}

/// Active word-range text selection on a single PDF page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfTextSelection {
    /// `0`-based page index containing the selection.
    pub page_index: usize,
    /// `0`-based anchor word index in [`PdfPageTextLayer::words`].
    pub anchor_word: usize,
    /// `0`-based focus word index in [`PdfPageTextLayer::words`].
    pub focus_word: usize,
}

/// Cached visual preview state for a Design Library package.
#[derive(Clone, Debug)]
pub enum DesignPreviewEntry {
    /// Background download or micro-render in flight.
    Loading,
    /// Decoded preview image ready to display in `HoverCard`.
    Ready(Arc<Image>),
    /// No thumbnail or engine available for this package.
    Unavailable,
}

impl PdfStudioState {
    /// Creates default PDF Studio state with 100% zoom.
    #[must_use]
    pub fn new() -> Self {
        Self {
            zoom_pct: 100,
            active_engine: "typst".to_owned(),
            outline_open: true,
            ..Self::default()
        }
    }

    /// Inserts a rasterized page into the bounded LRU cache (max 24 pages).
    pub fn cache_page(&mut self, index: usize, zoom_pct: u16, image: Arc<Image>) {
        const MIN_CACHED_PAGES: usize = 24;
        let max_pages = MIN_CACHED_PAGES.max(self.last_visible_span.saturating_add(8));
        let key = (index, zoom_pct);
        self.page_lru.retain(|&k| k != key);
        self.page_lru.push_back(key);
        self.page_cache.insert(key, image);
        while self.page_lru.len() > max_pages {
            if let Some(oldest) = self.page_lru.pop_front() {
                self.page_cache.remove(&oldest);
            }
        }
    }

    /// Clears all cached page bitmaps and text layers (used on recompile).
    pub fn clear_page_cache(&mut self) {
        self.page_cache.clear();
        self.page_lru.clear();
        self.in_flight_pages.clear();
        self.failed_pages.clear();
        self.text_layers.clear();
        self.text_in_flight.clear();
        self.text_selection = None;
        self.dragging_text = false;
        self.page_bounds.borrow_mut().clear();
    }

    /// Returns the currently selected text on the active PDF page, preserving line breaks.
    #[must_use]
    pub fn selected_text(&self) -> Option<String> {
        let sel = self.text_selection?;
        let layer = self.text_layers.get(&sel.page_index)?;
        if layer.words.is_empty() {
            return None;
        }
        let lo = sel.anchor_word.min(sel.focus_word).min(layer.words.len() - 1);
        let hi = sel.anchor_word.max(sel.focus_word).min(layer.words.len() - 1);
        let mut out = String::new();
        let mut prev_line: Option<usize> = None;
        for word in &layer.words[lo..=hi] {
            if let Some(prev) = prev_line {
                out.push(if word.line_idx == prev { ' ' } else { '\n' });
            }
            out.push_str(&word.text);
            prev_line = Some(word.line_idx);
        }
        (!out.is_empty()).then_some(out)
    }
}

/// Localized labels passed to [`render_pdf_studio`].
pub struct PdfStudioLabels {
    /// View title.
    pub title: SharedString,
    /// Files tab/section heading.
    pub files_heading: SharedString,
    /// Layout tab/section heading.
    pub layout_heading: SharedString,
    /// Paper size label.
    pub paper_label: SharedString,
    /// Orientation label.
    pub orientation_label: SharedString,
    /// Margins label.
    pub margins_label: SharedString,
    /// Font family label.
    pub font_family_label: SharedString,
    /// Font size label.
    pub font_size_label: SharedString,
    /// Active font display name.
    pub font_family_value: SharedString,
    /// Page break between files label.
    pub page_break_label: SharedString,
    /// Page numbers label.
    pub page_numbers_label: SharedString,
    /// Table of contents label.
    pub toc_label: SharedString,
    /// Empty selection hint.
    pub empty_selection: SharedString,
    /// Compiling indicator.
    pub compiling_label: SharedString,
    /// Export button label.
    pub export_label: SharedString,
    /// Formatted page count.
    pub page_count_label: SharedString,
    /// Engine row label.
    pub engine_label: SharedString,
    /// Guidance shown when no `.typ` files exist in the workspace.
    pub no_typst_files_hint: SharedString,
    /// Button label to scaffold a starter `main.typ`.
    pub create_main_typ_label: SharedString,
    /// Section label: Page.
    pub section_page: SharedString,
    /// Section label: Typography.
    pub section_typography: SharedString,
    /// Section label: Colors.
    pub section_colors: SharedString,
    /// Section label: Design & Blocks.
    pub section_design: SharedString,
    /// Leading label.
    pub leading_label: SharedString,
    /// Justify label.
    pub justify_label: SharedString,
    /// Accent color label.
    pub accent_color_label: SharedString,
    /// Body text color label.
    pub text_color_label: SharedString,
    /// Heading style label.
    pub heading_style_label: SharedString,
    /// Callout style label.
    pub callout_style_label: SharedString,
    /// Running header label.
    pub header_label: SharedString,
    /// Swatches heading in color popover.
    pub swatches_label: SharedString,
}

/// Click callback used in PDF Studio layout controls.
pub type PdfClickCb = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
/// Boolean switch callback used in PDF Studio layout controls.
pub type PdfToggleCb = Box<dyn Fn(&bool, &mut Window, &mut App) + 'static>;
/// Typed action callback used in PDF Studio layout controls.
pub type PdfActionCb<T> = Box<dyn Fn(T, &mut Window, &mut App) + 'static>;
/// Payload sent when hovering or leaving a Design Library preset card.
pub type HoveredDesignUpdate = (String, Option<Point<Pixels>>);
/// Callback starting text selection on a PDF page at window coordinates.
pub type PdfBeginSelectionCb = Box<dyn Fn(usize, Point<Pixels>, &mut Window, &mut App) + 'static>;
/// Zero-argument window/app callback used in PDF Studio.
pub type PdfUnitCb = Box<dyn Fn(&mut Window, &mut App) + 'static>;

/// Callback bundle for advanced `Page layout` interactions in PDF Studio.
pub struct PdfLayoutCallbacks {
    /// Toggle a collapsible section.
    pub toggle_section: PdfActionCb<PdfLayoutSection>,
    /// Cycle paragraph leading.
    pub cycle_leading: PdfClickCb,
    /// Toggle paragraph justification.
    pub toggle_justify: PdfToggleCb,
    /// Toggle running header.
    pub toggle_header: PdfToggleCb,
    /// Open or close the floating color picker for a target.
    pub open_color_picker: PdfActionCb<PdfColorTarget>,
    /// Close the floating color picker.
    pub close_color_picker: PdfClickCb,
    /// Apply a hex color (`#RRGGBB`) to the active color target.
    pub select_hex_color: PdfActionCb<String>,
    /// Select a heading visual preset.
    pub select_heading_style: PdfActionCb<HeadingStyle>,
    /// Select a callout box visual preset.
    pub select_callout_style: PdfActionCb<CalloutStyle>,
    /// Apply a 1-click document layout preset (`academic`, `book`, `report`, `minimal`).
    pub apply_preset: PdfActionCb<&'static str>,
    /// Toggle a Typst Universe design library (`codly`, `showybox`, `cetz`, etc.) in `style.typ`.
    pub toggle_design_lib: PdfActionCb<String>,
    /// Refresh Typst Universe design libraries catalog.
    pub refresh_design_catalog: PdfClickCb,
    /// Set category filter in Design tab (`None` = All).
    pub set_design_category: PdfActionCb<Option<String>>,
    /// Toggle "Active only" filter in Design tab.
    pub toggle_design_only_active: PdfClickCb,
    /// Trigger lazy background preview loading/rendering for a design package ID.
    pub ensure_design_preview: PdfActionCb<String>,
    /// Update the currently hovered Design Library package and cursor position (`None` on leave).
    pub set_hovered_design: PdfActionCb<HoveredDesignUpdate>,
    /// Download and insert a preset's sample snippet into the active/first document and recompile.
    pub insert_design_sample: PdfActionCb<String>,
    /// Toggle the Google Docs-style document outline sidebar.
    pub toggle_outline: PdfClickCb,
    /// Jump the PDF preview viewport to a `0`-based page index.
    pub jump_to_page: PdfActionCb<usize>,
    /// Copy the active PDF text selection to the system clipboard.
    pub copy_selection: PdfClickCb,
    /// Start text selection on a PDF page at window coordinates.
    pub begin_selection: PdfBeginSelectionCb,
    /// Update active text selection drag to window coordinates.
    pub update_selection: PdfActionCb<Point<Pixels>>,
    /// Finish active text selection drag.
    pub end_selection: PdfUnitCb,
}

/// Payload carried while dragging a document row inside PDF Studio.
#[derive(Clone)]
pub struct DraggedPdfEntry {
    /// Original index of the dragged row.
    pub source_idx: usize,
    /// Display filename shown in the drag ghost pill.
    pub label: SharedString,
}

pub(super) struct DragPdfEntryPreview {
    pub(super) label: SharedString,
}

impl Render for DragPdfEntryPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2p5()
            .py_1()
            .h_flex()
            .items_center()
            .gap_1p5()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(cx.theme().drag_border)
            .bg(cx.theme().popover)
            .text_xs()
            .text_color(cx.theme().popover_foreground)
            .shadow_md()
            .child(Icon::new(LucideIcon::GripVertical).size_3())
            .child(self.label.clone())
    }
}

/// Drop handler wired from `FolioShell` into [`render_pdf_studio`].
pub type PdfStudioDrop = Box<dyn Fn(&DraggedPdfEntry, &mut Window, &mut App) + 'static>;

