//! Source Control analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`, `RadarChart`)
//! and contributor insights with profile avatars and code-churn (`+`/`-`) metrics.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::avatars::{AvatarEntry, normalize_email};
use crate::shell::FolioShell;
use crate::vcs::panel::{GitChartKind, lane_color};
use folio_vcs::{ContributorStat, FileStatus};
use gpui_kit::assets::IconName as LucideIcon;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::{AreaChart, BarChart, LineChart, PieChart, RadarChart};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, FontWeight, Hsla, ImageSource, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div, img,
    linear_color_stop, linear_gradient, px,
};

#[derive(Clone)]
struct ActivityPoint {
    label: SharedString,
    commits: f64,
    churn_k: f64,
    cumulative: f64,
}

#[derive(Clone)]
struct NetChurnBar {
    label: SharedString,
    net: f64,
    additions: u64,
    deletions: u64,
}

#[derive(Clone)]
struct AuthorBar {
    author: SharedString,
    commits: f64,
    additions: u64,
    deletions: u64,
    color: Hsla,
}

#[derive(Clone)]
struct StatusSlice {
    label: SharedString,
    count: f32,
    color: Hsla,
}

#[derive(Clone)]
struct RadarAxisPoint {
    axis: SharedString,
    first: f64,
    second: f64,
}

impl FolioShell {
    fn build_activity_points(&self, max_buckets: usize) -> Vec<ActivityPoint> {
        if let Some(insights) = &self.repo_insights
            && !insights.timeline.is_empty()
        {
            let total = insights.timeline.len();
            let start = total.saturating_sub(max_buckets);
            let mut running = 0.0_f64;
            return insights.timeline[start..]
                .iter()
                .map(|p| {
                    #[expect(clippy::cast_precision_loss)]
                    let commits = p.commits as f64;
                    #[expect(clippy::cast_precision_loss)]
                    let churn_k = ((p.additions + p.deletions) as f64 / 100.0).max(0.1);
                    running += commits;
                    ActivityPoint {
                        label: p.label.clone().into(),
                        commits,
                        churn_k,
                        cumulative: running,
                    }
                })
                .collect();
        }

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
                    churn_k: commits,
                    cumulative: running,
                }
            })
            .collect()
    }

    fn build_net_churn_bars(&self, max_buckets: usize) -> Vec<NetChurnBar> {
        let Some(insights) = &self.repo_insights else {
            return Vec::new();
        };
        let total = insights.timeline.len();
        let start = total.saturating_sub(max_buckets);
        insights.timeline[start..]
            .iter()
            .map(|p| {
                #[expect(clippy::cast_precision_loss)]
                let net = p.additions as f64 - p.deletions as f64;
                NetChurnBar {
                    label: p.label.clone().into(),
                    net,
                    additions: p.additions,
                    deletions: p.deletions,
                }
            })
            .collect()
    }

    fn build_author_bars(&self, max_authors: usize, cx: &Context<Self>) -> Vec<AuthorBar> {
        if let Some(insights) = &self.repo_insights
            && !insights.contributors.is_empty()
        {
            return insights
                .contributors
                .iter()
                .take(max_authors)
                .enumerate()
                .map(|(idx, c)| {
                    #[expect(clippy::cast_precision_loss)]
                    let commits = c.commits as f64;
                    AuthorBar {
                        author: c.name.clone().into(),
                        commits,
                        additions: c.additions,
                        deletions: c.deletions,
                        color: lane_color(idx, cx),
                    }
                })
                .collect();
        }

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
            .map(|(idx, (author, commits))| AuthorBar {
                author: author.into(),
                commits,
                additions: 0,
                deletions: 0,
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

    fn build_contributor_radar(&self) -> Option<(String, String, Vec<RadarAxisPoint>)> {
        let insights = self.repo_insights.as_ref()?;
        let first = insights.contributors.first()?;
        let second = insights.contributors.get(1);

        let norm = |a: f64, b: f64| -> (f64, f64) {
            let max_v = a.max(b).max(1.0);
            ((a / max_v) * 100.0, (b / max_v) * 100.0)
        };
        #[expect(clippy::cast_precision_loss)]
        let (c1, c2) = norm(
            first.commits as f64,
            second.map_or(0.0, |s| s.commits as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (a1, a2) = norm(
            first.additions as f64,
            second.map_or(0.0, |s| s.additions as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (d1, d2) = norm(
            first.deletions as f64,
            second.map_or(0.0, |s| s.deletions as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (f1, f2) = norm(
            first.files_changed as f64,
            second.map_or(0.0, |s| s.files_changed as f64),
        );
        #[expect(clippy::cast_precision_loss)]
        let (i1, i2) = norm(
            (first.additions + first.deletions) as f64,
            second.map_or(0.0, |s| (s.additions + s.deletions) as f64),
        );

        let points = vec![
            RadarAxisPoint {
                axis: "Commits".into(),
                first: c1,
                second: c2,
            },
            RadarAxisPoint {
                axis: "Added".into(),
                first: a1,
                second: a2,
            },
            RadarAxisPoint {
                axis: "Deleted".into(),
                first: d1,
                second: d2,
            },
            RadarAxisPoint {
                axis: "Files".into(),
                first: f1,
                second: f2,
            },
            RadarAxisPoint {
                axis: "Impact".into(),
                first: i1,
                second: i2,
            },
        ];
        Some((
            first.name.clone(),
            second.map_or_else(String::new, |s| s.name.clone()),
            points,
        ))
    }

    fn render_chart_selector_pills(&self, prefix: &str, cx: &mut Context<Self>) -> AnyElement {
        let items = [
            (GitChartKind::All, "All"),
            (GitChartKind::CommitActivity, "Visitors"),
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
        legend: Option<AnyElement>,
        footer: Option<(&str, &str)>,
        height_px: f32,
        chart: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .w_full()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary.opacity(0.35))
            .v_flex()
            .gap_2()
            .child(
                div()
                    .w_full()
                    .h_flex()
                    .items_start()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .v_flex()
                            .gap_0p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(cx.theme().foreground)
                                    .child(title.to_owned()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(subtitle.to_owned()),
                            ),
                    )
                    .children(legend),
            )
            .child(div().w_full().h(px(height_px)).child(chart))
            .children(footer.map(|(headline, detail)| {
                div()
                    .v_flex()
                    .gap_0p5()
                    .pt_1()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(cx.theme().foreground)
                            .child(headline.to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(cx.theme().muted_foreground)
                            .child(detail.to_owned()),
                    )
            }))
            .into_any_element()
    }

    fn render_legend_dot(label: &str, color: Hsla, cx: &Context<Self>) -> AnyElement {
        div()
            .h_flex()
            .items_center()
            .gap_1()
            .child(div().w(px(7.0)).h(px(7.0)).rounded_full().bg(color))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(cx.theme().muted_foreground)
                    .child(label.to_owned()),
            )
            .into_any_element()
    }

    fn contributor_avatar_el(
        &self,
        contributor: &ContributorStat,
        idx: usize,
        size_px: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let cached = self
            .avatar_cache
            .get(&normalize_email(&contributor.email))
            .and_then(|entry| match entry {
                AvatarEntry::Loaded(img_handle) => Some(Arc::clone(img_handle)),
                AvatarEntry::Loading | AvatarEntry::Missing => None,
            });
        if let Some(avatar) = cached {
            return img(ImageSource::Image(avatar))
                .w(px(size_px))
                .h(px(size_px))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(cx.theme().border)
                .into_any_element();
        }
        let initials: String = contributor
            .name
            .split_whitespace()
            .filter_map(|part| part.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let bg = lane_color(idx, cx);
        div()
            .w(px(size_px))
            .h(px(size_px))
            .flex_shrink_0()
            .rounded_full()
            .bg(bg.opacity(0.22))
            .border_1()
            .border_color(bg.opacity(0.6))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px((size_px * 0.42).max(9.0)))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(bg)
            .child(initials)
            .into_any_element()
    }

    #[expect(clippy::too_many_lines)]
    fn render_contributors_card(&self, wide: bool, cx: &Context<Self>) -> Option<AnyElement> {
        let insights = self.repo_insights.as_ref()?;
        if insights.contributors.is_empty() {
            return None;
        }
        let max_show = if wide { 8 } else { 5 };
        let max_commits = insights
            .contributors
            .first()
            .map_or(1, |c| c.commits.max(1));

        let mut rows = div().w_full().v_flex().gap_2();
        for (idx, c) in insights.contributors.iter().take(max_show).enumerate() {
            #[expect(clippy::cast_precision_loss)]
            let ratio = (c.commits as f32 / max_commits as f32).clamp(0.06, 1.0);
            let bar_color = lane_color(idx, cx);
            let avatar = self.contributor_avatar_el(c, idx, if wide { 30.0 } else { 24.0 }, cx);

            rows = rows.child(
                div()
                    .w_full()
                    .p_2()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(cx.theme().border.opacity(0.6))
                    .bg(cx.theme().background.opacity(0.6))
                    .v_flex()
                    .gap_1()
                    .child(
                        div()
                            .w_full()
                            .h_flex()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .flex_1()
                                    .child(avatar)
                                    .child(
                                        div()
                                            .v_flex()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(cx.theme().foreground)
                                                    .truncate()
                                                    .child(c.name.clone()),
                                            )
                                            .children((wide && !c.email.is_empty()).then(|| {
                                                div()
                                                    .text_size(px(10.0))
                                                    .text_color(cx.theme().muted_foreground)
                                                    .truncate()
                                                    .child(c.email.clone())
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .child(
                                        div()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(format!("{}c", c.commits)),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().success)
                                            .child(format!("+{}", c.additions)),
                                    )
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(cx.theme().danger)
                                            .child(format!("-{}", c.deletions)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(cx.theme().secondary)
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui_kit::gpui::relative(ratio))
                                    .rounded_full()
                                    .bg(bar_color),
                            ),
                    ),
            );
        }

        let summary_title = format!(
            "{} contributors · {} commits",
            insights.contributors.len(),
            insights.total_commits
        );
        let summary_detail = format!(
            "+{} lines added · -{} lines deleted",
            insights.total_additions, insights.total_deletions
        );

        Some(
            div()
                .w_full()
                .p_3()
                .rounded(cx.theme().radius_lg)
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().secondary.opacity(0.35))
                .v_flex()
                .gap_2()
                .child(
                    div()
                        .v_flex()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(cx.theme().foreground)
                                .child("Contributors & Code Churn"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(summary_title),
                        ),
                )
                .child(rows)
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(cx.theme().muted_foreground)
                        .child(summary_detail),
                )
                .into_any_element(),
        )
    }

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
