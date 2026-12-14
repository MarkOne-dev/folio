//! Helper types, visual branch graph lanes, and Commit Detail view for Source Control.

use std::path::PathBuf;

use folio_vcs::{CommitDetail, FileStatus, GraphRow};
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{Diff, DiffState};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::{
    App, ClickEvent, Entity, FontWeight, Hsla, IntoElement, ParentElement as _, SharedString,
    Styled as _, Window, div, px,
};

/// Active tab displayed inside the Source Control sidebar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitSidebarTab {
    /// Working tree staged and unstaged changes.
    #[default]
    Changes,
    /// Linear commit history list (commits only).
    History,
    /// Visual commit graph / branch tree across branches.
    Graph,
}

/// Compact single-character badge letter representing a Git file status.
#[must_use]
pub const fn status_letter(status: FileStatus) -> &'static str {
    match status {
        FileStatus::Added => "A",
        FileStatus::Modified => "M",
        FileStatus::Deleted => "D",
        FileStatus::Renamed => "R",
        FileStatus::Untracked => "U",
        FileStatus::Conflicted => "C",
    }
}

/// Identifies a file currently displayed in the main Diff viewer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveDiff {
    /// Repository-relative path of the diffed file.
    pub path: PathBuf,
    /// Whether the diff compares staged index vs `HEAD`.
    pub staged: bool,
    /// Display label shown in the diff header.
    pub label: SharedString,
}

/// Picks a theme-adaptive semantic color for a graph lane index.
#[must_use]
pub fn lane_color(lane: usize, cx: &App) -> Hsla {
    match lane % 5 {
        0 => cx.theme().primary,
        1 => cx.theme().info,
        2 => cx.theme().success,
        3 => cx.theme().warning,
        _ => cx.theme().danger,
    }
}

/// Renders the visual branch lane columns and node circle for a single commit row.
pub fn render_graph_lanes(row: &GraphRow, cx: &App) -> impl IntoElement {
    let total = row.active_lanes.clamp(1, 6);
    let mut container = div().h_flex().items_center().h(px(36.0)).flex_shrink_0();

    for lane_idx in 0..total {
        let color = lane_color(lane_idx, cx);
        let has_line = row.lane_lines.get(lane_idx).copied().unwrap_or(false);
        let is_node = lane_idx == row.lane;
        let node_size = if row.commit.is_merge() {
            px(9.0)
        } else {
            px(7.0)
        };

        let mut cell = div()
            .relative()
            .w(px(12.0))
            .h_full()
            .flex()
            .items_center()
            .justify_center();

        if has_line || is_node {
            cell = cell.child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .w(px(2.0))
                    .bg(color.opacity(0.65)),
            );
        }

        if is_node {
            cell = cell.child(
                div()
                    .relative()
                    .w(node_size)
                    .h(node_size)
                    .rounded_full()
                    .bg(color)
                    .border_1()
                    .border_color(cx.theme().background),
            );
        }

        container = container.child(cell);
    }

    container
}

/// Renders the full Commit Detail view with author avatar, metadata, files, and native `Diff`.
// Declarative view layout for commit header, author avatar, metadata, files, and diff.
#[expect(clippy::too_many_lines)]
pub fn render_commit_detail(
    detail: &CommitDetail,
    diff_state: &Entity<DiffState>,
    files_heading: SharedString,
    empty_diff_label: SharedString,
    on_close: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let summary = &detail.summary;
    let initials = summary.author_initials();
    let avatar_bg = lane_color(summary.author_email.len(), cx);
    let has_diff = !diff_state.read(cx).files().is_empty();

    let mut refs_row = div().h_flex().items_center().gap_1().flex_wrap();
    for ref_label in &summary.refs {
        refs_row = refs_row.child(
            div()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(SharedString::from(ref_label.clone())),
        );
    }

    let mut files_row = div().v_flex().gap_1().max_h(px(120.0)).overflow_hidden();
    for file in detail.files_changed.iter().take(12) {
        files_row = files_row.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .truncate()
                .child(SharedString::from(file.clone())),
        );
    }
    let remaining_files = detail.files_changed.len().saturating_sub(12);
    if remaining_files > 0 {
        files_row = files_row.child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(format!("+{remaining_files}"))),
        );
    }

    let diff_body = if has_diff {
        div()
            .size_full()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .child(
                Diff::new(diff_state)
                    .size_full()
                    .soft_wrap(true)
                    .sticky_header(false),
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
            .child(empty_diff_label)
            .into_any_element()
    };

    div()
        .size_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .v_flex()
        .bg(cx.theme().background)
        .child(
            div()
                .w_full()
                .h(px(36.0))
                .h_flex()
                .items_center()
                .justify_between()
                .px_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(cx.theme().muted_foreground)
                        .child(SharedString::from(summary.short_hash.clone())),
                )
                .child(
                    Button::new("commit-detail-close")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(on_close),
                ),
        )
        .child(
            div()
                .w_full()
                .v_flex()
                .gap_3()
                .px_5()
                .py_4()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .w(px(36.0))
                                .h(px(36.0))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(avatar_bg.opacity(0.2))
                                .border_1()
                                .border_color(avatar_bg)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(initials),
                        )
                        .child(
                            div()
                                .v_flex()
                                .gap_0p5()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(cx.theme().foreground)
                                        .child(SharedString::from(summary.author_name.clone())),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(SharedString::from(format!(
                                            "{} · {}",
                                            summary.author_email, summary.relative_date
                                        ))),
                                ),
                        ),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child(SharedString::from(summary.subject.clone())),
                        )
                        .children((!detail.body.is_empty()).then(|| {
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(SharedString::from(detail.body.clone()))
                        })),
                )
                .children((!summary.refs.is_empty()).then_some(refs_row))
                .children((!detail.files_changed.is_empty()).then(|| {
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().muted_foreground)
                                .child(files_heading),
                        )
                        .child(files_row)
                })),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .overflow_hidden()
                .child(diff_body),
        )
}
