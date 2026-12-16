//! PDF Studio view with virtualized on-demand page rasterization and top-level layout tabs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use folio_engine_typst::{
    CompiledPdfDocument, MarginPreset, PageOrientation, PaperSize, PdfBundleConfig,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, ElementId, FontWeight, Image, ImageSource,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, UniformListScrollHandle, Window, div, img,
    px, uniform_list,
};

/// Active sidebar tab inside PDF Studio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PdfStudioTab {
    /// Ordered list of workspace files to include.
    #[default]
    Files,
    /// Paper size, orientation, margins, font family, and font size.
    Layout,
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

/// Retained state for PDF Studio inside `FolioShell`.
#[derive(Debug, Default)]
pub struct PdfStudioState {
    /// Whether PDF Studio is currently visible.
    pub open: bool,
    /// Active left-sidebar tab (`Files` or `Layout`).
    pub active_tab: PdfStudioTab,
    /// Ordered workspace documents.
    pub entries: Vec<PdfBundleEntry>,
    /// Layout and paper options.
    pub config: PdfBundleConfig,
    /// Workspace-relative path to the active `style.typ` template, if discovered.
    pub style_template: Option<PathBuf>,
    /// Workspace-relative path to the managed `main.typ` entry file, if active.
    pub entry_typ: Option<PathBuf>,
    /// Preview zoom percentage (`75`, `100`, `125`, `150`).
    pub zoom_pct: u16,
    /// Background compilation in progress.
    pub compiling: bool,
    /// Compiled paged document kept for on-demand page rasterization.
    pub document: Option<Arc<CompiledPdfDocument>>,
    /// Total compiled page count.
    pub page_count: usize,
    /// Bounded LRU cache of rasterized PNG page images keyed by `0`-based page index.
    pub page_cache: HashMap<usize, Arc<Image>>,
    /// LRU access order for `page_cache` eviction.
    pub page_lru: VecDeque<usize>,
    /// Page indices currently being rasterized on background threads.
    pub in_flight_pages: HashSet<usize>,
    /// Monotonic generation counter to drop stale compile/raster results.
    pub generation: u64,
    /// Debounce task for coalescing rapid option/order changes.
    pub debounce_task: Option<Task<()>>,
    /// Virtualized list scroll handle.
    pub sheet_scroll: UniformListScrollHandle,
    /// Compilation or export error message.
    pub error: Option<String>,
    /// Confirmation message after exporting a PDF.
    pub status_note: Option<String>,
}

impl PdfStudioState {
    /// Creates default PDF Studio state with 100% zoom.
    #[must_use]
    pub fn new() -> Self {
        Self {
            zoom_pct: 100,
            ..Self::default()
        }
    }

    /// Inserts a rasterized page into the bounded LRU cache (max 20 pages).
    pub fn cache_page(&mut self, index: usize, image: Arc<Image>) {
        const MAX_CACHED_PAGES: usize = 20;
        self.page_lru.retain(|&i| i != index);
        self.page_lru.push_back(index);
        self.page_cache.insert(index, image);
        while self.page_lru.len() > MAX_CACHED_PAGES {
            if let Some(oldest) = self.page_lru.pop_front() {
                self.page_cache.remove(&oldest);
            }
        }
    }

    /// Clears all cached page bitmaps (used on recompile or zoom change).
    pub fn clear_page_cache(&mut self) {
        self.page_cache.clear();
        self.page_lru.clear();
        self.in_flight_pages.clear();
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
}

/// Payload carried while dragging a document row inside PDF Studio.
#[derive(Clone)]
pub struct DraggedPdfEntry {
    /// Original index of the dragged row.
    pub source_idx: usize,
    /// Display filename shown in the drag ghost pill.
    pub label: SharedString,
}

struct DragPdfEntryPreview {
    label: SharedString,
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

/// Renders the 2-column PDF Studio view with tabbed sidebar and virtualized sheet list.
#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn render_pdf_studio<V: 'static>(
    state: &PdfStudioState,
    labels: &PdfStudioLabels,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_export: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_select_tab: impl Fn(PdfStudioTab, &mut Window, &mut App) + 'static,
    on_cycle_paper: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cycle_orientation: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cycle_margin: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_open_font_picker: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cycle_font_size: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_zoom_out: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_zoom_in: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_toggle_page_break: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_toggle_page_numbers: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_toggle_toc: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_request_visible_pages: impl Fn(std::ops::Range<usize>, &mut App) + 'static,
    on_create_main_typ: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &mut Context<V>,
    make_row_handlers: impl Fn(
        usize,
    ) -> (
        Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>,
        PdfStudioDrop,
    ),
) -> impl IntoElement {
    let has_typst_files = state.entries.iter().any(|e| !e.is_toc);
    let any_included = state.entries.iter().any(|e| !e.is_toc && e.included);

    let left_body = match state.active_tab {
        PdfStudioTab::Files => {
            let mut file_list = div().v_flex().gap_1().w_full();
            let mut order_num = 0usize;
            for (idx, entry) in state.entries.iter().enumerate() {
                if entry.included && !entry.is_toc {
                    order_num += 1;
                }
                let (on_toggle, on_drop_row) = make_row_handlers(idx);
                let (file_name, sub_dir, drag_label) = if entry.is_toc {
                    (
                        labels.toc_label.to_string(),
                        Some("#outline()".to_owned()),
                        labels.toc_label.clone(),
                    )
                } else {
                    let rel = entry.relative_path.to_string_lossy().into_owned();
                    let name = entry
                        .relative_path
                        .file_name()
                        .map_or_else(|| rel.clone(), |n| n.to_string_lossy().into_owned());
                    let dir = entry
                        .relative_path
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .map(|p| p.to_string_lossy().into_owned());
                    (name.clone(), dir, name.into())
                };

                let badge = if entry.is_toc {
                    Icon::new(LucideIcon::ListTree)
                        .xsmall()
                        .text_color(if entry.included {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        })
                        .into_any_element()
                } else {
                    let text = if entry.included {
                        format!("{order_num:02}")
                    } else {
                        "--".to_owned()
                    };
                    div()
                        .w(px(20.0))
                        .text_xs()
                        .font_weight(if entry.included {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(if entry.included {
                            cx.theme().primary
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(text)
                        .into_any_element()
                };

                file_list =
                    file_list.child(
                        div()
                            .id(ElementId::Name(format!("pdf-entry-{idx}").into()))
                            .w_full()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .px_2()
                            .py_1p5()
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(if entry.included {
                                cx.theme().border
                            } else {
                                cx.theme().background
                            })
                            .bg(if entry.included {
                                cx.theme().secondary
                            } else {
                                cx.theme().background
                            })
                            .opacity(if entry.included { 1.0 } else { 0.45 })
                            .hover(|this| this.bg(cx.theme().list_hover))
                            .cursor_pointer()
                            .on_click(on_toggle)
                            .on_drag(
                                DraggedPdfEntry {
                                    source_idx: idx,
                                    label: drag_label,
                                },
                                move |drag, _, _, cx| {
                                    let label = drag.label.clone();
                                    cx.new(move |_| DragPdfEntryPreview { label })
                                },
                            )
                            .drag_over::<DraggedPdfEntry>(|this, _, _, cx| {
                                this.border_t_2().border_color(cx.theme().drag_border)
                            })
                            .on_drop(move |drag: &DraggedPdfEntry, win, app| {
                                on_drop_row(drag, win, app);
                            })
                            .child(div().w(px(3.0)).h(px(18.0)).rounded_full().bg(
                                if entry.included {
                                    cx.theme().primary
                                } else {
                                    cx.theme().background
                                },
                            ))
                            .child(
                                Icon::new(LucideIcon::GripVertical)
                                    .xsmall()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(badge)
                            .child(
                                div()
                                    .v_flex()
                                    .min_w_0()
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if entry.included {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .text_color(if entry.included {
                                                cx.theme().foreground
                                            } else {
                                                cx.theme().muted_foreground
                                            })
                                            .truncate()
                                            .child(file_name),
                                    )
                                    .children(sub_dir.map(|dir| {
                                        div()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .truncate()
                                            .child(dir)
                                    })),
                            ),
                    );
            }
            file_list.into_any_element()
        }
        PdfStudioTab::Layout => {
            let paper_value = match state.config.paper {
                PaperSize::A4 => "A4",
                PaperSize::Letter => "Letter",
                PaperSize::Legal => "Legal",
            };
            let orientation_value = match state.config.orientation {
                PageOrientation::Portrait => "Portrait",
                PageOrientation::Landscape => "Landscape",
            };
            let margin_value = match state.config.margin {
                MarginPreset::Normal => "2.2 cm",
                MarginPreset::Narrow => "1.4 cm",
                MarginPreset::Wide => "3.0 cm",
            };
            let font_size_value =
                format!("{:.1} pt", f32::from(state.config.font_size_tenths) / 10.0);
            div()
                .v_flex()
                .gap_3()
                .child(layout_choice_row(
                    "pdf-engine",
                    labels.engine_label.clone(),
                    "Typst (.typ)".into(),
                    |_, _, _| {},
                    cx,
                ))
                .child(layout_choice_row(
                    "pdf-font-family",
                    labels.font_family_label.clone(),
                    labels.font_family_value.clone(),
                    on_open_font_picker,
                    cx,
                ))
                .child(layout_choice_row(
                    "pdf-font-size",
                    labels.font_size_label.clone(),
                    font_size_value.into(),
                    on_cycle_font_size,
                    cx,
                ))
                .child(layout_choice_row(
                    "pdf-paper",
                    labels.paper_label.clone(),
                    paper_value.into(),
                    on_cycle_paper,
                    cx,
                ))
                .child(layout_choice_row(
                    "pdf-orientation",
                    labels.orientation_label.clone(),
                    orientation_value.into(),
                    on_cycle_orientation,
                    cx,
                ))
                .child(layout_choice_row(
                    "pdf-margin",
                    labels.margins_label.clone(),
                    margin_value.into(),
                    on_cycle_margin,
                    cx,
                ))
                .child(layout_toggle_row(
                    "pdf-page-break",
                    labels.page_break_label.clone(),
                    state.config.page_break_between_files,
                    on_toggle_page_break,
                    cx,
                ))
                .child(layout_toggle_row(
                    "pdf-page-numbers",
                    labels.page_numbers_label.clone(),
                    state.config.show_page_numbers,
                    on_toggle_page_numbers,
                    cx,
                ))
                .child(layout_toggle_row(
                    "pdf-toc",
                    labels.toc_label.clone(),
                    state.config.include_toc,
                    on_toggle_toc,
                    cx,
                ))
                .into_any_element()
        }
    };

    let on_select_files = Arc::new(on_select_tab);
    let on_select_layout = Arc::clone(&on_select_files);

    let left_panel = div()
        .w(px(310.0))
        .h_full()
        .v_flex()
        .border_r_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().sidebar)
        .child(
            div()
                .w_full()
                .h(px(40.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(Icon::new(LucideIcon::FileText).xsmall())
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(labels.title.clone()),
                        ),
                )
                .child(
                    Button::new("pdf-studio-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(on_close),
                ),
        )
        .child(
            div()
                .w_full()
                .h_flex()
                .gap_1()
                .px_2()
                .py_1p5()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    Button::new("pdf-tab-files")
                        .ghost()
                        .xsmall()
                        .flex_1()
                        .selected(state.active_tab == PdfStudioTab::Files)
                        .label(labels.files_heading.clone())
                        .on_click(move |_, win, app| {
                            on_select_files(PdfStudioTab::Files, win, app);
                        }),
                )
                .child(
                    Button::new("pdf-tab-layout")
                        .ghost()
                        .xsmall()
                        .flex_1()
                        .selected(state.active_tab == PdfStudioTab::Layout)
                        .label(labels.layout_heading.clone())
                        .on_click(move |_, win, app| {
                            on_select_layout(PdfStudioTab::Layout, win, app);
                        }),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .p_3()
                .overflow_y_scrollbar()
                .child(left_body),
        )
        .child(
            div()
                .w_full()
                .v_flex()
                .gap_2()
                .p_3()
                .border_t_1()
                .border_color(cx.theme().border)
                .children(state.status_note.as_ref().map(|note| {
                    div()
                        .text_xs()
                        .text_color(cx.theme().success)
                        .child(SharedString::from(note.clone()))
                }))
                .child(
                    Button::new("pdf-studio-export")
                        .primary()
                        .w_full()
                        .icon(LucideIcon::Download)
                        .disabled(!any_included || state.compiling)
                        .label(labels.export_label.clone())
                        .on_click(on_export),
                ),
        );

    let portrait_aspect = state.config.paper.portrait_aspect();
    let (base_sheet_width, aspect) = match state.config.orientation {
        PageOrientation::Portrait => (540.0_f32, portrait_aspect),
        PageOrientation::Landscape => (720.0_f32, 1.0 / portrait_aspect),
    };
    let sheet_width = base_sheet_width * (f32::from(state.zoom_pct.clamp(50, 200)) / 100.0);
    let sheet_height = sheet_width / aspect;
    let total_pages = state.page_count;

    let preview_body = if let Some(err) = &state.error {
        div()
            .size_full()
            .p_6()
            .v_flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(640.0))
                    .p_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().danger)
                    .bg(cx.theme().background)
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(SharedString::from(err.clone())),
            )
            .into_any_element()
    } else if total_pages == 0 {
        if state.compiling {
            div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(labels.compiling_label.clone())
                .into_any_element()
        } else if !has_typst_files {
            div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_3()
                .px_8()
                .child(
                    Icon::new(LucideIcon::FileCode)
                        .size_8()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .max_w(px(460.0))
                        .text_sm()
                        .text_center()
                        .text_color(cx.theme().muted_foreground)
                        .child(labels.no_typst_files_hint.clone()),
                )
                .child(
                    Button::new("pdf-create-main-typ")
                        .primary()
                        .small()
                        .icon(IconName::Plus)
                        .label(labels.create_main_typ_label.clone())
                        .on_click(on_create_main_typ),
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .v_flex()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(labels.empty_selection.clone())
                .into_any_element()
        }
    } else {
        let cached_pages = state.page_cache.clone();
        let request_pages = Arc::new(on_request_visible_pages);
        uniform_list(
            "pdf-studio-sheets",
            total_pages,
            move |range, _window, cx| {
                request_pages(range.clone(), cx);
                range
                    .map(|idx| {
                        let page_num = idx + 1;
                        let sheet_inner = if let Some(image) = cached_pages.get(&idx) {
                            img(ImageSource::Image(Arc::clone(image)))
                                .size_full()
                                .into_any_element()
                        } else {
                            div()
                                .size_full()
                                .v_flex()
                                .items_center()
                                .justify_center()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{page_num} / {total_pages}"))
                                .into_any_element()
                        };

                        div()
                            .w_full()
                            .pb_5()
                            .pt_2()
                            .v_flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .w(px(sheet_width))
                                    .h(px(sheet_height))
                                    .rounded(px(4.0))
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().background)
                                    .shadow_lg()
                                    .overflow_hidden()
                                    .child(sheet_inner),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_0p5()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{page_num} / {total_pages}")),
                            )
                    })
                    .collect()
            },
        )
        .size_full()
        .track_scroll(&state.sheet_scroll)
        .into_any_element()
    };

    let right_panel = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .v_flex()
        .bg(cx.theme().muted)
        .child(
            div()
                .w_full()
                .h(px(40.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_4()
                .border_b_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.page_count_label.clone()),
                        )
                        .children(state.compiling.then(|| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().primary)
                                .child(labels.compiling_label.clone())
                        })),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("pdf-zoom-out")
                                .ghost()
                                .xsmall()
                                .disabled(state.zoom_pct <= 75)
                                .icon(LucideIcon::ZoomOut)
                                .on_click(on_zoom_out),
                        )
                        .child(
                            div()
                                .px_2()
                                .text_xs()
                                .text_color(cx.theme().foreground)
                                .child(format!("{}%", state.zoom_pct)),
                        )
                        .child(
                            Button::new("pdf-zoom-in")
                                .ghost()
                                .xsmall()
                                .disabled(state.zoom_pct >= 150)
                                .icon(LucideIcon::ZoomIn)
                                .on_click(on_zoom_in),
                        ),
                ),
        )
        .child(div().flex_1().min_h_0().w_full().child(preview_body));

    div()
        .size_full()
        .h_flex()
        .overflow_hidden()
        .child(left_panel)
        .child(right_panel)
}

fn layout_choice_row<V: 'static>(
    id: &'static str,
    label: SharedString,
    value: SharedString,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &Context<V>,
) -> impl IntoElement {
    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(
            Button::new(id)
                .outline()
                .xsmall()
                .max_w(px(150.0))
                .label(value)
                .on_click(on_click),
        )
}

fn layout_toggle_row<V: 'static>(
    id: &'static str,
    label: SharedString,
    checked: bool,
    on_click: impl Fn(&bool, &mut Window, &mut App) + 'static,
    cx: &Context<V>,
) -> impl IntoElement {
    div()
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(Switch::new(id).checked(checked).xsmall().on_click(on_click))
}
