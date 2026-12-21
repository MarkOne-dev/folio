//! PDF Studio view with virtualized on-demand page rasterization and top-level layout tabs.

use std::rc::Rc;
use std::sync::Arc;

use folio_authoring::typst::{
    MarginPreset, PageOrientation, PaperSize,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::input::InputState;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, AppContext as _, ClickEvent, Context, ElementId, Entity, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::design_tab::{render_design_hover_popover, render_design_tab};
use super::layout_section::{
    layout_choice_row, layout_toggle_row, render_color_popover, render_color_row,
    render_layout_section,
};
use super::model::{PdfStudioState, PdfStudioLabels, PdfStudioTab, PdfLayoutCallbacks, PdfStudioDrop, DraggedPdfEntry, DragPdfEntryPreview, PdfLayoutSection, PdfColorTarget};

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
    on_zoom_reset: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_zoom_in: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_edit_source: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_toggle_page_break: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_toggle_page_numbers: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_toggle_toc: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_request_visible_pages: impl Fn(std::ops::Range<usize>, &mut App) + 'static,
    on_create_main_typ: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    color_hex_input: &Entity<InputState>,
    design_filter_input: &Entity<InputState>,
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
            let on_preset = Rc::new(layout_callbacks.apply_preset);

            let presets_bar = div()
                .w_full()
                .v_flex()
                .gap_1p5()
                .pb_2()
                .mb_1()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child("Quick Presets"),
                )
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .flex_wrap()
                        .gap_1()
                        .children(
                            [
                                ("academic", "Academic"),
                                ("book", "Book"),
                                ("report", "Report"),
                                ("minimal", "Minimal"),
                            ]
                            .into_iter()
                            .map(|(id, label)| {
                                let cb = Rc::clone(&on_preset);
                                Button::new(ElementId::Name(format!("pdf-preset-{id}").into()))
                                    .outline()
                                    .xsmall()
                                    .label(label)
                                    .on_click(move |_, win, app| cb(id, win, app))
                            }),
                        ),
                );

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

            let mut layout_col = div().v_flex().gap_2p5().child(presets_bar);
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

                layout_col = layout_col.child(colors_section);
            }

            layout_col.into_any_element()
        }
        PdfStudioTab::Design => {
            let on_heading = Rc::new(layout_callbacks.select_heading_style);
            let on_callout = Rc::new(layout_callbacks.select_callout_style);
            let on_toggle_design_lib = Rc::new(layout_callbacks.toggle_design_lib);
            let on_set_category = Rc::new(layout_callbacks.set_design_category);
            let on_ensure_preview = Rc::new(layout_callbacks.ensure_design_preview);
            let on_set_hovered = Rc::new(layout_callbacks.set_hovered_design);
            let on_insert_sample = Rc::new(layout_callbacks.insert_design_sample);
            render_design_tab(
                state,
                labels,
                design_filter_input,
                &on_heading,
                &on_callout,
                &on_toggle_design_lib,
                layout_callbacks.refresh_design_catalog,
                &on_set_category,
                layout_callbacks.toggle_design_only_active,
                &on_ensure_preview,
                &on_set_hovered,
                &on_insert_sample,
                cx,
            )
        }
    };

    let on_select_files = Arc::new(on_select_tab);
    let on_select_layout = Arc::clone(&on_select_files);
    let on_select_design = Arc::clone(&on_select_files);

    let left_panel = div()
        .w(px(340.0))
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
                )
                .child(
                    Button::new("pdf-tab-design")
                        .ghost()
                        .xsmall()
                        .flex_1()
                        .selected(state.active_tab == PdfStudioTab::Design)
                        .label(labels.section_design.clone())
                        .on_click(move |_, win, app| {
                            on_select_design(PdfStudioTab::Design, win, app);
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
                .children((state.compile_history_ms.len() >= 2).then(|| {
                    #[derive(Clone)]
                    struct CompileSample {
                        idx: SharedString,
                        ms: f64,
                    }
                    #[expect(clippy::cast_precision_loss)]
                    let samples: Vec<CompileSample> = state
                        .compile_history_ms
                        .iter()
                        .enumerate()
                        .map(|(i, &ms)| CompileSample {
                            idx: format!("#{}", i + 1).into(),
                            ms: ms as f64,
                        })
                        .collect();
                    let last_ms = state.compile_history_ms.last().copied().unwrap_or(0);
                    div()
                        .w_full()
                        .v_flex()
                        .gap_1()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().background)
                        .child(
                            div()
                                .w_full()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .text_size(px(10.0))
                                .text_color(cx.theme().muted_foreground)
                                .child("Compile Latency")
                                .child(format!("{last_ms} ms")),
                        )
                        .child(
                            div().w_full().h(px(56.0)).child(
                                AreaChart::new(samples)
                                    .id("pdf-compile-latency-chart")
                                    .x(|s| s.idx.clone())
                                    .y(|s| s.ms)
                                    .stroke(cx.theme().primary)
                                    .fill(cx.theme().primary.opacity(0.20))
                                    .x_axis(false)
                                    .grid(false)
                                    .appear(false),
                            ),
                        )
                }))
                .children(state.status_note.as_ref().map(|note| {
                    let exported_path = state.last_exported_path.clone();
                    div()
                        .w_full()
                        .v_flex()
                        .gap_1p5()
                        .p_2()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().success.opacity(0.08))
                        .border_1()
                        .border_color(cx.theme().success.opacity(0.35))
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().success)
                                .child(SharedString::from(note.clone())),
                        )
                        .children(exported_path.map(|path| {
                            let open_url = format!("file://{}", path.display());
                            let folder_url = path.parent().map_or_else(
                                || open_url.clone(),
                                |p| format!("file://{}", p.display()),
                            );
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    Button::new("pdf-open-exported")
                                        .outline()
                                        .xsmall()
                                        .icon(LucideIcon::ExternalLink)
                                        .label("Open PDF")
                                        .on_click(move |_, _, app| {
                                            app.open_url(&open_url);
                                        }),
                                )
                                .child(
                                    Button::new("pdf-reveal-exported")
                                        .ghost()
                                        .xsmall()
                                        .icon(LucideIcon::FolderOpen)
                                        .label("Folder")
                                        .on_click(move |_, _, app| {
                                            app.open_url(&folder_url);
                                        }),
                                )
                        }))
                }))
                .child(
                    Button::new("pdf-studio-export")
                        .primary()
                        .w_full()
                        .icon(LucideIcon::Download)
                        .loading(state.exporting)
                        .disabled(!any_included || state.compiling || state.exporting)
                        .label(if state.exporting {
                            SharedString::from("Exporting…")
                        } else {
                            labels.export_label.clone()
                        })
                        .on_click(on_export),
                ),
        );

    let right_panel = super::sheets_panel::render_pdf_sheets_panel(
        state,
        labels,
        has_typst_files,
        on_zoom_out,
        on_zoom_reset,
        on_zoom_in,
        on_edit_source,
        on_request_visible_pages,
        on_create_main_typ,
        layout_callbacks.toggle_outline,
        layout_callbacks.jump_to_page,
        layout_callbacks.copy_selection,
        layout_callbacks.begin_selection,
        layout_callbacks.update_selection,
        layout_callbacks.end_selection,
        cx,
    );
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

    let design_hover_popover = (state.active_tab == PdfStudioTab::Design)
        .then(|| {
            let (pkg_id, cursor_pos) = state.hovered_design.as_ref()?;
            let pkg = state
                .design_catalog
                .iter()
                .find(|p| p.id == *pkg_id)?;
            Some(render_design_hover_popover(state, pkg, *cursor_pos, cx))
        })
        .flatten();

    div()
        .relative()
        .size_full()
        .h_flex()
        .overflow_hidden()
        .child(left_panel)
        .child(right_panel)
        .children(color_popover)
        .children(design_hover_popover)
}
