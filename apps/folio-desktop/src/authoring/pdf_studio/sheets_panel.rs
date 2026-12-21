//! Virtualized PDF sheet preview panel and top zoom/status toolbar.

use std::rc::Rc;
use std::sync::Arc;

use folio_authoring::typst::PageOrientation;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Disableable as _, Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, ClipboardItem, ElementId, FontWeight, ImageSource, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, img, px, uniform_list,
};

use super::model::{
    PdfActionCb, PdfBeginSelectionCb, PdfClickCb, PdfStudioLabels, PdfStudioState, PdfUnitCb,
};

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
    on_toggle_outline: PdfClickCb,
    on_jump_to_page: PdfActionCb<usize>,
    on_copy_selection: PdfClickCb,
    on_begin_selection: PdfBeginSelectionCb,
    on_update_selection: PdfActionCb<Point<Pixels>>,
    on_end_selection: PdfUnitCb,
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
        let err_for_copy = err.clone();
        div()
            .size_full()
            .p_6()
            .v_flex()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(640.0))
                    .v_flex()
                    .gap_2()
                    .p_3()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().danger)
                    .bg(cx.theme().background)
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().danger)
                                    .child(
                                        Icon::new(LucideIcon::TriangleAlert)
                                            .xsmall()
                                            .text_color(cx.theme().danger),
                                    )
                                    .child("Compilation Error"),
                            )
                            .child(
                                Button::new("pdf-copy-error")
                                    .outline()
                                    .xsmall()
                                    .icon(LucideIcon::Copy)
                                    .label("Copy")
                                    .tooltip("Copy error message")
                                    .on_click(move |_, _, app| {
                                        app.write_to_clipboard(ClipboardItem::new_string(
                                            err_for_copy.clone(),
                                        ));
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().danger)
                            .child(SharedString::from(err.clone())),
                    ),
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
        let text_layers = state.text_layers.clone();
        let text_selection = state.text_selection;
        let page_bounds = Rc::clone(&state.page_bounds);
        let begin_sel = Rc::new(on_begin_selection);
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
                        let has_text = text_layers.contains_key(&idx);
                        let selection_boxes: Vec<(f32, f32, f32, f32)> = text_selection
                            .filter(|sel| sel.page_index == idx)
                            .and_then(|sel| {
                                let layer = text_layers.get(&idx)?;
                                if layer.words.is_empty()
                                    || layer.width_pt <= 0.0
                                    || layer.height_pt <= 0.0
                                {
                                    return None;
                                }
                                let lo = sel
                                    .anchor_word
                                    .min(sel.focus_word)
                                    .min(layer.words.len() - 1);
                                let hi = sel
                                    .anchor_word
                                    .max(sel.focus_word)
                                    .min(layer.words.len() - 1);
                                let sx = sheet_width / layer.width_pt;
                                let sy = sheet_height / layer.height_pt;
                                Some(
                                    layer.words[lo..=hi]
                                        .iter()
                                        .map(|w| {
                                            (
                                                w.x_min * sx,
                                                w.y_min * sy,
                                                ((w.x_max - w.x_min) * sx).max(2.0),
                                                ((w.y_max - w.y_min) * sy).max(4.0),
                                            )
                                        })
                                        .collect(),
                                )
                            })
                            .unwrap_or_default();

                        let sheet_inner = if let Some(image) = cached_img {
                            img(ImageSource::Image(Arc::clone(image)))
                                .size_full()
                                .into_any_element()
                        } else {
                            render_pdf_sheet_skeleton_inner(cx)
                        };

                        let bounds_ref = Rc::clone(&page_bounds);
                        let begin_cb = Rc::clone(&begin_sel);
                        let mut sheet = div()
                            .id(ElementId::Name(format!("pdf-sheet-{idx}").into()))
                            .relative()
                            .w(px(sheet_width))
                            .h(px(sheet_height))
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background)
                            .shadow_lg()
                            .overflow_hidden()
                            .when(has_text, gpui_kit::Styled::cursor_text)
                            .on_mouse_down(
                                MouseButton::Left,
                                move |ev: &MouseDownEvent, win, app| {
                                    begin_cb(idx, ev.position, win, app);
                                },
                            )
                            .child(sheet_inner)
                            .child(
                                canvas(
                                    move |bounds, _, _| {
                                        bounds_ref.borrow_mut().insert(idx, bounds);
                                    },
                                    |_, (), _, _| {},
                                )
                                .absolute()
                                .inset_0()
                                .size_full(),
                            );

                        for (x, y, w, h) in selection_boxes {
                            sheet = sheet.child(
                                div()
                                    .absolute()
                                    .left(px(x))
                                    .top(px(y))
                                    .w(px(w))
                                    .h(px(h))
                                    .rounded(px(2.0))
                                    .bg(cx.theme().primary.opacity(0.28)),
                            );
                        }

                        div()
                            .w_full()
                            .pb_5()
                            .pt_2()
                            .v_flex()
                            .items_center()
                            .gap_2()
                            .child(sheet)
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

    let toggle_outline_toolbar = Rc::new(on_toggle_outline);
    let toggle_outline_close = Rc::clone(&toggle_outline_toolbar);
    let jump_cb = Rc::new(on_jump_to_page);
    let update_sel_cb = Rc::new(on_update_selection);
    let end_sel_cb = Rc::new(on_end_selection);

    let outline_sidebar = state.outline_open.then(|| {
        let active_page_1 = state.active_page_0.saturating_add(1);
        let active_outline_idx = state
            .outline_items
            .iter()
            .rposition(|item| item.page_1 <= active_page_1);
        let mut outline_list = div().v_flex().gap_0p5().w_full();
        if state.outline_items.is_empty() {
            if state.compiling {
                for (i, indent_px) in [8.0, 20.0, 20.0, 8.0, 20.0].into_iter().enumerate() {
                    outline_list = outline_list.child(
                        div().w_full().pl(px(indent_px)).pr_2().py_1().child(
                            Skeleton::new()
                                .secondary()
                                .w(px(if i % 2 == 0 { 130.0 } else { 105.0 }))
                                .h(px(11.0))
                                .rounded(cx.theme().radius),
                        ),
                    );
                }
            } else {
                outline_list = outline_list.child(
                    div()
                        .px_2()
                        .py_3()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("No headings in PDF"),
                );
            }
        } else {
            for (item_idx, item) in state.outline_items.iter().enumerate() {
                let indent = f32::from(
                    u8::try_from((item.level.saturating_sub(1)).min(4) * 12).unwrap_or(48),
                );
                let is_active = active_outline_idx == Some(item_idx);
                let target_page_0 = item.page_1.saturating_sub(1);
                let jump = Rc::clone(&jump_cb);
                outline_list = outline_list.child(
                    div()
                        .id(ElementId::Name(format!("pdf-outline-{item_idx}").into()))
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_1p5()
                        .pl(px(8.0 + indent))
                        .pr_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .cursor_pointer()
                        .bg(if is_active {
                            cx.theme().primary.opacity(0.12)
                        } else {
                            cx.theme().background
                        })
                        .hover(|this| this.bg(cx.theme().list_hover))
                        .on_click(move |_, win, app| {
                            jump(target_page_0, win, app);
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .font_weight(if item.level <= 1 || is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(if is_active {
                                    cx.theme().primary
                                } else {
                                    cx.theme().foreground
                                })
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .text_size(px(10.0))
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{}", item.page_1)),
                        ),
                );
            }
        }

        div()
            .w(px(220.0))
            .h_full()
            .flex_shrink_0()
            .v_flex()
            .border_r_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                div()
                    .w_full()
                    .h(px(34.0))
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
                            .gap_1p5()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child(
                                Icon::new(LucideIcon::ListTree)
                                    .xsmall()
                                    .text_color(cx.theme().primary),
                            )
                            .child("Outline"),
                    )
                    .child(
                        Button::new("pdf-close-outline")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Hide outline")
                            .on_click(move |ev, win, app| {
                                toggle_outline_close(ev, win, app);
                            }),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p_2()
                    .overflow_y_scrollbar()
                    .child(outline_list),
            )
    });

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
                            Button::new("pdf-toggle-outline")
                                .ghost()
                                .xsmall()
                                .selected(state.outline_open)
                                .icon(LucideIcon::ListTree)
                                .tooltip("Toggle document outline")
                                .on_click(move |ev, win, app| {
                                    toggle_outline_toolbar(ev, win, app);
                                }),
                        )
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
                        .children(state.text_selection.is_some().then(|| {
                            Button::new("pdf-copy-selection")
                                .outline()
                                .xsmall()
                                .icon(LucideIcon::Copy)
                                .label("Copy")
                                .tooltip("Copy selected text (Ctrl+C)")
                                .on_click(on_copy_selection)
                        }))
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
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .h_flex()
                .children(outline_sidebar)
                .child(
                    div()
                        .id("pdf-sheets-viewport")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .on_mouse_move(move |ev: &MouseMoveEvent, win, app| {
                            update_sel_cb(ev.position, win, app);
                        })
                        .on_mouse_up(MouseButton::Left, move |_, win, app| {
                            end_sel_cb(win, app);
                        })
                        .child(preview_body),
                ),
        );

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

