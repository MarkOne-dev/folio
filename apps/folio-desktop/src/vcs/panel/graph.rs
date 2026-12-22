//! Helper types, visual branch graph lanes, and Commit Detail view for Source Control.


use folio_vcs::GraphRow;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::gpui::{PathBuilder, canvas, point};
use gpui_kit::{
    App, Bounds, FontWeight, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _, Window, div, px,
};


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
