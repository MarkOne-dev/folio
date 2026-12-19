//! Helper types, visual branch graph lanes, and Commit Detail view for Source Control.

use std::path::PathBuf;
use std::sync::Arc;

use folio_vcs::{CommitDetail, FileStatus, GraphRow};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::diff::{Diff, DiffMode, DiffState};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _};
use gpui_kit::gpui::{PathBuilder, canvas, point};
use gpui_kit::{
    App, Bounds, ClickEvent, ClipboardItem, ElementId, Entity, FontWeight, Hsla, Image,
    ImageSource, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, px,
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
    /// Interactive Git analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`).
    Charts,
}

/// Selected plot filter inside the Git Charts view.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GitChartKind {
    /// Show all Git plots together.
    #[default]
    All,
    /// Commit activity trend (`AreaChart` Visitors-style).
    CommitActivity,
    /// Commits grouped by author (`BarChart`).
    Authors,
    /// Working tree file status breakdown (`PieChart` donut).
    WorkingTree,
    /// Cumulative commit count over history (`LineChart`).
    CommitGrowth,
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

/// Renders the dashed uncommitted-changes node at the top of the Git Graph.
pub fn render_uncommitted_graph_lane(row_height: f32, lane_width: f32, cx: &App) -> impl IntoElement {
    let color = cx.theme().warning;
    let bg_color = cx.theme().background;
    let node_size = 9.0_f32;
    let node_left = 0.5 * lane_width - node_size * 0.5;

    div()
        .relative()
        .w(px(lane_width))
        .h(px(row_height))
        .flex_shrink_0()
        .child(
            canvas(
                move |_, _, _| (),
                move |bounds: Bounds<_>, (), window: &mut Window, _| {
                    let origin = bounds.origin;
                    let h = f32::from(bounds.size.height);
                    let mid_y = origin.y + px(h * 0.5);
                    let bottom_y = origin.y + px(h);
                    let x = origin.x + px(lane_width * 0.5);
                    let mut builder = PathBuilder::stroke(px(2.0));
                    builder.move_to(point(x, mid_y));
                    builder.line_to(point(x, bottom_y));
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color.opacity(0.65));
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(px(node_left))
                .top_0()
                .bottom_0()
                .w(px(node_size))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(node_size))
                        .h(px(node_size))
                        .rounded_full()
                        .border_2()
                        .border_color(color)
                        .bg(bg_color),
                ),
        )
}

/// Renders the visual branch lane curves and node circle at a custom row height and lane width.
pub fn render_graph_lanes_sized(
    row: &GraphRow,
    row_height: f32,
    lane_width: f32,
    cx: &App,
) -> impl IntoElement {
    let total_lanes = row.active_lanes.clamp(1, 14);
    #[expect(clippy::cast_precision_loss)]
    let total_w = total_lanes as f32 * lane_width;
    let incoming = row.incoming_lanes.clone();
    let outgoing = row.outgoing_edges.clone();
    let node_lane = row.lane;
    let is_merge = row.commit.is_merge();
    let is_head = row.commit.refs.iter().any(|r| r.contains("HEAD"));
    let bg_color = cx.theme().background;
    let incoming_colors: Vec<Hsla> = (0..total_lanes).map(|i| lane_color(i, cx)).collect();
    let node_color = lane_color(node_lane, cx);

    let node_size: f32 = if is_merge { 11.0 } else { 9.0 };
    #[expect(clippy::cast_precision_loss)]
    let node_left = (node_lane as f32 + 0.5) * lane_width - node_size * 0.5;

    let mut node_el = div()
        .w(px(node_size))
        .h(px(node_size))
        .rounded_full()
        .border_2()
        .border_color(node_color)
        .bg(if is_head { node_color } else { bg_color })
        .flex()
        .items_center()
        .justify_center();

    if is_merge && !is_head {
        node_el = node_el.child(div().w(px(3.0)).h(px(3.0)).rounded_full().bg(node_color));
    }

    div()
        .relative()
        .w(px(total_w))
        .h(px(row_height))
        .flex_shrink_0()
        .child(
            canvas(
                move |_, _, _| (),
                move |bounds: Bounds<_>, (), window: &mut Window, _| {
                    let origin = bounds.origin;
                    let h = f32::from(bounds.size.height);
                    let mid_y = origin.y + px(h * 0.5);
                    let top_y = origin.y;
                    let bottom_y = origin.y + px(h);
                    let half_h = h * 0.5;
                    let lane_x = |idx: usize| -> gpui_kit::Pixels {
                        #[expect(clippy::cast_precision_loss)]
                        let center = (idx as f32 + 0.5) * lane_width;
                        origin.x + px(center)
                    };

                    // 1. Incoming vertical lines from the row above to the row midpoint.
                    for (idx, has_in) in incoming.iter().enumerate() {
                        if !has_in {
                            continue;
                        }
                        let x = lane_x(idx);
                        let mut builder = PathBuilder::stroke(px(2.0));
                        builder.move_to(point(x, top_y));
                        builder.line_to(point(x, mid_y));
                        if let Ok(path) = builder.build() {
                            let color = incoming_colors
                                .get(idx)
                                .copied()
                                .unwrap_or(node_color);
                            window.paint_path(path, color.opacity(0.8));
                        }
                    }

                    // 2. Outgoing edges from midpoint down to the next row (straight or Bezier).
                    for edge in &outgoing {
                        let x0 = lane_x(edge.from_lane);
                        let x1 = lane_x(edge.to_lane);
                        let mut builder = PathBuilder::stroke(px(2.0));
                        builder.move_to(point(x0, mid_y));
                        if edge.from_lane == edge.to_lane {
                            builder.line_to(point(x1, bottom_y));
                        } else {
                            let ctrl1 = point(x0, mid_y + px(half_h * 0.65));
                            let ctrl2 = point(x1, bottom_y - px(half_h * 0.65));
                            builder.cubic_bezier_to(point(x1, bottom_y), ctrl1, ctrl2);
                        }
                        if let Ok(path) = builder.build() {
                            let color = incoming_colors
                                .get(edge.color_lane)
                                .copied()
                                .unwrap_or(node_color);
                            window.paint_path(path, color.opacity(0.8));
                        }
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(px(node_left))
                .top_0()
                .bottom_0()
                .w(px(node_size))
                .flex()
                .items_center()
                .justify_center()
                .child(node_el),
        )
}

/// Renders semantic branch, remote, `HEAD`, and tag pill badges for a commit's Git refs.
pub fn render_git_ref_badges(refs: &[String], max_badges: usize, cx: &App) -> impl IntoElement {
    let mut strip = div().h_flex().items_center().gap_1().flex_wrap();
    for raw in refs.iter().take(max_badges) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (bg, border, text_color) = if trimmed.starts_with("HEAD ->") || trimmed == "HEAD" {
            (
                cx.theme().primary.opacity(0.18),
                cx.theme().primary.opacity(0.55),
                cx.theme().primary,
            )
        } else if trimmed.starts_with("tag:") {
            (
                cx.theme().warning.opacity(0.15),
                cx.theme().warning.opacity(0.45),
                cx.theme().warning,
            )
        } else if trimmed.contains('/') {
            (
                cx.theme().info.opacity(0.14),
                cx.theme().info.opacity(0.4),
                cx.theme().info,
            )
        } else {
            (
                cx.theme().success.opacity(0.14),
                cx.theme().success.opacity(0.45),
                cx.theme().success,
            )
        };
        strip = strip.child(
            div()
                .px_1p5()
                .py_0p5()
                .rounded(cx.theme().radius)
                .border_1()
                .border_color(border)
                .bg(bg)
                .text_size(px(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(text_color)
                .child(SharedString::from(trimmed.to_owned())),
        );
    }
    strip
}

/// Loading and size-guard state for the active commit diff pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitDiffStatus {
    /// Diff is ready to display (empty if no patch rows exist).
    Ready,
    /// Metadata or patch is currently loading in the background.
    Loading,
    /// Patch exceeded the auto-parse threshold and awaits explicit opt-in.
    LargeSkipped {
        /// Human-readable patch size (for example `315 KB`).
        size_label: SharedString,
    },
}

/// Localized labels used inside the Commit Detail view.
pub struct CommitDetailLabels {
    /// Heading above the changed files list.
    pub files_heading: SharedString,
    /// Button label showing all files in the commit diff.
    pub all_files: SharedString,
    /// Tooltip for copying the full commit hash.
    pub copy_hash_tooltip: SharedString,
    /// Toggle label for Unified diff mode.
    pub mode_unified: SharedString,
    /// Toggle label for Split diff mode.
    pub mode_split: SharedString,
    /// Empty state message when no diff content is available.
    pub empty_diff: SharedString,
    /// Status text shown while loading a diff in the background.
    pub loading_diff: SharedString,
    /// Warning message when a large patch is skipped automatically.
    pub large_diff_warning: SharedString,
    /// Button label to explicitly load a skipped large patch.
    pub load_anyway: SharedString,
}

/// Callbacks wired from the shell into the Commit Detail view.
pub struct CommitDetailActions<F, M, T, L, C> {
    /// Invoked when the user selects a single file or resets to all files (`None`).
    pub select_file: F,
    /// Invoked when the user switches between Unified and Split diff modes.
    pub set_mode: M,
    /// Invoked when the user collapses or expands all diff files / sidebar.
    pub toggle_collapse: T,
    /// Invoked when the user clicks "Load diff" on a skipped large patch.
    pub load_large: L,
    /// Invoked when the user closes the Commit Detail view.
    pub close: C,
}

/// Renders a Zed-style Commit Detail view with compact header, file stats sidebar, and `Diff`.
// Declarative view layout for commit header, author avatar, file stats sidebar, and diff.
#[expect(clippy::too_many_lines, clippy::too_many_arguments)]
pub fn render_commit_detail<F, M, T, L, C>(
    detail: &CommitDetail,
    author_avatar: Option<Arc<Image>>,
    selected_file: Option<&str>,
    files_collapsed: bool,
    diff_status: &CommitDiffStatus,
    diff_state: &Entity<DiffState>,
    labels: &CommitDetailLabels,
    actions: CommitDetailActions<F, M, T, L, C>,
    cx: &App,
) -> impl IntoElement
where
    F: Fn(Option<String>, &mut Window, &mut App) + 'static,
    M: Fn(DiffMode, &mut Window, &mut App) + 'static,
    T: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    L: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    C: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let CommitDetailActions {
        select_file: on_select_file,
        set_mode: on_set_mode,
        toggle_collapse: on_toggle_collapse,
        load_large: on_load_large,
        close: on_close,
    } = actions;
    let summary = &detail.summary;
    let initials = summary.author_initials();
    let avatar_bg = lane_color(summary.author_email.len(), cx);
    let full_hash = summary.hash.clone();
    let diff_read = diff_state.read(cx);
    let has_diff = !diff_read.files().is_empty();
    let current_mode = diff_read.mode();

    let on_select_file = std::rc::Rc::new(on_select_file);
    let on_set_mode = std::rc::Rc::new(on_set_mode);
    let on_set_unified = std::rc::Rc::clone(&on_set_mode);
    let on_set_split = on_set_mode;
    let on_select_all = std::rc::Rc::clone(&on_select_file);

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

    let mut files_list = div().v_flex().w_full().min_w_0().gap_0p5();
    for stat in &detail.file_stats {
        let is_active = selected_file == Some(stat.path.as_str());
        let path_for_click = stat.path.clone();
        let on_pick = std::rc::Rc::clone(&on_select_file);
        let row_bg = if is_active {
            cx.theme().secondary
        } else {
            cx.theme().sidebar
        };
        let row_id = ElementId::Name(format!("commit-file:{}", stat.path).into());

        let stats_badge = match (stat.additions, stat.deletions) {
            (Some(add), Some(del)) => div()
                .h_flex()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .text_xs()
                .children((add > 0).then(|| {
                    div()
                        .text_color(cx.theme().success)
                        .child(SharedString::from(format!("+{add}")))
                }))
                .children((del > 0).then(|| {
                    div()
                        .text_color(cx.theme().danger)
                        .child(SharedString::from(format!("-{del}")))
                }))
                .into_any_element(),
            _ => div()
                .flex_shrink_0()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child("bin")
                .into_any_element(),
        };

        files_list = files_list.child(
            div()
                .id(row_id)
                .w_full()
                .min_w_0()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(row_bg)
                .cursor_pointer()
                .hover(|style| style.bg(cx.theme().secondary))
                .on_click(move |_, window, cx| {
                    on_pick(Some(path_for_click.clone()), window, cx);
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(if is_active {
                            cx.theme().foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .truncate()
                        .child(SharedString::from(stat.path.clone())),
                )
                .child(stats_badge),
        );
    }

    let diff_body = match diff_status {
        CommitDiffStatus::Loading => div()
            .size_full()
            .p_4()
            .v_flex()
            .gap_2p5()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(labels.loading_diff.clone()),
            )
            .child(Skeleton::new().w_1_2().h(px(16.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().secondary().w_full().h(px(12.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().w_4_5().h(px(12.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().secondary().w_full().h(px(12.0)).rounded(cx.theme().radius))
            .child(Skeleton::new().w_3_4().h(px(12.0)).rounded(cx.theme().radius))
            .into_any_element(),
        CommitDiffStatus::LargeSkipped { .. } => div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .gap_3()
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(labels.large_diff_warning.clone()),
            )
            .child(
                Button::new("commit-load-large-diff")
                    .primary()
                    .small()
                    .label(labels.load_anyway.clone())
                    .on_click(on_load_large),
            )
            .into_any_element(),
        CommitDiffStatus::Ready if has_diff => div()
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
            .into_any_element(),
        CommitDiffStatus::Ready => div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(labels.empty_diff.clone())
            .into_any_element(),
    };

    let total_additions: usize = detail.file_stats.iter().filter_map(|s| s.additions).sum();
    let total_deletions: usize = detail.file_stats.iter().filter_map(|s| s.deletions).sum();
    let collapse_icon = if files_collapsed {
        LucideIcon::ChevronsUpDown
    } else {
        LucideIcon::ChevronsDownUp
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
                .h(px(32.0))
                .flex_shrink_0()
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
                        .gap_1()
                        .child(
                            Button::new("commit-toggle-collapse")
                                .ghost()
                                .xsmall()
                                .icon(collapse_icon)
                                .tooltip(labels.files_heading.clone())
                                .on_click(on_toggle_collapse),
                        )
                        .child(
                            Button::new("commit-mode-unified")
                                .ghost()
                                .xsmall()
                                .selected(current_mode == DiffMode::Unified)
                                .icon(LucideIcon::Rows2)
                                .tooltip(labels.mode_unified.clone())
                                .on_click(move |_, window, cx| {
                                    on_set_unified(DiffMode::Unified, window, cx);
                                }),
                        )
                        .child(
                            Button::new("commit-mode-split")
                                .ghost()
                                .xsmall()
                                .selected(current_mode == DiffMode::Split)
                                .icon(LucideIcon::Columns2)
                                .tooltip(labels.mode_split.clone())
                                .on_click(move |_, window, cx| {
                                    on_set_split(DiffMode::Split, window, cx);
                                }),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .children((total_additions > 0).then(|| {
                            div()
                                .text_color(cx.theme().success)
                                .child(SharedString::from(format!("+{total_additions}")))
                        }))
                        .children((total_deletions > 0).then(|| {
                            div()
                                .text_color(cx.theme().danger)
                                .child(SharedString::from(format!("-{total_deletions}")))
                        }))
                        .child(
                            Button::new("commit-detail-close")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .on_click(on_close),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .v_flex()
                .gap_2p5()
                .px_4()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .w_full()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_3()
                                .min_w_0()
                                .child(if let Some(avatar) = author_avatar {
                                    img(ImageSource::Image(avatar))
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .border_1()
                                        .border_color(cx.theme().border)
                                        .into_any_element()
                                } else {
                                    div()
                                        .w(px(36.0))
                                        .h(px(36.0))
                                        .flex_shrink_0()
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
                                        .child(initials)
                                        .into_any_element()
                                })
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_0p5()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(cx.theme().foreground)
                                                .truncate()
                                                .child(SharedString::from(
                                                    summary.author_name.clone(),
                                                )),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().muted_foreground)
                                                .truncate()
                                                .child(SharedString::from(format!(
                                                    "{} · {}",
                                                    summary.relative_date, summary.author_email
                                                ))),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("commit-copy-hash")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Copy)
                                .label(SharedString::from(summary.short_hash.clone()))
                                .tooltip(labels.copy_hash_tooltip.clone())
                                .on_click(move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        full_hash.clone(),
                                    ));
                                }),
                        ),
                )
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .pl(px(48.0))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.theme().foreground)
                                .child(SharedString::from(summary.subject.clone())),
                        )
                        .children((!detail.body.is_empty()).then(|| {
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(SharedString::from(detail.body.clone()))
                        }))
                        .children((!summary.refs.is_empty()).then_some(refs_row)),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .w_full()
                .h_flex()
                .overflow_hidden()
                .children(
                    (!detail.file_stats.is_empty() && !files_collapsed).then(|| {
                        div()
                            .w(px(230.0))
                            .h_full()
                            .min_h_0()
                            .flex_shrink_0()
                            .v_flex()
                            .gap_1()
                            .p_2()
                            .bg(cx.theme().sidebar)
                            .border_r_1()
                            .border_color(cx.theme().border)
                            .overflow_hidden()
                            .child(
                                div()
                                    .w_full()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .px_1()
                                    .pb_1()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().muted_foreground)
                                            .child(SharedString::from(format!(
                                                "{} ({})",
                                                labels.files_heading,
                                                detail.file_stats.len()
                                            ))),
                                    )
                                    .children(selected_file.is_some().then(|| {
                                        Button::new("commit-files-all")
                                            .ghost()
                                            .xsmall()
                                            .label(labels.all_files.clone())
                                            .on_click(move |_, window, cx| {
                                                on_select_all(None, window, cx);
                                            })
                                    })),
                            )
                            .child(
                                div()
                                    .id("commit-files-scroll")
                                    .flex_1()
                                    .min_h_0()
                                    .w_full()
                                    .overflow_y_scroll()
                                    .child(files_list),
                            )
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(diff_body),
                ),
        )
}
