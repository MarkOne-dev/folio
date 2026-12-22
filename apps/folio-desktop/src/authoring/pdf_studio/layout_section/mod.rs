//! PDF Studio view with virtualized on-demand page rasterization and top-level layout tabs.

use std::rc::Rc;

use folio_authoring::typst::{
    CalloutStyle, HeadingStyle,
};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::model::PdfActionCb;


mod color_picker;
pub(super) use color_picker::{hex_to_hsla, render_color_popover, render_color_row};

pub(super) fn render_layout_section<V: 'static>(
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

pub(super) fn render_heading_preset_cards<V: 'static>(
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

pub(super) fn render_callout_preset_cards<V: 'static>(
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

pub(super) fn layout_choice_row<V: 'static>(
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

pub(super) fn layout_toggle_row<V: 'static>(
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
