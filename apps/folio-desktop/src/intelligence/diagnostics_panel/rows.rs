
use folio_kernel::Severity;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClipboardItem, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};

use super::{
    DiagnosticJumpCb, DiagnosticRow, DiagnosticSendCb, DiagnosticToggleFileCb,
    format_diagnostic_row,
};

pub(super) fn render_file_header(
    doc_id: SharedString,
    error_count: usize,
    warning_count: usize,
    collapsed: bool,
    on_toggle_file: DiagnosticToggleFileCb,
    cx: &App,
) -> impl IntoElement {
    let chevron = if collapsed {
        LucideIcon::ChevronRight
    } else {
        LucideIcon::ChevronDown
    };
    let toggle_doc = doc_id.clone();

    div()
        .id(ElementId::Name(format!("diag-file-{doc_id}").into()))
        .w_full()
        .h(px(28.0))
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .bg(cx.theme().secondary.opacity(0.4))
        .cursor_pointer()
        .hover(|style| style.bg(cx.theme().secondary))
        .on_click(move |_, window, cx| {
            on_toggle_file(toggle_doc.as_ref(), window, cx);
        })
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .min_w_0()
                .flex_1()
                .child(
                    Icon::new(chevron)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    Icon::new(LucideIcon::FileText)
                        .xsmall()
                        .text_color(cx.theme().muted_foreground),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(doc_id),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .when(error_count > 0, |el| {
                    el.child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .text_color(cx.theme().danger)
                            .child(Icon::new(LucideIcon::CircleX).xsmall())
                            .child(error_count.to_string()),
                    )
                })
                .when(warning_count > 0, |el| {
                    el.child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .text_color(cx.theme().warning)
                            .child(Icon::new(LucideIcon::TriangleAlert).xsmall())
                            .child(warning_count.to_string()),
                    )
                }),
        )
}

pub(super) fn render_diagnostic_row(
    row: DiagnosticRow,
    on_send: Option<DiagnosticSendCb>,
    on_jump: DiagnosticJumpCb,
    cx: &App,
) -> impl IntoElement {
    let (icon, color) = match row.severity {
        Severity::Error => (LucideIcon::CircleX, cx.theme().danger),
        Severity::Warning => (LucideIcon::TriangleAlert, cx.theme().warning),
        Severity::Info => (LucideIcon::Info, cx.theme().info),
        Severity::Hint => (LucideIcon::CircleDot, cx.theme().muted_foreground),
    };
    let formatted = format_diagnostic_row(&row);
    let copy_text = formatted.clone();
    let row_id = row.id.clone();
    let jump_doc = row.doc_id.clone();
    let jump_line = row.line;
    let jump_col = row.col;
    let line_col = format!("{}:{}", row.line, row.col);

    div()
        .id(ElementId::Name(row.id))
        .w_full()
        .h(px(28.0))
        .h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .pl_6()
        .pr_3()
        .cursor_pointer()
        .hover(|style| style.bg(cx.theme().secondary))
        .on_click(move |_, window, cx| {
            on_jump(jump_doc.as_ref(), jump_line, jump_col, window, cx);
        })
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .flex_1()
                .child(Icon::new(icon).xsmall().text_color(color))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().foreground)
                        .truncate()
                        .child(row.message),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(row.code),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(line_col),
                )
                .child(
                    Button::new(ElementId::Name(format!("diag-copy-{row_id}").into()))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(LucideIcon::Copy).xsmall())
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                        }),
                )
                .child(
                    Button::new(ElementId::Name(format!("diag-send-{row_id}").into()))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(LucideIcon::Sparkles).xsmall())
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            if let Some(cb) = &on_send {
                                cb(formatted.clone(), window, cx);
                            }
                        }),
                ),
        )
}

