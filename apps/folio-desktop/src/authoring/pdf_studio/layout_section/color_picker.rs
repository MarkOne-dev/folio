use std::rc::Rc;

use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Context, FontWeight, Hsla, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, hsla, px, rgba,
};

use super::super::model::{PdfActionCb, PdfClickCb};

pub(in super::super) fn render_color_row<V: 'static>(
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

pub(in super::super) fn render_color_popover<V: 'static>(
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

pub(in super::super) fn hex_to_hsla(hex: &str) -> Hsla {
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

