//! Source Control analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`, `RadarChart`)
//! and contributor insights with profile avatars and code-churn (`+`/`-`) metrics.

use crate::shell::FolioShell;
use crate::vcs::panel::GitChartKind;
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::StyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::{AreaChart, BarChart, LineChart, PieChart, RadarChart};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, linear_color_stop,
    linear_gradient,
};


impl FolioShell {
    #[expect(clippy::too_many_lines)]
    fn render_selected_charts(&self, wide: bool, cx: &Context<Self>) -> Vec<AnyElement> {
        let mut cards = Vec::new();
        let chart_h = if wide { 210.0 } else { 116.0 };
        let tick_count = if wide { 6 } else { 3 };
        let primary = cx.theme().primary;
        let info = cx.theme().info;
        let success = cx.theme().success;
        let danger = cx.theme().danger;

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

        if show_authors && let Some(contrib_card) = self.render_contributors_card(wide, cx) {
            cards.push(contrib_card);
        }

        let activity = self.build_activity_points(if wide { 14 } else { 7 });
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
                    linear_color_stop(primary.opacity(0.42), 0.0),
                    linear_color_stop(primary.opacity(0.02), 1.0),
                ))
                .y(|p| p.churn_k)
                .name("Churn (100L)")
                .stroke(info)
                .fill(linear_gradient(
                    0.0,
                    linear_color_stop(info.opacity(0.28), 0.0),
                    linear_color_stop(info.opacity(0.02), 1.0),
                ))
                .natural()
                .x_tick_count(tick_count)
                .grid(wide)
                .appear(false)
                .tooltip_title(|p| p.label.clone())
                .into_any_element();
            let legend = div()
                .h_flex()
                .items_center()
                .gap_3()
                .child(Self::render_legend_dot("Commits", primary, cx))
                .child(Self::render_legend_dot("Churn (100L)", info, cx))
                .into_any_element();
            let total_c: usize = self.commit_graph.len();
            let subtitle = format!("Recent {total_c} commits & code churn");
            cards.push(Self::render_chart_card(
                "Commit & Code Activity",
                &subtitle,
                Some(legend),
                Some(("Visitors-style multi-series trend", "Hover points for commit & churn breakdown")),
                chart_h,
                area,
                cx,
            ));
        }

        let net_bars = self.build_net_churn_bars(if wide { 12 } else { 7 });
        if (show_activity || show_authors) && !net_bars.is_empty() {
            let churn_chart = BarChart::new(net_bars)
                .id(if wide {
                    "vcs-full-bar-net-churn"
                } else {
                    "vcs-side-bar-net-churn"
                })
                .band(|b| b.label.clone())
                .value(|b| b.net)
                .fill(move |b, _, _, _| if b.net >= 0.0 { success } else { danger })
                .grid(wide)
                .appear(false)
                .tooltip_title(|b| b.label.clone())
                .tooltip_value(|b, _| {
                    format!("+{} / -{} (net {:+.0})", b.additions, b.deletions, b.net).into()
                })
                .into_any_element();
            let legend = div()
                .h_flex()
                .items_center()
                .gap_3()
                .child(Self::render_legend_dot("Net +", success, cx))
                .child(Self::render_legend_dot("Net -", danger, cx))
                .into_any_element();
            cards.push(Self::render_chart_card(
                "Net Code Churn",
                "Lines added minus deleted",
                Some(legend),
                Some(("Positive vs negative delta", "Green = net additions · Red = net deletions")),
                chart_h,
                churn_chart,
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
                .tooltip_title(|a| a.author.clone())
                .tooltip_value(|a, _| {
                    format!("{} commits (+{} / -{})", a.commits, a.additions, a.deletions).into()
                })
                .into_any_element();
            cards.push(Self::render_chart_card(
                "Commits by Author",
                "Top contributors",
                None,
                None,
                chart_h,
                bar,
                cx,
            ));
        }

        if show_authors
            && let Some((name1, name2, radar_pts)) = self.build_contributor_radar()
        {
            let mut radar = RadarChart::new(radar_pts)
                .id(if wide {
                    "vcs-full-radar-contrib"
                } else {
                    "vcs-side-radar-contrib"
                })
                .label(|p| p.axis.clone())
                .value(|p| p.first)
                .name(name1.clone())
                .stroke(primary)
                .fill(primary.opacity(0.22))
                .max_value(100.0)
                .dot()
                .appear(false);
            let mut legend = div()
                .h_flex()
                .items_center()
                .gap_3()
                .child(Self::render_legend_dot(&name1, primary, cx));
            if !name2.is_empty() {
                radar = radar
                    .value(|p| p.second)
                    .name(name2.clone())
                    .stroke(info)
                    .fill(info.opacity(0.18));
                legend = legend.child(Self::render_legend_dot(&name2, info, cx));
            }
            cards.push(Self::render_chart_card(
                "Contributor Profile",
                "Normalized 5-axis comparison",
                Some(legend.into_any_element()),
                None,
                chart_h,
                radar.into_any_element(),
                cx,
            ));
        }

        let status_slices = self.build_working_tree_slices(cx);
        if show_status && !status_slices.is_empty() {
            let total_files: f32 = status_slices.iter().map(|s| s.count).sum();
            let top_slice = status_slices
                .iter()
                .max_by(|a, b| a.count.total_cmp(&b.count))
                .map(|s| {
                    let pct = if total_files > 0.0 {
                        (s.count / total_files) * 100.0
                    } else {
                        0.0
                    };
                    (s.label.clone(), pct)
                });
            let pie = PieChart::new(status_slices)
                .id(if wide {
                    "vcs-full-pie-status"
                } else {
                    "vcs-side-pie-status"
                })
                .value(|s| s.count)
                .color(|s| s.color)
                .label(|s| format!("{} ({:.0})", s.label, s.count).into())
                .inner_radius_ratio(0.58)
                .pad_angle(0.03)
                .appear(false)
                .tooltip_name(|s| s.label.clone())
                .tooltip_value(|_, val, pct| format!("{val:.0} files ({pct:.0}%)").into())
                .into_any_element();
            let footer_text = top_slice.map(|(lbl, pct)| format!("{lbl} leads at {pct:.0}%"));
            cards.push(Self::render_chart_card(
                "Working Tree Share",
                "Uncommitted file breakdown",
                None,
                footer_text
                    .as_deref()
                    .map(|t| (t, "Staged vs Modified vs Untracked")),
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
                None,
                None,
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
                    .child("Git Insights"),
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
                        this.refresh_repo_insights(cx);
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
                    .child(if self.insights_loading {
                        "Analyzing repository history…"
                    } else {
                        "Not enough Git data to render this chart yet."
                    }),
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
                            .child("Source Control Insights & Charts"),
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
                    .child(if self.insights_loading {
                        "Analyzing commits and code churn…"
                    } else {
                        "Not enough Git history or working tree changes to plot yet."
                    }),
            );
        } else {
            let mut iter = cards.into_iter();
            while let Some(first) = iter.next() {
                let mut row = div()
                    .w_full()
                    .h_flex()
                    .items_start()
                    .gap_4()
                    .child(div().flex_1().min_w_0().child(first));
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
