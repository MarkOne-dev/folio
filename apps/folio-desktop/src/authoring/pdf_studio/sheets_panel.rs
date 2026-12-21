//! Virtualized PDF sheet preview panel and top zoom/status toolbar.

use std::sync::Arc;

use folio_authoring::typst::PageOrientation;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, ImageSource, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, img, px, uniform_list,
};

use super::model::{PdfStudioLabels, PdfStudioState};

#[expect(clippy::too_many_arguments, clippy::too_many_lines)]
pub(super) fn render_pdf_sheets_panel(
    state: &PdfStudioState,
    labels: &PdfStudioLabels,
    has_typst_files: bool,
    on_zoom_out: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_zoom_reset: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_zoom_in: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_edit_source: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_request_visible_pages: impl Fn(std::ops::Range<usize>, &mut App) + 'static,
    on_create_main_typ: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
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
                .gap_5()
                .py_6()
                .overflow_hidden()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(cx.theme().primary)
                        .child(
                            ProgressCircle::new("pdf-compiling-progress")
                                .xsmall()
                                .loading(true)
                                .color(cx.theme().primary),
                        )
                        .child(labels.compiling_label.clone()),
                )
                .child(render_pdf_sheet_skeleton(sheet_width, sheet_height, cx))
                .child(render_pdf_sheet_skeleton(sheet_width, sheet_height, cx))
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
        let page_cache = state.page_cache.clone();
        let zoom_pct = state.zoom_pct;
        let request_pages = Arc::new(on_request_visible_pages);
        uniform_list(
            "pdf-studio-sheets",
            total_pages,
            move |range, _window, cx| {
                request_pages(range.clone(), cx);
                range
                    .map(|idx| {
                        let page_num = idx + 1;
                        let cached_img = page_cache.get(&(idx, zoom_pct)).or_else(|| {
                            page_cache
                                .iter()
                                .find(|((p, _), _)| *p == idx)
                                .map(|(_, img)| img)
                        });
                        let sheet_inner = if let Some(image) = cached_img {
                            img(ImageSource::Image(Arc::clone(image)))
                                .size_full()
                                .into_any_element()
                        } else {
                            render_pdf_sheet_skeleton_inner(cx)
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
                                .px_1p5()
                                .py_0p5()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().secondary)
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(state.active_engine.to_ascii_uppercase()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(labels.page_count_label.clone()),
                        )
                        .children(state.compiling.then(|| {
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_0p5()
                                .rounded(cx.theme().radius)
                                .bg(cx.theme().primary.opacity(0.1))
                                .text_xs()
                                .text_color(cx.theme().primary)
                                .child(
                                    ProgressCircle::new("pdf-toolbar-compiling-progress")
                                        .xsmall()
                                        .loading(true)
                                        .color(cx.theme().primary),
                                )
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
                                .disabled(state.zoom_pct <= 50)
                                .icon(LucideIcon::ZoomOut)
                                .on_click(on_zoom_out),
                        )
                        .child(
                            Button::new("pdf-zoom-reset")
                                .ghost()
                                .xsmall()
                                .label(format!("{}%", state.zoom_pct))
                                .tooltip("Reset zoom to 100%")
                                .on_click(on_zoom_reset),
                        )
                        .child(
                            Button::new("pdf-zoom-in")
                                .ghost()
                                .xsmall()
                                .disabled(state.zoom_pct >= 200)
                                .icon(LucideIcon::ZoomIn)
                                .on_click(on_zoom_in),
                        )
                        .child(
                            Button::new("pdf-edit-source")
                                .outline()
                                .xsmall()
                                .icon(LucideIcon::Code)
                                .label("Edit Source")
                                .tooltip("Jump back to source editor")
                                .on_click(on_edit_source),
                        ),
                ),
        )
        .child(div().flex_1().min_h_0().w_full().child(preview_body));

    right_panel.into_any_element()
}

fn render_pdf_sheet_skeleton_inner(cx: &App) -> AnyElement {
    div()
        .size_full()
        .p_8()
        .v_flex()
        .gap_4()
        .child(Skeleton::new().w(px(220.0)).h(px(22.0)).rounded(cx.theme().radius))
        .child(
            Skeleton::new()
                .secondary()
                .w(px(140.0))
                .h(px(12.0))
                .rounded(cx.theme().radius),
        )
        .child(
            div()
                .v_flex()
                .gap_2()
                .pt_2()
                .child(Skeleton::new().w_full().h(px(12.0)).rounded(cx.theme().radius))
                .child(Skeleton::new().w_full().h(px(12.0)).rounded(cx.theme().radius))
                .child(Skeleton::new().w_4_5().h(px(12.0)).rounded(cx.theme().radius)),
        )
        .child(
            Skeleton::new()
                .secondary()
                .w_full()
                .h(px(90.0))
                .rounded(cx.theme().radius_lg),
        )
        .child(
            div()
                .v_flex()
                .gap_2()
                .child(Skeleton::new().w_full().h(px(12.0)).rounded(cx.theme().radius))
                .child(Skeleton::new().w_full().h(px(12.0)).rounded(cx.theme().radius))
                .child(Skeleton::new().w_3_4().h(px(12.0)).rounded(cx.theme().radius)),
        )
        .into_any_element()
}

fn render_pdf_sheet_skeleton(width: f32, height: f32, cx: &App) -> AnyElement {
    div()
        .w(px(width))
        .h(px(height))
        .flex_shrink_0()
        .rounded(px(4.0))
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .shadow_lg()
        .overflow_hidden()
        .child(render_pdf_sheet_skeleton_inner(cx))
        .into_any_element()
}

