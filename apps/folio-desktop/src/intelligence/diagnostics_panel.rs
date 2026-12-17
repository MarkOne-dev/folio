//! Collapsible diagnostics panel displaying normalized engine and analyzer issues.

use super::diagnostics::UnifiedDiagnostic;
use folio_kernel::Severity;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::{
    App, ElementId, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};

/// A pre-formatted row rendered in the diagnostics panel.
pub struct DiagnosticRow {
    pub id: SharedString,
    pub severity: Severity,
    pub code: SharedString,
    pub message: SharedString,
    pub location: SharedString,
}

impl DiagnosticRow {
    /// Builds a display row from a normalized [`UnifiedDiagnostic`].
    #[must_use]
    pub fn from_unified(diag: &UnifiedDiagnostic) -> Self {
        Self {
            id: diag.id.clone().into(),
            severity: diag.severity,
            code: diag.code.clone().into(),
            message: diag.message.clone().into(),
            location: format!("{}:{}:{}", diag.doc_id, diag.start_line, diag.start_col).into(),
        }
    }
}

fn render_diagnostic_row(row: DiagnosticRow, cx: &App) -> impl IntoElement {
    let (icon, color) = match row.severity {
        Severity::Error => (LucideIcon::CircleX, cx.theme().danger),
        Severity::Warning => (LucideIcon::TriangleAlert, cx.theme().warning),
        Severity::Info => (LucideIcon::Info, cx.theme().info),
        Severity::Hint => (LucideIcon::CircleDot, cx.theme().muted_foreground),
    };
    div()
        .id(ElementId::Name(row.id))
        .w_full()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .py_1()
        .hover(|style| style.bg(cx.theme().secondary))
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
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(row.location),
        )
}

/// Renders the collapsible bottom diagnostics panel.
pub fn render_diagnostics_panel(
    title: SharedString,
    empty_label: SharedString,
    rows: Vec<DiagnosticRow>,
    on_close: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let body = if rows.is_empty() {
        div()
            .size_full()
            .h_flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(empty_label)
            .into_any_element()
    } else {
        let mut list = div()
            .id("diagnostics-scroll-list")
            .size_full()
            .v_flex()
            .overflow_y_scroll()
            .py_1();

        for row in rows {
            list = list.child(render_diagnostic_row(row, cx));
        }
        list.into_any_element()
    };

    div()
        .size_full()
        .min_h_0()
        .v_flex()
        .bg(cx.theme().background)
        .border_t_1()
        .border_color(cx.theme().border)
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .h(px(32.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(title),
                )
                .child(
                    Button::new("diagnostics-panel-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(on_close),
                ),
        )
        .child(div().flex_1().min_h_0().w_full().child(body))
}
