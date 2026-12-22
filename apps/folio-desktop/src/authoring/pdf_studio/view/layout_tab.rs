use std::rc::Rc;

use folio_authoring::typst::{MarginPreset, PageOrientation, PaperSize};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, ElementId, FontWeight, IntoElement, ParentElement as _,
    Styled as _, Window, div,
};

use super::super::layout_section::{
    layout_choice_row, layout_toggle_row, render_color_row, render_layout_section,
};
use super::super::model::{
    PdfActionCb, PdfClickCb, PdfColorTarget, PdfLayoutSection, PdfStudioLabels, PdfStudioState,
    PdfToggleCb,
};

#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub(super) fn render_pdf_layout_tab<V: 'static>(
    state: &PdfStudioState,
    labels: &PdfStudioLabels,
    _has_typst_files: bool,
    on_cycle_paper: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cycle_orientation: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cycle_margin: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_open_font_picker: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_cycle_font_size: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    on_toggle_page_break: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_toggle_page_numbers: impl Fn(&bool, &mut Window, &mut App) + 'static,
    on_toggle_toc: impl Fn(&bool, &mut Window, &mut App) + 'static,
    toggle_section: PdfActionCb<PdfLayoutSection>,
    open_color_picker: PdfActionCb<PdfColorTarget>,
    apply_preset: PdfActionCb<&'static str>,
    toggle_header: PdfToggleCb,
    cycle_leading: PdfClickCb,
    toggle_justify: PdfToggleCb,
    cx: &Context<V>,
) -> AnyElement {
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

            let on_toggle_sec = Rc::new(toggle_section);
            let on_open_color = Rc::new(open_color_picker);
            let on_preset = Rc::new(apply_preset);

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
                        toggle_header,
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
                        cycle_leading,
                        cx,
                    )
                    .into_any_element(),
                );
                typography_rows.push(
                    layout_toggle_row(
                        "pdf-justify",
                        labels.justify_label.clone(),
                        state.config.justify,
                        toggle_justify,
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
