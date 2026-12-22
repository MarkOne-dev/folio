//! Collapsible diagnostics panel displaying normalized engine and analyzer issues.

use super::diagnostics::UnifiedDiagnostic;
use folio_kernel::Severity;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClipboardItem, ElementId, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
    uniform_list,
};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;

/// Callback invoked when the user clicks "Send to Agent" for one or more diagnostics.
pub type DiagnosticSendCb = Rc<dyn Fn(String, &mut Window, &mut App)>;

/// Callback invoked when the user clicks a diagnostic row to jump to its source location.
pub type DiagnosticJumpCb = Rc<dyn Fn(&str, u32, u32, &mut Window, &mut App)>;

/// Callback invoked when the user toggles a file group header in the diagnostics panel.
pub type DiagnosticToggleFileCb = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// Callback invoked when the user selects a severity filter.
pub type DiagnosticFilterCb = Rc<dyn Fn(DiagnosticsFilter, &mut Window, &mut App)>;

/// Callback invoked when the user toggles the "Current File" scope filter.
pub type DiagnosticScopeCb = Rc<dyn Fn(&mut Window, &mut App)>;

/// Severity filter for the diagnostics panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiagnosticsFilter {
    #[default]
    All,
    Errors,
    Warnings,
}

/// Summary counts computed across visible diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiagnosticCounts {
    pub errors: usize,
    pub warnings: usize,
}

/// Formats a [`DiagnosticRow`] as a concise Markdown diagnostic line.
#[must_use]
pub fn format_diagnostic_row(row: &DiagnosticRow) -> String {
    let sev = match row.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Info => "info",
        Severity::Hint => "hint",
    };
    format!(
        "- [{sev}] `{}` ({}): {}",
        row.location, row.code, row.message
    )
}

/// A pre-formatted row rendered in the diagnostics panel.
#[derive(Clone)]
pub struct DiagnosticRow {
    pub id: SharedString,
    pub doc_id: SharedString,
    pub line: u32,
    pub col: u32,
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
            doc_id: diag.doc_id.clone().into(),
            line: diag.start_line,
            col: diag.start_col,
            severity: diag.severity,
            code: diag.code.clone().into(),
            message: diag.message.clone().into(),
            location: format!("{}:{}:{}", diag.doc_id, diag.start_line, diag.start_col).into(),
        }
    }
}

/// Virtualized display item in the grouped diagnostics list.
#[derive(Clone)]
pub enum DiagnosticDisplayItem {
    FileHeader {
        doc_id: SharedString,
        error_count: usize,
        warning_count: usize,
        collapsed: bool,
    },
    Diagnostic(DiagnosticRow),
}

/// Filters and groups diagnostic rows by file for virtualized rendering.
#[must_use]
pub fn build_diagnostic_display_items(
    rows: &[DiagnosticRow],
    filter: DiagnosticsFilter,
    active_doc_id: Option<&str>,
    collapsed_files: &HashSet<String>,
) -> (DiagnosticCounts, Vec<DiagnosticDisplayItem>) {
    let mut counts = DiagnosticCounts::default();
    let mut grouped: BTreeMap<&str, Vec<&DiagnosticRow>> = BTreeMap::new();

    for row in rows {
        if let Some(active) = active_doc_id
            && row.doc_id.as_ref() != active
        {
            continue;
        }
        match row.severity {
            Severity::Error => counts.errors += 1,
            Severity::Warning => counts.warnings += 1,
            Severity::Info | Severity::Hint => {}
        }
        let matches_filter = match filter {
            DiagnosticsFilter::All => true,
            DiagnosticsFilter::Errors => row.severity == Severity::Error,
            DiagnosticsFilter::Warnings => row.severity == Severity::Warning,
        };
        if matches_filter {
            grouped.entry(row.doc_id.as_ref()).or_default().push(row);
        }
    }

    let mut items = Vec::new();
    for (doc_id, file_rows) in grouped {
        let mut error_count = 0;
        let mut warning_count = 0;
        for row in &file_rows {
            match row.severity {
                Severity::Error => error_count += 1,
                Severity::Warning => warning_count += 1,
                Severity::Info | Severity::Hint => {}
            }
        }
        let collapsed = collapsed_files.contains(doc_id);
        items.push(DiagnosticDisplayItem::FileHeader {
            doc_id: SharedString::from(doc_id.to_owned()),
            error_count,
            warning_count,
            collapsed,
        });
        if !collapsed {
            for row in file_rows {
                items.push(DiagnosticDisplayItem::Diagnostic(row.clone()));
            }
        }
    }

    (counts, items)
}

fn render_file_header(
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

fn render_diagnostic_row(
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

/// Configuration and callbacks for rendering the diagnostics panel.
pub struct DiagnosticsPanelProps {
    pub title: SharedString,
    pub empty_label: SharedString,
    pub rows: Vec<DiagnosticRow>,
    pub filter: DiagnosticsFilter,
    pub active_file_only: bool,
    pub active_doc_id: Option<String>,
    pub collapsed_files: HashSet<String>,
    pub on_filter: DiagnosticFilterCb,
    pub on_toggle_active_file: DiagnosticScopeCb,
    pub on_toggle_file: DiagnosticToggleFileCb,
    pub on_jump: DiagnosticJumpCb,
    pub on_send_to_agent: DiagnosticSendCb,
}

/// Renders the collapsible bottom diagnostics panel.
#[expect(clippy::too_many_lines)]
pub fn render_diagnostics_panel(
    props: DiagnosticsPanelProps,
    on_close: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let scope_doc = props
        .active_file_only
        .then_some(props.active_doc_id.as_deref())
        .flatten();
    let (counts, items) = build_diagnostic_display_items(
        &props.rows,
        props.filter,
        scope_doc,
        &props.collapsed_files,
    );

    let all_text: String = items
        .iter()
        .filter_map(|item| match item {
            DiagnosticDisplayItem::Diagnostic(row) => Some(format_diagnostic_row(row)),
            DiagnosticDisplayItem::FileHeader { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let has_visible_rows = !all_text.is_empty();

    let body = if items.is_empty() {
        div()
            .size_full()
            .h_flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(props.empty_label)
            .into_any_element()
    } else {
        let item_count = items.len();
        let on_send = Rc::clone(&props.on_send_to_agent);
        let on_jump = Rc::clone(&props.on_jump);
        let on_toggle_file = Rc::clone(&props.on_toggle_file);

        uniform_list("diagnostics-virtual-list", item_count, move |range, _window, cx| {
            range
                .map(|idx| match &items[idx] {
                    DiagnosticDisplayItem::FileHeader {
                        doc_id,
                        error_count,
                        warning_count,
                        collapsed,
                    } => render_file_header(
                        doc_id.clone(),
                        *error_count,
                        *warning_count,
                        *collapsed,
                        Rc::clone(&on_toggle_file),
                        cx,
                    )
                    .into_any_element(),
                    DiagnosticDisplayItem::Diagnostic(row) => render_diagnostic_row(
                        row.clone(),
                        Some(Rc::clone(&on_send)),
                        Rc::clone(&on_jump),
                        cx,
                    )
                    .into_any_element(),
                })
                .collect()
        })
        .size_full()
        .into_any_element()
    };

    let copy_all = all_text.clone();
    let send_all = all_text;
    let on_send_all = Rc::clone(&props.on_send_to_agent);
    let on_filter_all = Rc::clone(&props.on_filter);
    let on_filter_err = Rc::clone(&props.on_filter);
    let on_filter_warn = props.on_filter;
    let on_toggle_scope = props.on_toggle_active_file;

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
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(props.title),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .text_xs()
                                        .text_color(if counts.errors > 0 {
                                            cx.theme().danger
                                        } else {
                                            cx.theme().muted_foreground
                                        })
                                        .child(Icon::new(LucideIcon::CircleX).xsmall())
                                        .child(counts.errors.to_string()),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .text_xs()
                                        .text_color(if counts.warnings > 0 {
                                            cx.theme().warning
                                        } else {
                                            cx.theme().muted_foreground
                                        })
                                        .child(Icon::new(LucideIcon::TriangleAlert).xsmall())
                                        .child(counts.warnings.to_string()),
                                ),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    Button::new("diagnostics-filter-all")
                                        .ghost()
                                        .xsmall()
                                        .selected(props.filter == DiagnosticsFilter::All)
                                        .label("All")
                                        .on_click(move |_, window, cx| {
                                            on_filter_all(DiagnosticsFilter::All, window, cx);
                                        }),
                                )
                                .child(
                                    Button::new("diagnostics-filter-errors")
                                        .ghost()
                                        .xsmall()
                                        .selected(props.filter == DiagnosticsFilter::Errors)
                                        .label("Errors")
                                        .on_click(move |_, window, cx| {
                                            on_filter_err(DiagnosticsFilter::Errors, window, cx);
                                        }),
                                )
                                .child(
                                    Button::new("diagnostics-filter-warnings")
                                        .ghost()
                                        .xsmall()
                                        .selected(props.filter == DiagnosticsFilter::Warnings)
                                        .label("Warnings")
                                        .on_click(move |_, window, cx| {
                                            on_filter_warn(DiagnosticsFilter::Warnings, window, cx);
                                        }),
                                )
                                .when(props.active_doc_id.is_some(), |el| {
                                    el.child(
                                        Button::new("diagnostics-scope-current-file")
                                            .ghost()
                                            .xsmall()
                                            .selected(props.active_file_only)
                                            .label("Current File")
                                            .on_click(move |_, window, cx| {
                                                on_toggle_scope(window, cx);
                                            }),
                                    )
                                }),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .when(has_visible_rows, |el| {
                            el.child(
                                Button::new("diagnostics-copy-all")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(LucideIcon::Copy).xsmall())
                                    .label("Copy all")
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copy_all.clone(),
                                        ));
                                    }),
                            )
                            .child(
                                Button::new("diagnostics-send-all")
                                    .ghost()
                                    .xsmall()
                                    .icon(Icon::new(LucideIcon::Sparkles).xsmall())
                                    .label("Send to Agent")
                                    .on_click(move |_, window, cx| {
                                        on_send_all(send_all.clone(), window, cx);
                                    }),
                            )
                        })
                        .child(
                            Button::new("diagnostics-panel-close")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .on_click(on_close),
                        ),
                ),
        )
        .child(div().flex_1().min_h_0().w_full().child(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, doc_id: &str, severity: Severity, line: u32) -> DiagnosticRow {
        DiagnosticRow {
            id: SharedString::from(id.to_owned()),
            doc_id: SharedString::from(doc_id.to_owned()),
            line,
            col: 1,
            severity,
            code: SharedString::from("test"),
            message: SharedString::from(format!("msg {id}")),
            location: SharedString::from(format!("{doc_id}:{line}:1")),
        }
    }

    #[test]
    fn groups_by_file_counts_severities_and_respects_collapse() {
        let rows = vec![
            row("1", "b.md", Severity::Warning, 5),
            row("2", "a.typ", Severity::Error, 2),
            row("3", "a.typ", Severity::Warning, 8),
        ];
        let mut collapsed = HashSet::new();
        collapsed.insert("a.typ".to_owned());

        let (counts, items) =
            build_diagnostic_display_items(&rows, DiagnosticsFilter::All, None, &collapsed);
        assert_eq!(counts, DiagnosticCounts { errors: 1, warnings: 2 });
        assert_eq!(items.len(), 3);
        assert!(matches!(
            &items[0],
            DiagnosticDisplayItem::FileHeader {
                doc_id,
                error_count: 1,
                warning_count: 1,
                collapsed: true,
            } if doc_id.as_ref() == "a.typ"
        ));
        assert!(matches!(
            &items[1],
            DiagnosticDisplayItem::FileHeader {
                doc_id,
                error_count: 0,
                warning_count: 1,
                collapsed: false,
            } if doc_id.as_ref() == "b.md"
        ));
        assert!(matches!(
            &items[2],
            DiagnosticDisplayItem::Diagnostic(r) if r.id.as_ref() == "1"
        ));
    }

    #[test]
    fn filters_by_severity_and_active_file() {
        let rows = vec![
            row("1", "a.typ", Severity::Error, 2),
            row("2", "a.typ", Severity::Warning, 4),
            row("3", "b.md", Severity::Error, 1),
        ];
        let collapsed = HashSet::new();

        let (counts, items) = build_diagnostic_display_items(
            &rows,
            DiagnosticsFilter::Errors,
            Some("a.typ"),
            &collapsed,
        );
        assert_eq!(counts, DiagnosticCounts { errors: 1, warnings: 1 });
        assert_eq!(items.len(), 2);
        assert!(matches!(
            &items[1],
            DiagnosticDisplayItem::Diagnostic(r) if r.id.as_ref() == "1"
        ));
    }
}
