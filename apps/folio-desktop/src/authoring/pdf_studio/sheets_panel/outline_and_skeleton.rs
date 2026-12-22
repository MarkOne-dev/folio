use std::rc::Rc;

use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::super::model::{PdfActionCb, PdfClickCb, PdfStudioState};

#[expect(clippy::too_many_lines)]
pub(super) fn render_pdf_outline_sidebar(
    state: &PdfStudioState,
    jump_cb: &Rc<PdfActionCb<usize>>,
    toggle_outline_close: Rc<PdfClickCb>,
    cx: &App,
) -> Option<AnyElement> {
    state.outline_open.then(|| {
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
                let jump = Rc::clone(jump_cb);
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
        .into_any_element()
    })
}

pub(super) fn render_pdf_sheet_skeleton_inner(cx: &App) -> AnyElement {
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

pub(super) fn render_pdf_sheet_skeleton(width: f32, height: f32, cx: &App) -> AnyElement {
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

