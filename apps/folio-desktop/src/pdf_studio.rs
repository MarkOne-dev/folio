//! PDF Studio view for ordering multi-file bundles, previewing paginated sheets, and exporting PDFs.

use std::path::PathBuf;
use std::sync::Arc;

use folio_engine_typst::{MarginPreset, PageOrientation, PaperSize, PdfBundleConfig};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, ElementId, FontWeight, Image, ImageSource,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, px,
};

/// A single workspace file entry in the PDF Studio build order.
#[derive(Debug, Clone)]
pub struct PdfBundleEntry {
    /// Workspace-relative file path.
    pub relative_path: PathBuf,
    /// Whether this file is included in the compiled PDF.
    pub included: bool,
    /// `true` for Markdown/hybrid documents, `false` for native Typst.
    pub is_markdown: bool,
}

/// Retained state for PDF Studio inside `FolioShell`.
#[derive(Debug, Default)]
pub struct PdfStudioState {
    /// Whether PDF Studio is currently visible.
    pub open: bool,
    /// Ordered workspace documents.
    pub entries: Vec<PdfBundleEntry>,
    /// Layout and paper options.
    pub config: PdfBundleConfig,
    /// Preview zoom percentage (`75`, `100`, `125`, `150`).
    pub zoom_pct: u16,
    /// Background compilation in progress.
    pub compiling: bool,
    /// Rendered SVG pages for sheet preview.
    pub pages: Vec<Arc<Image>>,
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
}

/// Localized labels passed to [`render_pdf_studio`].
pub struct PdfStudioLabels {
    /// View title.
    pub title: SharedString,
    /// Files section heading.
    pub files_heading: SharedString,
    /// Layout section heading.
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
    /// Formatted page count (`"12"` or `"Page 1 of 12"`).
    pub page_count_label: SharedString,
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

/// Renders the 2-column PDF Studio view (left order/layout panel + right paginated sheet canvas).
#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn render_pdf_studio<V: 'static>(
    state: &PdfStudioState,
    labels: &PdfStudioLabels,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_export: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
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
    cx: &mut Context<V>,
    make_row_handlers: impl Fn(
        usize,
    ) -> (
        Box<dyn Fn(&bool, &mut Window, &mut App) + 'static>,
        PdfStudioDrop,
    ),
) -> impl IntoElement {
    let any_included = state.entries.iter().any(|e| e.included);

    let mut file_list = div().v_flex().gap_1().w_full();
    for (idx, entry) in state.entries.iter().enumerate() {
        let (on_toggle, on_drop_row) = make_row_handlers(idx);
        let rel = entry.relative_path.to_string_lossy().into_owned();
        let file_name = entry
            .relative_path
            .file_name()
            .map_or_else(|| rel.clone(), |n| n.to_string_lossy().into_owned());
        let sub_dir = entry
            .relative_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_string_lossy().into_owned());
        let drag_label: SharedString = file_name.clone().into();

        file_list = file_list.child(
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
                .cursor_grab()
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
                .on_drop(move |drag: &DraggedPdfEntry, win, app| on_drop_row(drag, win, app))
                .child(
                    Icon::new(LucideIcon::GripVertical)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Checkbox::new(ElementId::Name(format!("pdf-inc-{idx}").into()))
                        .checked(entry.included)
                        .on_click(on_toggle),
                )
                .child(
                    div()
                        .v_flex()
                        .min_w_0()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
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
    let font_size_value = format!("{:.1} pt", f32::from(state.config.font_size_tenths) / 10.0);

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
                .flex_1()
                .min_h_0()
                .v_flex()
                .gap_4()
                .p_3()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.files_heading.clone()),
                        )
                        .child(file_list),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_2()
                        .pt_2()
                        .border_t_1()
                        .border_color(cx.theme().border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.layout_heading.clone()),
                        )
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
                        )),
                ),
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

    let base_sheet_width = match state.config.orientation {
        PageOrientation::Portrait => 540.0_f32,
        PageOrientation::Landscape => 740.0_f32,
    };
    let sheet_width = base_sheet_width * (f32::from(state.zoom_pct.clamp(50, 200)) / 100.0);
    let total_pages = state.pages.len();

    let mut sheets_col = div().v_flex().items_center().gap_6().py_6().px_6().w_full();
    if let Some(err) = &state.error {
        sheets_col = sheets_col.child(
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
        );
    }

    if state.pages.is_empty() && state.error.is_none() {
        sheets_col = sheets_col.child(
            div()
                .py_12()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(if state.compiling {
                    labels.compiling_label.clone()
                } else {
                    labels.empty_selection.clone()
                }),
        );
    } else {
        for (idx, page) in state.pages.iter().enumerate() {
            let page_num = idx + 1;
            sheets_col = sheets_col.child(
                div()
                    .v_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(sheet_width))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .shadow_lg()
                            .overflow_hidden()
                            .child(img(ImageSource::Image(Arc::clone(page))).w_full()),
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
                    ),
            );
        }
    }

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
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .child(sheets_col),
        );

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
