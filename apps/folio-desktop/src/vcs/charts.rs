//! Source Control analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`).

use std::collections::BTreeMap;

use crate::shell::FolioShell;
use crate::vcs::panel::{GitChartKind, lane_color};
use folio_vcs::FileStatus;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::{AreaChart, BarChart, LineChart, PieChart};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, linear_color_stop,
    linear_gradient, px,
};

#[derive(Clone)]
struct ActivityPoint {
    label: SharedString,
    commits: f64,
    cumulative: f64,
}

#[derive(Clone)]
struct AuthorSlice {
    author: SharedString,
    commits: f64,
    color: Hsla,
}

#[derive(Clone)]
struct StatusSlice {
    label: SharedString,
    count: f32,
    color: Hsla,
}

impl FolioShell {
    fn build_commit_activity_points(&self, max_buckets: usize) -> Vec<ActivityPoint> {
        let mut buckets: Vec<(SharedString, f64)> = Vec::new();
        for row in &self.commit_graph {
            let lbl: SharedString = row.commit.relative_date.clone().into();
            if let Some(existing) = buckets.iter_mut().find(|(l, _)| *l == lbl) {
                existing.1 += 1.0;
            } else if buckets.len() < max_buckets {
                buckets.push((lbl, 1.0));
            }
        }
        buckets.reverse();
        let mut running = 0.0_f64;
        buckets
            .into_iter()
            .map(|(label, commits)| {
                running += commits;
                ActivityPoint {
                    label,
                    commits,
                    cumulative: running,
                }
            })
            .collect()
    }

    fn build_author_bars(&self, max_authors: usize, cx: &Context<Self>) -> Vec<AuthorSlice> {
        let mut counts: BTreeMap<String, f64> = BTreeMap::new();
        for row in &self.commit_graph {
            *counts.entry(row.commit.author_name.clone()).or_insert(0.0) += 1.0;
        }
        let mut sorted: Vec<(String, f64)> = counts.into_iter().collect();
        sorted.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        sorted.truncate(max_authors);
        sorted
            .into_iter()
            .enumerate()
            .map(|(idx, (author, commits))| AuthorSlice {
                author: author.into(),
                commits,
                color: lane_color(idx, cx),
            })
            .collect()
    }

    fn build_working_tree_slices(&self, cx: &Context<Self>) -> Vec<StatusSlice> {
        let Some(status) = &self.git_status else {
            return Vec::new();
        };
        let mut staged_n = 0_u32;
        let mut modified_n = 0_u32;
        let mut untracked_n = 0_u32;
        let mut deleted_n = 0_u32;
        for entry in status.entries() {
            if entry.staged().is_some() {
                staged_n += 1;
            }
            if let Some(st) = entry.unstaged() {
                match st {
                    FileStatus::Untracked | FileStatus::Added => untracked_n += 1,
                    FileStatus::Deleted | FileStatus::Conflicted => deleted_n += 1,
                    FileStatus::Modified | FileStatus::Renamed => modified_n += 1,
                }
            }
        }
        let mut out = Vec::new();
        if staged_n > 0 {
            out.push(StatusSlice {
                label: "Staged".into(),
                #[expect(clippy::cast_precision_loss)]
                count: staged_n as f32,
                color: cx.theme().success,
            });
        }
        if modified_n > 0 {
            out.push(StatusSlice {
                label: "Modified".into(),
                #[expect(clippy::cast_precision_loss)]
                count: modified_n as f32,
                color: cx.theme().warning,
            });
        }
        if untracked_n > 0 {
            out.push(StatusSlice {
                label: "Untracked".into(),
                #[expect(clippy::cast_precision_loss)]
                count: untracked_n as f32,
                color: cx.theme().info,
            });
        }
        if deleted_n > 0 {
            out.push(StatusSlice {
                label: "Deleted".into(),
                #[expect(clippy::cast_precision_loss)]
                count: deleted_n as f32,
                color: cx.theme().danger,
            });
        }
        out
    }

    fn render_chart_selector_pills(&self, prefix: &str, cx: &mut Context<Self>) -> AnyElement {
        let items = [
            (GitChartKind::All, "All"),
            (GitChartKind::CommitActivity, "Activity"),
            (GitChartKind::Authors, "Authors"),
            (GitChartKind::WorkingTree, "Status"),
            (GitChartKind::CommitGrowth, "Growth"),
        ];
        let mut row = div().h_flex().items_center().gap_1().flex_wrap();
        for (kind, label) in items {
            let selected = self.git_chart_kind == kind;
            row = row.child(
                Button::new(SharedString::from(format!("{prefix}-chart-kind-{label}")))
                    .ghost()
                    .xsmall()
                    .selected(selected)
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.git_chart_kind = kind;
                        cx.notify();
                    })),
            );
        }
        row.into_any_element()
    }

    fn render_chart_card(
        title: &str,
        subtitle: &str,
        height_px: f32,
        chart: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .p_2p5()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .v_flex()
            .gap_1p5()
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
                            .text_color(cx.theme().foreground)
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(cx.theme().muted_foreground)
                            .child(subtitle.to_owned()),
                    ),
            )
            .child(div().w_full().h(px(height_px)).child(chart))
            .into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    fn render_selected_charts(&self, wide: bool, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut cards = Vec::new();
        let chart_h = if wide { 210.0 } else { 112.0 };
        let tick_count = if wide { 6 } else { 3 };
        let primary = cx.theme().primary;
        let info = cx.theme().info;

        let show_activity = matches!(
            self.git_chart_kind,
            GitChartKind::All | GitChartKind::CommitActivity
        );
        let show_authors = matches!(self.git_chart_kind, GitChartKind::All | GitChartKind::Authors);
        let show_status = matches!(
            self.git_chart_kind,
            GitChartKind::All | GitChartKind::WorkingTree
        );
        let show_growth = matches!(
            self.git_chart_kind,
            GitChartKind::All | GitChartKind::CommitGrowth
        );

        let activity = self.build_commit_activity_points(if wide { 12 } else { 7 });
        if show_activity && activity.len() >= 2 {
            let area = AreaChart::new(activity.clone())
                .id(if wide {
                    "vcs-full-area-activity"
                } else {
                    "vcs-side-area-activity"
                })
                .x(|p| p.label.clone())
                .y(|p| p.commits)
                .name("Commits")
                .stroke(primary)
                .fill(linear_gradient(
                    0.0,
                    linear_color_stop(primary.opacity(0.38), 0.0),
                    linear_color_stop(primary.opacity(0.02), 1.0),
                ))
                .natural()
                .x_tick_count(tick_count)
                .grid(wide)
                .appear(false)
                .tooltip_title(|p| p.label.clone())
                .tooltip_value(|_, _, val| format!("{val:.0} commits").into())
                .into_any_element();
            cards.push(Self::render_chart_card(
                "Commit Activity",
                "AreaChart (Visitors)",
                chart_h,
                area,
                cx,
            ));
        }

        let authors = self.build_author_bars(if wide { 8 } else { 5 }, cx);
        if show_authors && !authors.is_empty() {
            let bar = BarChart::new(authors)
                .id(if wide {
                    "vcs-full-bar-authors"
                } else {
                    "vcs-side-bar-authors"
                })
                .band(|a| a.author.clone())
                .value(|a| a.commits)
                .fill(|a, _, _, _| a.color)
                .grid(wide)
                .appear(false)
                .into_any_element();
            cards.push(Self::render_chart_card(
                "Commits by Author",
                "BarChart",
                chart_h,
                bar,
                cx,
            ));
        }

        let status_slices = self.build_working_tree_slices(cx);
        if show_status && !status_slices.is_empty() {
            let pie = PieChart::new(status_slices)
                .id(if wide {
                    "vcs-full-pie-status"
                } else {
                    "vcs-side-pie-status"
                })
                .value(|s| s.count)
                .color(|s| s.color)
                .label(|s| format!("{} ({:.0})", s.label, s.count).into())
                .inner_radius_ratio(0.55)
                .pad_angle(0.03)
                .appear(false)
                .tooltip_name(|s| s.label.clone())
                .tooltip_value(|_, val, pct| format!("{val:.0} files ({pct:.0}%)").into())
                .into_any_element();
            cards.push(Self::render_chart_card(
                "Working Tree Breakdown",
                "PieChart",
                chart_h,
                pie,
                cx,
            ));
        }

        if show_growth && activity.len() >= 2 {
            let line = LineChart::new(activity)
                .id(if wide {
                    "vcs-full-line-growth"
                } else {
                    "vcs-side-line-growth"
                })
                .x(|p| p.label.clone())
                .y(|p| p.cumulative)
                .name("Total Commits")
                .stroke(info)
                .natural()
                .dot()
                .x_tick_count(tick_count)
                .grid(wide)
                .appear(false)
                .tooltip_title(|p| p.label.clone())
                .tooltip_value(|_, val| format!("{val:.0} cumulative").into())
                .into_any_element();
            cards.push(Self::render_chart_card(
                "Cumulative Commit Growth",
                "LineChart",
                chart_h,
                line,
                cx,
            ));
        }

        cards
    }

    pub(crate) fn render_git_charts_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(cx.theme().muted_foreground)
                    .child("Git Plots"),
            )
            .child(
                Button::new("open-full-git-charts")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Maximize)
                    .label("Open Dashboard")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.selected_commit = None;
                        this.active_diff = None;
                        this.uncommitted_view_open = false;
                        this.git_graph_open = false;
                        this.git_charts_open = true;
                        cx.notify();
                    })),
            );

        let selector = self.render_chart_selector_pills("side", cx);
        let cards = self.render_selected_charts(false, cx);

        let mut col = div().v_flex().gap_2().w_full().child(header).child(selector);
        if cards.is_empty() {
            col = col.child(
                div()
                    .p_3()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Not enough Git data to render this chart yet."),
            );
        } else {
            for card in cards {
                col = col.child(card);
            }
        }
        col
    }

    pub(crate) fn render_full_git_charts_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .w_full()
            .h_flex()
            .items_center()
            .justify_between()
            .px_4()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().title_bar)
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(LucideIcon::Activity).small())
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(cx.theme().foreground)
                            .child("Source Control Charts"),
                    )
                    .children(self.git_branch.as_ref().map(|b| {
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(cx.theme().radius)
                            .bg(cx.theme().primary.opacity(0.15))
                            .text_xs()
                            .text_color(cx.theme().primary)
                            .child(SharedString::from(b.clone()))
                    })),
            )
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(self.render_chart_selector_pills("full", cx))
                    .child(
                        Button::new("close-full-git-charts")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.git_charts_open = false;
                                cx.notify();
                            })),
                    ),
            );

        let cards = self.render_selected_charts(true, cx);
        let mut body = div()
            .id("full-git-charts-scroll")
            .flex_1()
            .min_h_0()
            .w_full()
            .p_4()
            .v_flex()
            .gap_4()
            .overflow_y_scroll();

        if cards.is_empty() {
            body = body.child(
                div()
                    .p_6()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Not enough Git history or working tree changes to plot yet."),
            );
        } else {
            // Consume `cards` cleanly in pairs for a 2-column dashboard grid.
            let mut iter = cards.into_iter();
            while let Some(first) = iter.next() {
                let mut row = div().w_full().h_flex().gap_4().child(div().flex_1().min_w_0().child(first));
                if let Some(second) = iter.next() {
                    row = row.child(div().flex_1().min_w_0().child(second));
                }
                body = body.child(row);
            }
        }

        div()
            .size_full()
            .v_flex()
            .bg(cx.theme().background)
            .child(header)
            .child(body)
    }
}
