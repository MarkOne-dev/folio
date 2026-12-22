//! Source Control analytics plots (`AreaChart`, `BarChart`, `PieChart`, `LineChart`, `RadarChart`)
//! and contributor insights with profile avatars and code-churn (`+`/`-`) metrics.

use std::sync::Arc;

use crate::avatars::{AvatarEntry, normalize_email};
use crate::shell::FolioShell;
use crate::vcs::panel::{GitChartKind, lane_color};
use folio_vcs::ContributorStat;
use gpui_kit::base::{Selectable as _, StyledExt as _};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::gpui::{
    AnyElement, Context, FontWeight, Hsla, ImageSource, IntoElement, ParentElement as _,
    SharedString, Styled as _, div, img, px,
};

impl FolioShell {
    pub(super) fn render_chart_selector_pills(&self, prefix: &str, cx: &mut Context<Self>) -> AnyElement {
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

    pub(super) fn render_chart_card(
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

    pub(super) fn render_legend_dot(label: &str, color: Hsla, cx: &Context<Self>) -> AnyElement {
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

    pub(super) fn contributor_avatar_el(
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
    pub(super) fn render_contributors_card(&self, wide: bool, cx: &Context<Self>) -> Option<AnyElement> {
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
}
