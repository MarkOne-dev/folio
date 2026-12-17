//! PDF Studio view with virtualized on-demand page rasterization and top-level layout tabs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use folio_authoring::typst::{
    CalloutStyle, CompiledPdfDocument, HeadingStyle, MarginPreset, PageOrientation, PaperSize,
    PdfBundleConfig, StyleCapabilities,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, ElementId, Entity, FontWeight, Hsla, Image,
    ImageSource, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Task, UniformListScrollHandle, Window, div, hsla,
    img, px, rgba, uniform_list,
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
    color_hex_input: &Entity<InputState>,
    layout_callbacks: PdfLayoutCallbacks,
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
            let leading_value = format!(
                "{:.2} em",
                f32::from(state.config.leading_hundredths) / 100.0
            );

            let on_toggle_sec = Rc::new(layout_callbacks.toggle_section);
            let on_open_color = Rc::new(layout_callbacks.open_color_picker);
            let on_heading = Rc::new(layout_callbacks.select_heading_style);
            let on_callout = Rc::new(layout_callbacks.select_callout_style);

            let page_section = render_layout_section(
                "pdf-sec-page",
                labels.section_page.clone(),
                state.sections.page,
                {
                    let cb = Rc::clone(&on_toggle_sec);
                    move |_, win, app| cb(PdfLayoutSection::Page, win, app)
                },
                vec![
                    layout_choice_row(
                        "pdf-engine",
                        labels.engine_label.clone(),
                        "Typst (.typ)".into(),
                        |_, _, _| {},
                        cx,
                    )
                    .into_any_element(),
                    layout_choice_row(
                        "pdf-paper",
                        labels.paper_label.clone(),
                        paper_value.into(),
                        on_cycle_paper,
                        cx,
                    )
                    .into_any_element(),
                    layout_choice_row(
                        "pdf-orientation",
                        labels.orientation_label.clone(),
                        orientation_value.into(),
                        on_cycle_orientation,
                        cx,
                    )
                    .into_any_element(),
                    layout_choice_row(
                        "pdf-margin",
                        labels.margins_label.clone(),
                        margin_value.into(),
                        on_cycle_margin,
                        cx,
                    )
                    .into_any_element(),
                    layout_toggle_row(
                        "pdf-page-break",
                        labels.page_break_label.clone(),
                        state.config.page_break_between_files,
                        on_toggle_page_break,
                        cx,
                    )
                    .into_any_element(),
                    layout_toggle_row(
                        "pdf-page-numbers",
                        labels.page_numbers_label.clone(),
                        state.config.show_page_numbers,
                        on_toggle_page_numbers,
                        cx,
                    )
                    .into_any_element(),
                    layout_toggle_row(
                        "pdf-toc",
                        labels.toc_label.clone(),
                        state.config.include_toc,
                        on_toggle_toc,
                        cx,
                    )
                    .into_any_element(),
                    layout_toggle_row(
                        "pdf-header",
                        labels.header_label.clone(),
                        state.config.show_header,
                        layout_callbacks.toggle_header,
                        cx,
                    )
                    .into_any_element(),
                ],
                cx,
            );

            let mut typography_rows = Vec::new();
            if state.style_caps.has_text {
                typography_rows.push(
                    layout_choice_row(
                        "pdf-font-family",
                        labels.font_family_label.clone(),
                        labels.font_family_value.clone(),
                        on_open_font_picker,
                        cx,
                    )
                    .into_any_element(),
                );
                typography_rows.push(
                    layout_choice_row(
                        "pdf-font-size",
                        labels.font_size_label.clone(),
                        font_size_value.into(),
                        on_cycle_font_size,
                        cx,
                    )
                    .into_any_element(),
                );
            }
            if state.style_caps.has_par {
                typography_rows.push(
                    layout_choice_row(
                        "pdf-leading",
                        labels.leading_label.clone(),
                        leading_value.into(),
                        layout_callbacks.cycle_leading,
                        cx,
                    )
                    .into_any_element(),
                );
                typography_rows.push(
                    layout_toggle_row(
                        "pdf-justify",
                        labels.justify_label.clone(),
                        state.config.justify,
                        layout_callbacks.toggle_justify,
                        cx,
                    )
                    .into_any_element(),
                );
            }

            let mut layout_col = div().v_flex().gap_2p5();
            if state.style_caps.has_page {
                layout_col = layout_col.child(page_section);
            }
            if !typography_rows.is_empty() {
                let typography_section = render_layout_section(
                    "pdf-sec-typo",
                    labels.section_typography.clone(),
                    state.sections.typography,
                    {
                        let cb = Rc::clone(&on_toggle_sec);
                        move |_, win, app| cb(PdfLayoutSection::Typography, win, app)
                    },
                    typography_rows,
                    cx,
                );
                layout_col = layout_col.child(typography_section);
            }

            if state.style_caps.has_theme {
                let colors_section = render_layout_section(
                    "pdf-sec-colors",
                    labels.section_colors.clone(),
                    state.sections.colors,
                    {
                        let cb = Rc::clone(&on_toggle_sec);
                        move |_, win, app| cb(PdfLayoutSection::Colors, win, app)
                    },
                    vec![
                        render_color_row(
                            "pdf-color-accent",
                            labels.accent_color_label.clone(),
                            &state.config.accent_color,
                            state.color_picker_target == Some(PdfColorTarget::Accent),
                            {
                                let cb = Rc::clone(&on_open_color);
                                move |_, win, app| cb(PdfColorTarget::Accent, win, app)
                            },
                            cx,
                        )
                        .into_any_element(),
                        render_color_row(
                            "pdf-color-text",
                            labels.text_color_label.clone(),
                            &state.config.text_color,
                            state.color_picker_target == Some(PdfColorTarget::Text),
                            {
                                let cb = Rc::clone(&on_open_color);
                                move |_, win, app| cb(PdfColorTarget::Text, win, app)
                            },
                            cx,
                        )
                        .into_any_element(),
                    ],
                    cx,
                );

                let accent_hsla = hex_to_hsla(&state.config.accent_color);
                let design_section = render_layout_section(
                    "pdf-sec-design",
                    labels.section_design.clone(),
                    state.sections.design,
                    {
                        let cb = Rc::clone(&on_toggle_sec);
                        move |_, win, app| cb(PdfLayoutSection::Design, win, app)
                    },
                    vec![
                        render_heading_preset_cards(
                            labels.heading_style_label.clone(),
                            state.config.heading_style,
                            accent_hsla,
                            &on_heading,
                            cx,
                        )
                        .into_any_element(),
                        render_callout_preset_cards(
                            labels.callout_style_label.clone(),
                            state.config.callout_style,
                            accent_hsla,
                            &on_callout,
                            cx,
                        )
                        .into_any_element(),
                    ],
                    cx,
                );
                layout_col = layout_col.child(colors_section).child(design_section);
            }

            layout_col.into_any_element()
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

    let color_popover = state.color_picker_target.map(|target| {
        let active_hex = match target {
            PdfColorTarget::Accent => state.config.accent_color.as_str(),
            PdfColorTarget::Text => state.config.text_color.as_str(),
        };
        let title = match target {
            PdfColorTarget::Accent => labels.accent_color_label.clone(),
            PdfColorTarget::Text => labels.text_color_label.clone(),
        };
        render_color_popover(
            title,
            active_hex,
            labels.swatches_label.clone(),
            color_hex_input,
            layout_callbacks.close_color_picker,
            layout_callbacks.select_hex_color,
            cx,
        )
        .into_any_element()
    });

    div()
        .relative()
        .size_full()
        .h_flex()
        .overflow_hidden()
        .child(left_panel)
        .child(right_panel)
        .children(color_popover)
}

fn render_layout_section<V: 'static>(
    id: &'static str,
    title: SharedString,
    open: bool,
    on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    rows: Vec<gpui_kit::AnyElement>,
    cx: &Context<V>,
) -> impl IntoElement {
    let chevron = if open {
        LucideIcon::ChevronDown
    } else {
        LucideIcon::ChevronRight
    };
    div()
        .w_full()
        .v_flex()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .id(id)
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .py_1()
                .cursor_pointer()
                .on_click(on_toggle)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(title),
                )
                .child(
                    Icon::new(chevron)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                ),
        )
        .children(open.then(|| div().w_full().v_flex().gap_2().children(rows)))
}

fn render_color_row<V: 'static>(
    id: &'static str,
    label: SharedString,
    hex: &str,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &Context<V>,
) -> impl IntoElement {
    let swatch = hex_to_hsla(hex);
    div()
        .id(id)
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .px_2()
        .py_1p5()
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(if active {
            cx.theme().primary
        } else {
            cx.theme().border
        })
        .bg(if active {
            cx.theme().secondary
        } else {
            cx.theme().background
        })
        .cursor_pointer()
        .hover(|s| s.bg(cx.theme().list_hover))
        .on_click(on_click)
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(hex.to_ascii_uppercase()),
                )
                .child(
                    div()
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(swatch),
                ),
        )
}

fn render_color_popover<V: 'static>(
    title: SharedString,
    active_hex: &str,
    swatches_label: SharedString,
    hex_input: &Entity<InputState>,
    on_close: PdfClickCb,
    on_select_hex: PdfActionCb<String>,
    cx: &Context<V>,
) -> impl IntoElement {
    let (red, green, blue) = rgb_from_hex(active_hex);
    let active_color = hex_to_hsla(active_hex);
    let on_select_rc = Rc::new(on_select_hex);
    let (hue_strip, tone_strip, swatch_grid) = render_color_strips(active_hex, &on_select_rc, cx);

    div()
        .id("pdf-color-popover")
        .absolute()
        .top(px(96.0))
        .left(px(318.0))
        .w(px(264.0))
        .v_flex()
        .gap_3()
        .p_3()
        .bg(cx.theme().popover)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
        .shadow_xl()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().popover_foreground)
                        .child(title),
                )
                .child(
                    Button::new("pdf-color-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(move |ev, win, app| on_close(ev, win, app)),
                ),
        )
        .child(
            div()
                .w_full()
                .h(px(28.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_2p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(cx.theme().border)
                .bg(active_color)
                .child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().popover)
                        .text_xs()
                        .text_color(cx.theme().popover_foreground)
                        .child(format!("rgb({red}, {green}, {blue})")),
                ),
        )
        .child(hue_strip)
        .child(tone_strip)
        .child(
            div()
                .w_full()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("HEX"),
                )
                .child(div().flex_1().child(Input::new(hex_input).xsmall())),
        )
        .child(
            div()
                .v_flex()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(swatches_label),
                )
                .child(swatch_grid),
        )
}

fn render_color_strips<V: 'static>(
    active_hex: &str,
    on_select: &Rc<PdfActionCb<String>>,
    cx: &Context<V>,
) -> (gpui_kit::Div, gpui_kit::Div, gpui_kit::Div) {
    const SWATCHES: [&str; 12] = [
        "#2563EB", "#4F46E5", "#7C3AED", "#BE185D", "#DC2626", "#D97706", "#059669", "#0F766E",
        "#0284C7", "#18181B", "#334155", "#57534E",
    ];

    let mut hue_strip = div()
        .w_full()
        .h(px(14.0))
        .h_flex()
        .rounded(cx.theme().radius)
        .overflow_hidden();
    for step in 0_u8..12 {
        let hue = f32::from(step) / 12.0;
        let hex = hsl_to_hex(hue, 0.78, 0.50);
        let cb = Rc::clone(on_select);
        hue_strip = hue_strip.child(
            div()
                .id(ElementId::Name(format!("pdf-hue-{step}").into()))
                .flex_1()
                .h_full()
                .bg(hsla(hue, 0.78, 0.50, 1.0))
                .cursor_pointer()
                .on_click(move |_, win, app| cb(hex.clone(), win, app)),
        );
    }

    let (base_h, base_s, _) = hsla_components_from_hex(active_hex);
    let mut tone_strip = div()
        .w_full()
        .h(px(14.0))
        .h_flex()
        .rounded(cx.theme().radius)
        .overflow_hidden();
    for (idx, light) in [0.20_f32, 0.35, 0.50, 0.65, 0.80].into_iter().enumerate() {
        let hex = hsl_to_hex(base_h, base_s.max(0.25), light);
        let cb = Rc::clone(on_select);
        tone_strip = tone_strip.child(
            div()
                .id(ElementId::Name(format!("pdf-tone-{idx}").into()))
                .flex_1()
                .h_full()
                .bg(hsla(base_h, base_s.max(0.25), light, 1.0))
                .cursor_pointer()
                .on_click(move |_, win, app| cb(hex.clone(), win, app)),
        );
    }

    let mut swatch_grid = div().w_full().h_flex().flex_wrap().gap_1p5();
    for (idx, hex) in SWATCHES.iter().enumerate() {
        let hex_owned = (*hex).to_owned();
        let is_active = active_hex.eq_ignore_ascii_case(hex);
        let cb = Rc::clone(on_select);
        swatch_grid = swatch_grid.child(
            div()
                .id(ElementId::Name(format!("pdf-swatch-{idx}").into()))
                .w(px(22.0))
                .h(px(22.0))
                .rounded(cx.theme().radius)
                .border_2()
                .border_color(if is_active {
                    cx.theme().foreground
                } else {
                    cx.theme().border
                })
                .bg(hex_to_hsla(hex))
                .cursor_pointer()
                .on_click(move |_, win, app| cb(hex_owned.clone(), win, app)),
        );
    }

    (hue_strip, tone_strip, swatch_grid)
}

fn render_heading_preset_cards<V: 'static>(
    label: SharedString,
    active: HeadingStyle,
    accent: Hsla,
    on_select: &Rc<PdfActionCb<HeadingStyle>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let presets = [
        (HeadingStyle::Clean, "Clean"),
        (HeadingStyle::Numbered, "1.1 Numbered"),
        (HeadingStyle::Underlined, "Underlined"),
        (HeadingStyle::Editorial, "EDITORIAL"),
    ];
    let mut grid = div().w_full().h_flex().flex_wrap().gap_1p5();
    for (idx, (style, title)) in presets.into_iter().enumerate() {
        let selected = active == style;
        let cb = Rc::clone(on_select);
        let preview = match style {
            HeadingStyle::Clean => div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground)
                .child("Section")
                .into_any_element(),
            HeadingStyle::Numbered => div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(accent)
                .child("1.1 Section")
                .into_any_element(),
            HeadingStyle::Underlined => div()
                .v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(accent)
                        .child("1.1 Section"),
                )
                .child(div().w_full().h(px(1.5)).bg(accent))
                .into_any_element(),
            HeadingStyle::Editorial => div()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(accent)
                .child("SECTION")
                .into_any_element(),
        };

        grid = grid.child(
            div()
                .id(ElementId::Name(format!("pdf-heading-preset-{idx}").into()))
                .w(px(132.0))
                .v_flex()
                .gap_1()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(if selected {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .bg(if selected {
                    cx.theme().secondary
                } else {
                    cx.theme().background
                })
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |_, win, app| cb(style, win, app))
                .child(
                    div()
                        .w_full()
                        .h(px(28.0))
                        .v_flex()
                        .justify_center()
                        .px_1p5()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().sidebar)
                        .child(preview),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(if selected {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(title),
                ),
        );
    }

    div()
        .w_full()
        .v_flex()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(grid)
}

fn render_callout_preset_cards<V: 'static>(
    label: SharedString,
    active: CalloutStyle,
    accent: Hsla,
    on_select: &Rc<PdfActionCb<CalloutStyle>>,
    cx: &Context<V>,
) -> impl IntoElement {
    let presets = [
        (CalloutStyle::LeftBar, "Left bar"),
        (CalloutStyle::SoftTint, "Soft tint"),
        (CalloutStyle::Bordered, "Bordered"),
        (CalloutStyle::ClassicRule, "Classic rule"),
    ];
    let mut grid = div().w_full().h_flex().flex_wrap().gap_1p5();
    for (idx, (style, title)) in presets.into_iter().enumerate() {
        let selected = active == style;
        let cb = Rc::clone(on_select);
        grid = grid.child(
            div()
                .id(ElementId::Name(format!("pdf-callout-preset-{idx}").into()))
                .w(px(132.0))
                .v_flex()
                .gap_1()
                .p_2()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(if selected {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .bg(if selected {
                    cx.theme().secondary
                } else {
                    cx.theme().background
                })
                .cursor_pointer()
                .hover(|s| s.bg(cx.theme().list_hover))
                .on_click(move |_, win, app| cb(style, win, app))
                .child(render_callout_mini_preview(style, accent, cx))
                .child(
                    div()
                        .text_xs()
                        .text_color(if selected {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(title),
                ),
        );
    }

    div()
        .w_full()
        .v_flex()
        .gap_1p5()
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .child(grid)
}

fn render_callout_mini_preview<V: 'static>(
    style: CalloutStyle,
    accent: Hsla,
    cx: &Context<V>,
) -> gpui_kit::AnyElement {
    let soft_bg = Hsla { a: 0.16, ..accent };
    let mini_lines = div()
        .v_flex()
        .gap_1()
        .flex_1()
        .child(div().w(px(44.0)).h(px(3.0)).rounded_full().bg(accent))
        .child(
            div()
                .w(px(64.0))
                .h(px(3.0))
                .rounded_full()
                .bg(cx.theme().muted_foreground),
        );
    match style {
        CalloutStyle::LeftBar => div()
            .w_full()
            .h(px(28.0))
            .h_flex()
            .items_center()
            .gap_1p5()
            .px_1p5()
            .border_l_2()
            .border_color(accent)
            .child(mini_lines)
            .into_any_element(),
        CalloutStyle::SoftTint => div()
            .w_full()
            .h(px(28.0))
            .h_flex()
            .items_center()
            .px_2()
            .rounded(cx.theme().radius)
            .bg(soft_bg)
            .child(mini_lines)
            .into_any_element(),
        CalloutStyle::Bordered => div()
            .w_full()
            .h(px(28.0))
            .h_flex()
            .items_center()
            .px_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(accent)
            .child(mini_lines)
            .into_any_element(),
        CalloutStyle::ClassicRule => div()
            .w_full()
            .h(px(28.0))
            .h_flex()
            .items_center()
            .px_1p5()
            .border_t_1()
            .border_b_1()
            .border_color(accent)
            .child(mini_lines)
            .into_any_element(),
    }
}

fn rgb_from_hex(hex: &str) -> (u8, u8, u8) {
    let digits = hex.trim().strip_prefix('#').unwrap_or("");
    if digits.len() >= 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&digits[0..2], 16),
            u8::from_str_radix(&digits[2..4], 16),
            u8::from_str_radix(&digits[4..6], 16),
        )
    {
        return (r, g, b);
    }
    (37, 99, 235)
}

fn hex_to_hsla(hex: &str) -> Hsla {
    let (r, g, b) = rgb_from_hex(hex);
    let packed = (u32::from(r) << 24) | (u32::from(g) << 16) | (u32::from(b) << 8) | 0xFF;
    Hsla::from(rgba(packed))
}

fn hsla_components_from_hex(hex: &str) -> (f32, f32, f32) {
    let c = hex_to_hsla(hex);
    (c.h, c.s, c.l)
}

fn hsl_to_hex(hue: f32, sat: f32, light: f32) -> String {
    let chroma = (1.0 - (2.0 * light - 1.0).abs()) * sat;
    let hue_sector = (hue.rem_euclid(1.0)) * 6.0;
    let second = chroma * (1.0 - (hue_sector % 2.0 - 1.0).abs());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let sector = hue_sector as u8;
    let (red1, green1, blue1) = match sector {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let match_l = light - chroma / 2.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let to_u8 = |val: f32| ((val + match_l).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}",
        to_u8(red1),
        to_u8(green1),
        to_u8(blue1)
    )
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
