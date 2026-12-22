//! PDF Studio view with virtualized on-demand page rasterization and top-level layout tabs.

mod files_tab;
mod layout_tab;

use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::AreaChart;
use gpui_kit::component::input::InputState;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, Entity, FontWeight, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

use super::design_tab::{render_design_hover_popover, render_design_tab};
use super::layout_section::render_color_popover;
use super::model::{PdfStudioState, PdfStudioLabels, PdfStudioTab, PdfLayoutCallbacks, PdfStudioDrop, PdfColorTarget};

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
            files_tab::render_pdf_files_tab(state, labels, make_row_handlers, cx)
        }
        PdfStudioTab::Layout => layout_tab::render_pdf_layout_tab(
            state,
            labels,
            has_typst_files,
            on_cycle_paper,
            on_cycle_orientation,
            on_cycle_margin,
            on_open_font_picker,
            on_cycle_font_size,
            on_toggle_page_break,
            on_toggle_page_numbers,
            on_toggle_toc,
            layout_callbacks.toggle_section,
            layout_callbacks.open_color_picker,
            layout_callbacks.apply_preset,
            layout_callbacks.toggle_header,
            layout_callbacks.cycle_leading,
            layout_callbacks.toggle_justify,
            cx,
        ),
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
                .children(
                    state
                        .exporting
                        .then_some(state.export_progress_pct)
                        .flatten()
                        .map(|pct| {
                            let export_phase = state
                                .export_stage
                                .as_deref()
                                .unwrap_or("Exporting PDF…");
                            div()
                                .v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .justify_between()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(SharedString::from(export_phase.to_owned()))
                                        .child(SharedString::from(format!("{pct:.0}%"))),
                                )
                                .child(
                                    Progress::new("pdf-export-progress")
                                        .xsmall()
                                        .value(pct)
                                        .color(cx.theme().primary),
                                )
                        }),
                )
                .child(
                    Button::new("pdf-studio-export")
                        .primary()
                        .w_full()
                        .icon(LucideIcon::Download)
                        .loading(state.exporting)
                        .disabled(!any_included || state.compiling || state.exporting)
                        .label(if state.exporting {
                            let pct = state.export_progress_pct.unwrap_or(0.0);
                            SharedString::from(format!("Exporting {pct:.0}%…"))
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
